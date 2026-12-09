//! Busca por palavra (spec 44): de um nome à entidade. Um leitor do fluxo guarda o valor vigente de cada relação de
//! texto e, para cada palavra, quem a tem. Quem pergunta sabe o que quer, não onde está.
//!
//! Relação pessoal não entra: o valor dela é conteúdo do cofre. Um titular esquecido sai do índice.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::acontecimento::Entrada;
use crate::arquivos::cortar_linha_incompleta;
use crate::fluxo::{Leitor, Marca};
use crate::valor::{TipoDeValor, Valor};
use crate::vista::Vista;

/// Um valor de texto achado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Achado {
    pub entidade: String,
    pub relacao: String,
    pub valor: String,
    /// As palavras pedidas que o valor não tem: vazio quando ele tem todas (spec 51).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub faltaram: Vec<String>,
}

/// A ordem dos achados: palavras faltando, valor diferente do texto, palavras no valor, entidade, relação.
type Ordem = (usize, bool, usize, String, String);

/// Uma linha de `busca/valores.jsonl`. `valor` vazio e `relacao` vazia: o titular foi esquecido.
#[derive(Serialize, Deserialize)]
struct Linha {
    entidade: String,
    relacao: String,
    valor: Option<String>,
    sensibilidade: String,
}

struct Vigente {
    valor: String,
    palavras: Vec<String>,
    sensibilidade: String,
}

pub struct Busca {
    leitor: Leitor,
    arquivo: File,
    /// Relações de texto que entram no índice.
    indexadas: HashSet<String>,
    propositos: HashMap<String, HashSet<String>>,
    vigentes: HashMap<(String, String), Vigente>,
    /// Titulares esquecidos: um valor deles lido depois do esquecimento (de outra partição) também não entra.
    esquecidos: HashSet<String>,
    por_palavra: HashMap<String, HashSet<(String, String)>>,
}

/// Sem acento e sem caixa, separado em letras e dígitos.
pub fn palavras(texto: &str) -> Vec<String> {
    let mut saida = Vec::new();
    let mut atual = String::new();
    for c in texto.chars().flat_map(char::to_lowercase) {
        let c = sem_acento(c);
        if c.is_alphanumeric() {
            atual.push(c);
        } else if !atual.is_empty() {
            saida.push(std::mem::take(&mut atual));
        }
    }
    if !atual.is_empty() {
        saida.push(atual);
    }
    saida
}

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'ý' | 'ÿ' => 'y',
        outro => outro,
    }
}

impl Busca {
    /// Abre o índice na posição gravada, relendo o que já foi gravado. Não processa o fluxo.
    pub fn abrir(eco: &(impl Vista + ?Sized)) -> io::Result<Busca> {
        let dominio = eco.dominio();
        let diretorio: PathBuf = eco.diretorio().join("busca");
        fs::create_dir_all(&diretorio)?;
        let caminho = diretorio.join("valores.jsonl");
        let mut busca = Busca {
            leitor: Leitor::abrir(eco, "busca")?,
            arquivo: OpenOptions::new()
                .create(true)
                .append(true)
                .open(&caminho)?,
            indexadas: dominio
                .relacoes
                .values()
                .filter(|r| !r.pessoal && matches!(r.tipo, TipoDeValor::Texto))
                .map(|r| r.nome.clone())
                .collect(),
            propositos: dominio.propositos.clone(),
            vigentes: HashMap::new(),
            esquecidos: HashSet::new(),
            por_palavra: HashMap::new(),
        };
        cortar_linha_incompleta(&caminho)?;
        for linha in BufReader::new(File::open(&caminho)?).lines() {
            let linha = linha?;
            // Uma linha final cortada por queda é descartada: o leitor a entrega de novo.
            if let Ok(linha) = serde_json::from_str::<Linha>(&linha) {
                busca.aplicar(linha);
            }
        }
        Ok(busca)
    }

    /// Lê o fluxo até `maximo` entradas por partição, grava os valores novos, sincroniza e só então confirma a posição.
    pub fn processar_pendentes(
        &mut self,
        eco: &(impl Vista + ?Sized),
        maximo: usize,
    ) -> io::Result<u64> {
        let resultado = self.processar(eco, maximo);
        if resultado.is_err() {
            self.leitor.desfazer();
        }
        resultado
    }

    fn processar(&mut self, eco: &(impl Vista + ?Sized), maximo: usize) -> io::Result<u64> {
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
                    });
                }
            }
            Ok(())
        })?;
        if !novas.is_empty() {
            let mut texto = Vec::new();
            for linha in &novas {
                serde_json::to_writer(&mut texto, linha).map_err(io::Error::other)?;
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

    fn aplicar(&mut self, linha: Linha) {
        if self.esquecidos.contains(&linha.entidade) {
            return;
        }
        let Some(valor) = linha.valor else {
            self.esquecidos.insert(linha.entidade.clone());
            let chaves: Vec<(String, String)> = self
                .vigentes
                .keys()
                .filter(|(e, _)| *e == linha.entidade)
                .cloned()
                .collect();
            for chave in chaves {
                self.tirar(&chave);
            }
            return;
        };
        let chave = (linha.entidade, linha.relacao);
        self.tirar(&chave);
        let palavras = palavras(&valor);
        for p in &palavras {
            self.por_palavra
                .entry(p.clone())
                .or_default()
                .insert(chave.clone());
        }
        self.vigentes.insert(
            chave,
            Vigente {
                valor,
                palavras,
                sensibilidade: linha.sensibilidade,
            },
        );
    }

    fn tirar(&mut self, chave: &(String, String)) {
        let Some(antigo) = self.vigentes.remove(chave) else {
            return;
        };
        for p in antigo.palavras {
            if let Some(quem) = self.por_palavra.get_mut(&p) {
                quem.remove(chave);
                if quem.is_empty() {
                    self.por_palavra.remove(&p);
                }
            }
        }
    }

    /// As entidades cujo valor vigente tem todas as palavras do texto, na ordem: valor igual ao texto, depois os de
    /// menos palavras; dentro disso, por entidade e relação. Devolve até `maximo` e se havia mais.
    pub fn buscar(
        &self,
        texto: &str,
        proposito: &str,
        relacao: Option<&str>,
        maximo: usize,
    ) -> (Vec<Achado>, bool) {
        self.buscar_onde(texto, proposito, relacao, maximo, &|_| true)
    }

    /// Como `buscar`, só com as entidades que `aceita` deixa passar; o máximo conta só essas (spec 48).
    pub fn buscar_onde(
        &self,
        texto: &str,
        proposito: &str,
        relacao: Option<&str>,
        maximo: usize,
        aceita: &dyn Fn(&str) -> bool,
    ) -> (Vec<Achado>, bool) {
        let pedidas = palavras(texto);
        let alcancadas = self.propositos.get(proposito);
        let passa = |chave: &(String, String)| {
            relacao.is_none_or(|r| r == chave.1)
                && alcancadas.is_some_and(|a| a.contains(&self.vigentes[chave].sensibilidade))
                && aceita(&chave.0)
        };
        // Cada achado com as palavras que lhe faltaram. Primeiro, os que têm todas; se nenhum tem, os que têm mais
        // delas (spec 51): o vazio não diz qual palavra não está lá, o parcial diz.
        let mut conjuntos: Vec<&HashSet<(String, String)>> = Vec::new();
        for p in &pedidas {
            if let Some(c) = self.por_palavra.get(p) {
                conjuntos.push(c);
            }
        }
        let mut casados: Vec<(&(String, String), Vec<String>)> = Vec::new();
        if conjuntos.len() == pedidas.len() {
            conjuntos.sort_by_key(|c| c.len());
            if let Some((menor, resto)) = conjuntos.split_first() {
                casados = menor
                    .iter()
                    .filter(|chave| resto.iter().all(|c| c.contains(*chave)) && passa(chave))
                    .map(|chave| (chave, Vec::new()))
                    .collect();
            }
        }
        if casados.is_empty() && pedidas.len() > 1 {
            let candidatos: HashSet<&(String, String)> =
                conjuntos.iter().flat_map(|c| c.iter()).collect();
            casados = candidatos
                .into_iter()
                .filter(|chave| passa(chave))
                .map(|chave| {
                    let tem = &self.vigentes[chave].palavras;
                    let faltaram = pedidas
                        .iter()
                        .filter(|p| !tem.contains(p))
                        .cloned()
                        .collect();
                    (chave, faltaram)
                })
                .collect();
        }
        let mut achados: BTreeMap<Ordem, (&Vigente, Vec<String>)> = BTreeMap::new();
        for (chave, faltaram) in casados {
            let vigente = &self.vigentes[chave];
            let igual = vigente.palavras == pedidas;
            achados.insert(
                (
                    faltaram.len(),
                    !igual,
                    vigente.palavras.len(),
                    chave.0.clone(),
                    chave.1.clone(),
                ),
                (vigente, faltaram),
            );
        }
        let cortado = achados.len() > maximo;
        let lista = achados
            .into_iter()
            .take(maximo)
            .map(|((_, _, _, entidade, relacao), (v, faltaram))| Achado {
                entidade,
                relacao,
                valor: v.valor.clone(),
                faltaram,
            })
            .collect();
        (lista, cortado)
    }

    pub fn frescor(&self) -> &BTreeMap<(String, u32), Marca> {
        self.leitor.frescor()
    }

    pub fn atraso(&self, eco: &(impl Vista + ?Sized)) -> u64 {
        self.leitor.atraso(eco)
    }
}
