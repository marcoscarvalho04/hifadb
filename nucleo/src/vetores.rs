//! Achar pelo sentido (spec 58): um leitor do fluxo guarda, para o valor vigente de cada relação de texto, o vetor que
//! o representa. A consulta é outro vetor, e a resposta são as entidades dos valores mais próximos dele.
//!
//! O núcleo não fala com a rede: `preparar` diz quais textos precisam de vetor, quem chama os vetoriza fora daqui, e
//! `concluir` grava. Relação pessoal não
//! entra, e um titular esquecido sai do índice, como na busca por palavra (spec 44).
//!
//! O índice grava o modelo que fez os vetores e as relações que ele cobre (spec 65): vetores de modelos diferentes não
//! se comparam, e aberto com outra indexação ele é refeito do início do registro.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::acontecimento::Entrada;
use crate::arquivos::cortar_linha_incompleta;
use crate::dominio::especie_de;
use crate::fluxo::Leitor;
use crate::segmentos::gravar_atomicamente;
use crate::valor::{TipoDeValor, Valor};
use crate::vista::Vista;

/// Quantos textos vão juntos a quem vetoriza.
pub const TEXTOS_POR_PEDIDO: usize = 32;

/// O nome do leitor do fluxo que alimenta o índice.
const LEITOR: &str = "vetores";

/// O que faz os vetores do índice: o modelo e as relações que ganham vetor. Gravada em `vetores/indexacao.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Indexacao {
    pub modelo: String,
    /// Só estas relações ganham vetor, entre as de texto não pessoais. Sem elas, todas (spec 58).
    pub relacoes: Option<BTreeSet<String>>,
}

impl Indexacao {
    /// Todas as relações de texto não pessoais, com vetores deste modelo.
    pub fn de_todas(modelo: impl Into<String>) -> Indexacao {
        Indexacao {
            modelo: modelo.into(),
            relacoes: None,
        }
    }
}

/// Uma entrega do fluxo à espera dos vetores dos textos novos. Até `concluir`, a posição não anda.
pub struct Lote {
    novas: Vec<Linha>,
    /// Os textos que o índice ainda não tem, sem repetição, na ordem em que apareceram.
    pub textos: Vec<String>,
    lidas: u64,
}

/// Uma entidade achada pelo sentido: o valor dela mais próximo da consulta.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Semelhante {
    pub entidade: String,
    pub relacao: String,
    pub valor: String,
    pub semelhanca: f32,
}

/// Uma linha de `vetores/vetores.jsonl`. O vetor só vem na primeira vez que o texto aparece; `valor` vazio: o titular
/// foi esquecido.
#[derive(Serialize, Deserialize)]
struct Linha {
    entidade: String,
    relacao: String,
    valor: Option<String>,
    sensibilidade: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vetor: Option<String>,
}

struct Vigente {
    valor: String,
    sensibilidade: String,
    vetor: Arc<[f32]>,
}

pub struct Vetores {
    leitor: Leitor,
    arquivo: File,
    /// Relações de texto que entram no índice.
    indexadas: HashSet<String>,
    propositos: HashMap<String, HashSet<String>>,
    vigentes: HashMap<(String, String), Vigente>,
    /// Texto -> vetor: um texto repetido não é vetorizado de novo.
    por_texto: HashMap<String, Arc<[f32]>>,
    /// Titulares esquecidos: um valor deles lido depois do esquecimento (de outra partição) também não entra.
    esquecidos: HashSet<String>,
    dimensao: Option<usize>,
    indexacao: Indexacao,
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// O vetor em base64 padrão, com os f32 em little-endian. Escrito aqui para o núcleo não ganhar dependência.
fn codificar(vetor: &[f32]) -> String {
    let bytes: Vec<u8> = vetor.iter().flat_map(|x| x.to_le_bytes()).collect();
    let mut texto = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for grupo in bytes.chunks(3) {
        let n = u32::from(grupo[0]) << 16
            | u32::from(*grupo.get(1).unwrap_or(&0)) << 8
            | u32::from(*grupo.get(2).unwrap_or(&0));
        for (k, deslocamento) in [18, 12, 6, 0].into_iter().enumerate() {
            if k <= grupo.len() {
                texto.push(BASE64[(n >> deslocamento & 63) as usize] as char);
            } else {
                texto.push('=');
            }
        }
    }
    texto
}

fn decodificar(texto: &str) -> Option<Arc<[f32]>> {
    let simbolos = texto.as_bytes();
    if !simbolos.len().is_multiple_of(4) {
        return None;
    }
    let mut bytes = Vec::with_capacity(simbolos.len() / 4 * 3);
    for (i, grupo) in simbolos.chunks(4).enumerate() {
        let ultimo = i == simbolos.len() / 4 - 1;
        let mut n = 0u32;
        let mut validos = 0;
        for (k, &c) in grupo.iter().enumerate() {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                // O enchimento só no fim, e só nas duas últimas posições.
                b'=' if ultimo && k >= 2 && grupo[k..].iter().all(|&x| x == b'=') => break,
                _ => return None,
            };
            n |= u32::from(v) << (18 - 6 * k);
            validos += 1;
        }
        if validos < 2 {
            return None;
        }
        bytes.extend_from_slice(&n.to_be_bytes()[1..validos]);
    }
    let (inteiros, resto) = bytes.as_chunks::<4>();
    resto
        .is_empty()
        .then(|| inteiros.iter().map(|b| f32::from_le_bytes(*b)).collect())
}

fn produto(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn invalido(motivo: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, motivo)
}

impl Vetores {
    /// Abre o índice na posição gravada, relendo o que já foi gravado. Não processa o fluxo nem vetoriza nada. Um
    /// índice feito com outra indexação é apagado e recomeça do início do registro.
    pub fn abrir(eco: &(impl Vista + ?Sized), indexacao: &Indexacao) -> io::Result<Vetores> {
        let dominio = eco.dominio();
        let diretorio: PathBuf = eco.diretorio().join("vetores");
        fs::create_dir_all(&diretorio)?;
        let caminho = diretorio.join("vetores.jsonl");
        adotar(eco, &diretorio, &caminho, indexacao)?;
        let mut vetores = Vetores {
            leitor: Leitor::abrir(eco, LEITOR)?,
            arquivo: OpenOptions::new()
                .create(true)
                .append(true)
                .open(&caminho)?,
            indexadas: dominio
                .relacoes
                .values()
                .filter(|r| !r.pessoal && matches!(r.tipo, TipoDeValor::Texto))
                .filter(|r| {
                    indexacao
                        .relacoes
                        .as_ref()
                        .is_none_or(|s| s.contains(&r.nome))
                })
                .map(|r| r.nome.clone())
                .collect(),
            propositos: dominio.propositos.clone(),
            vigentes: HashMap::new(),
            por_texto: HashMap::new(),
            esquecidos: HashSet::new(),
            dimensao: None,
            indexacao: indexacao.clone(),
        };
        cortar_linha_incompleta(&caminho)?;
        for linha in BufReader::new(File::open(&caminho)?).lines() {
            // Uma linha final cortada por queda é descartada: o leitor a entrega de novo.
            let Ok(linha) = serde_json::from_str::<Linha>(&linha?) else {
                continue;
            };
            // Um texto em branco gravado por uma versão anterior não volta ao índice.
            if let (Some(valor), Some(vetor)) = (&linha.valor, &linha.vetor)
                && !valor.trim().is_empty()
            {
                let vetor = decodificar(vetor)
                    .ok_or_else(|| invalido(format!("vetor ilegível para {}", linha.entidade)))?;
                vetores.dimensao.get_or_insert(vetor.len());
                vetores.por_texto.insert(valor.clone(), vetor);
            }
            vetores.aplicar(linha);
        }
        Ok(vetores)
    }

    /// Lê o fluxo até `maximo` entradas e devolve os textos que precisam de vetor. Quem chama vetoriza como quiser
    /// (em pedaços, atendendo consultas entre um e outro) e termina com `concluir` ou `desfazer`.
    pub fn preparar(&mut self, eco: &(impl Vista + ?Sized), maximo: usize) -> io::Result<Lote> {
        let mut novas = Vec::new();
        let indexadas = &self.indexadas;
        let lidas = self.leitor.entregar(eco, maximo, |entrada: &Entrada| {
            if entrada.tipo == "titular_esquecido" {
                if let Some(titular) = entrada.papeis.get("titular") {
                    novas.push(Linha {
                        entidade: titular.clone(),
                        relacao: String::new(),
                        valor: None,
                        sensibilidade: String::new(),
                        vetor: None,
                    });
                }
                return Ok(());
            }
            for (entidade, relacao, valor) in &entrada.efeitos {
                if let Valor::Texto { v } = valor
                    && indexadas.contains(relacao)
                {
                    novas.push(Linha {
                        entidade: entidade.clone(),
                        relacao: relacao.clone(),
                        valor: Some(v.clone()),
                        sensibilidade: entrada.sensibilidade.clone(),
                        vetor: None,
                    });
                }
            }
            Ok(())
        })?;
        let textos = self.textos_novos(&novas);
        Ok(Lote {
            novas,
            textos,
            lidas,
        })
    }

    /// Esquece a entrega em curso: a mesma volta na próxima `preparar`.
    pub fn desfazer(&mut self) {
        self.leitor.desfazer();
    }

    /// Grava o lote com os vetores dos textos dele (na ordem de `lote.textos`), sincroniza e confirma a posição.
    pub fn concluir(&mut self, lote: Lote, vetores: Vec<Vec<f32>>) -> io::Result<u64> {
        let Lote {
            mut novas,
            textos,
            lidas,
        } = lote;
        if vetores.len() != textos.len() {
            return Err(invalido(format!(
                "pedidos {} vetores, vieram {}",
                textos.len(),
                vetores.len()
            )));
        }
        let mut vetorizados: HashMap<String, Arc<[f32]>> = HashMap::new();
        for (texto, vetor) in textos.into_iter().zip(vetores) {
            let dimensao = *self.dimensao.get_or_insert(vetor.len());
            if vetor.len() != dimensao || vetor.iter().any(|x| !x.is_finite()) {
                return Err(invalido(format!(
                    "vetor de dimensão {} (o índice tem {dimensao}) ou com valor não finito",
                    vetor.len()
                )));
            }
            vetorizados.insert(texto, Arc::from(vetor));
        }
        if !novas.is_empty() {
            let mut texto = Vec::new();
            for linha in &mut novas {
                if let Some(valor) = &linha.valor
                    && let Some(vetor) = vetorizados.get(valor)
                    && !self.por_texto.contains_key(valor)
                {
                    linha.vetor = Some(codificar(vetor));
                    self.por_texto.insert(valor.clone(), Arc::clone(vetor));
                }
                serde_json::to_writer(&mut texto, &*linha).map_err(io::Error::other)?;
                texto.push(b'\n');
            }
            self.arquivo.write_all(&texto)?;
            self.arquivo.sync_data()?;
        }
        for linha in novas {
            self.aplicar(linha);
        }
        self.leitor.confirmar()?;
        Ok(lidas)
    }

    /// Os textos desta entrega que o índice ainda não tem. Um titular esquecido não manda texto nenhum, nem o que
    /// chegou antes do esquecimento na mesma entrega.
    fn textos_novos(&self, novas: &[Linha]) -> Vec<String> {
        let esquecidos_aqui: HashSet<&str> = novas
            .iter()
            .filter(|l| l.valor.is_none())
            .map(|l| l.entidade.as_str())
            .collect();
        let mut textos: Vec<String> = Vec::new();
        let mut vistos = HashSet::new();
        for linha in novas {
            let Some(valor) = &linha.valor else { continue };
            if valor.trim().is_empty()
                || self.esquecidos.contains(&linha.entidade)
                || esquecidos_aqui.contains(linha.entidade.as_str())
                || self.por_texto.contains_key(valor)
                || !vistos.insert(valor.as_str())
            {
                continue;
            }
            textos.push(valor.clone());
        }
        textos
    }

    fn aplicar(&mut self, linha: Linha) {
        if self.esquecidos.contains(&linha.entidade) {
            return;
        }
        let Some(valor) = linha.valor else {
            self.esquecer(linha.entidade);
            return;
        };
        // Um texto em branco não tem sentido para achar: não ganha vetor, e o valor antigo da relação sai.
        let Some(vetor) = self.por_texto.get(&valor).cloned() else {
            self.vigentes.remove(&(linha.entidade, linha.relacao));
            return;
        };
        self.vigentes.insert(
            (linha.entidade, linha.relacao),
            Vigente {
                valor,
                sensibilidade: linha.sensibilidade,
                vetor,
            },
        );
    }

    /// Tira os valores do titular, e os vetores dos textos que só ele tinha.
    fn esquecer(&mut self, entidade: String) {
        let chaves: Vec<(String, String)> = self
            .vigentes
            .keys()
            .filter(|(e, _)| *e == entidade)
            .cloned()
            .collect();
        for chave in chaves {
            if let Some(antigo) = self.vigentes.remove(&chave)
                && !self.vigentes.values().any(|v| v.valor == antigo.valor)
            {
                self.por_texto.remove(&antigo.valor);
            }
        }
        self.esquecidos.insert(entidade);
    }

    /// As entidades cujos valores mais se parecem com a consulta, uma vez cada, pelo valor mais próximo; só valores
    /// que o propósito alcança e, com `especie`, só entidades dela. Da mais semelhante à menos; empate, por entidade.
    pub fn semelhantes(
        &self,
        consulta: &[f32],
        proposito: &str,
        especie: Option<&str>,
        maximo: usize,
    ) -> io::Result<Vec<Semelhante>> {
        if let Some(dimensao) = self.dimensao
            && consulta.len() != dimensao
        {
            return Err(invalido(format!(
                "a consulta tem {} dimensões, o índice tem {dimensao}",
                consulta.len()
            )));
        }
        let Some(alcancadas) = self.propositos.get(proposito) else {
            return Ok(Vec::new());
        };
        let mut melhores: HashMap<&str, Semelhante> = HashMap::new();
        for ((entidade, relacao), vigente) in &self.vigentes {
            if !alcancadas.contains(&vigente.sensibilidade)
                || especie.is_some_and(|e| especie_de(entidade) != e)
            {
                continue;
            }
            let semelhanca = produto(consulta, &vigente.vetor);
            if melhores
                .get(entidade.as_str())
                .is_some_and(|m| m.semelhanca >= semelhanca)
            {
                continue;
            }
            melhores.insert(
                entidade,
                Semelhante {
                    entidade: entidade.clone(),
                    relacao: relacao.clone(),
                    valor: vigente.valor.clone(),
                    semelhanca,
                },
            );
        }
        let mut saida: Vec<Semelhante> = melhores.into_values().collect();
        saida.sort_by(|a, b| {
            b.semelhanca
                .total_cmp(&a.semelhanca)
                .then_with(|| a.entidade.cmp(&b.entidade))
        });
        saida.truncate(maximo);
        Ok(saida)
    }

    /// O modelo e as relações dos vetores deste índice.
    pub fn indexacao(&self) -> &Indexacao {
        &self.indexacao
    }

    /// Por partição, até onde o índice gravou. Uma entrega em curso não conta: ela ainda não está no índice.
    pub fn lidas(&self) -> std::collections::BTreeMap<(String, u32), u64> {
        self.leitor.confirmadas()
    }

    /// Quantas entradas o índice ainda não leu.
    pub fn atraso(&self, eco: &(impl Vista + ?Sized)) -> u64 {
        self.leitor.atraso(eco)
    }
}

/// Faz do índice em disco um índice desta indexação. Com outra gravada, os vetores e a posição do leitor saem antes de a
/// nova ser gravada: uma queda no meio deixa a indexação antiga, e a próxima abertura apaga de novo. Um índice anterior
/// à spec 65, sem indexação gravada, é adotado: refazê-lo pediria de novo todos os vetores ao mesmo modelo.
fn adotar(
    eco: &(impl Vista + ?Sized),
    diretorio: &Path,
    vetores: &Path,
    indexacao: &Indexacao,
) -> io::Result<()> {
    let caminho = diretorio.join("indexacao.json");
    let gravada = match fs::read(&caminho) {
        Ok(bytes) => serde_json::from_slice::<Indexacao>(&bytes).ok(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    match gravada {
        Some(gravada) if gravada == *indexacao => return Ok(()),
        // Ilegível conta como outra indexação: não há como saber de que modelo são os vetores.
        Some(_) => apagar_indice(eco, vetores)?,
        None if caminho.exists() => apagar_indice(eco, vetores)?,
        None => {}
    }
    gravar_atomicamente(
        &caminho,
        &serde_json::to_vec(indexacao).map_err(io::Error::other)?,
    )
}

fn apagar_indice(eco: &(impl Vista + ?Sized), vetores: &Path) -> io::Result<()> {
    match fs::remove_file(vetores) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    Leitor::recomecar(eco, LEITOR)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn base64_ida_e_volta_e_igual_ao_padrao() {
        // f32 1.0 em LE são os bytes 00 00 80 3F; o padrão (Python, base64.b64encode) dá "AACAPw==".
        assert_eq!(codificar(&[1.0]), "AACAPw==");
        for n in 0..7 {
            let vetor: Vec<f32> = (0..n).map(|i| i as f32 * 0.37 - 1.0).collect();
            assert_eq!(&*decodificar(&codificar(&vetor)).unwrap(), &vetor[..]);
        }
        assert!(decodificar("AAC=APw=").is_none());
        assert!(decodificar("AACAP").is_none());
        assert!(decodificar("AAC*Pw==").is_none());
    }
}
