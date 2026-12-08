//! Avisos (MANIFESTO P14; MODELO 9.2): quem se inscreve num significado recebe as mudanças dele, numeradas, sem
//! perguntar de novo se aconteceram.
//!
//! Um leitor do fluxo casa cada efeito com as inscrições e grava o aviso no arquivo do inscrito, que lê a partir da
//! última posição que viu. A escrita não espera por nada disso (P20). O propósito da inscrição filtra o que chega
//! (P18), com a mesma regra da consulta.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::acontecimento::Entrada;
use crate::arquivos::cortar_linha_incompleta;
use crate::fluxo::{Leitor, Marca};
use crate::segmentos::gravar_atomicamente;
use crate::valor::Valor;
use crate::vista::Vista;

/// O significado em que se inscreve: uma relação, de qualquer entidade ou de uma só, sob um propósito.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inscricao {
    pub relacao: String,
    pub entidade: Option<String>,
    pub proposito: String,
}

/// Uma linha de `avisos/<nome>.jsonl`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aviso {
    pub posicao: u64,
    pub acontecimento: String,
    pub tipo: String,
    pub instante: i64,
    pub entidade: String,
    pub relacao: String,
    pub valor: Valor,
}

struct Caixa {
    arquivo: File,
    avisos: Vec<Aviso>,
    /// (acontecimento, entidade, relação) já avisados: reprocessar não duplica.
    vistos: HashSet<(String, String, String)>,
}

pub struct Avisos {
    leitor: Leitor,
    diretorio: PathBuf,
    inscricoes: BTreeMap<String, Inscricao>,
    caixas: BTreeMap<String, Caixa>,
}

fn invalido(motivo: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, motivo)
}

/// O nome vira nome de arquivo: só `[a-z0-9_-]`.
fn nome_valido(nome: &str) -> bool {
    !nome.is_empty()
        && nome
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn chave(aviso: &Aviso) -> (String, String, String) {
    (
        aviso.acontecimento.clone(),
        aviso.entidade.clone(),
        aviso.relacao.clone(),
    )
}

impl Avisos {
    /// Abre as inscrições e os avisos já gravados. Não processa o fluxo: isso é `processar_pendentes`.
    pub fn abrir(eco: &(impl Vista + ?Sized)) -> io::Result<Avisos> {
        let diretorio = eco.diretorio().join("avisos");
        fs::create_dir_all(&diretorio)?;
        let caminho = diretorio.join("inscricoes.json");
        let inscricoes = if caminho.exists() {
            serde_json::from_slice(&fs::read(&caminho)?).map_err(io::Error::other)?
        } else {
            BTreeMap::new()
        };
        let mut avisos = Avisos {
            leitor: Leitor::abrir(eco, "avisos")?,
            diretorio,
            inscricoes,
            caixas: BTreeMap::new(),
        };
        for item in fs::read_dir(&avisos.diretorio)? {
            let caminho = item?.path();
            if caminho.extension().is_some_and(|e| e == "jsonl")
                && let Some(nome) = caminho.file_stem().and_then(|n| n.to_str())
                && nome_valido(nome)
            {
                avisos.abrir_caixa(nome)?;
            }
        }
        Ok(avisos)
    }

    fn abrir_caixa(&mut self, nome: &str) -> io::Result<()> {
        if self.caixas.contains_key(nome) {
            return Ok(());
        }
        let caminho = self.diretorio.join(format!("{nome}.jsonl"));
        let mut caixa = Caixa {
            arquivo: OpenOptions::new()
                .create(true)
                .append(true)
                .open(&caminho)?,
            avisos: Vec::new(),
            vistos: HashSet::new(),
        };
        cortar_linha_incompleta(&caminho)?;
        for linha in BufReader::new(File::open(&caminho)?).lines() {
            let linha = linha?;
            if linha.trim().is_empty() {
                continue;
            }
            let aviso: Aviso = serde_json::from_str(&linha).map_err(io::Error::other)?;
            caixa.vistos.insert(chave(&aviso));
            caixa.avisos.push(aviso);
        }
        self.caixas.insert(nome.into(), caixa);
        Ok(())
    }

    /// Inscreve (ou troca a inscrição de) `nome`. Vale para o que o leitor processar daqui em diante.
    pub fn inscrever(
        &mut self,
        eco: &(impl Vista + ?Sized),
        nome: &str,
        inscricao: Inscricao,
    ) -> io::Result<()> {
        if !nome_valido(nome) {
            return Err(invalido(format!("nome de inscrito inválido: {nome:?}")));
        }
        if !eco.dominio().relacoes.contains_key(&inscricao.relacao) {
            return Err(invalido(format!(
                "relação desconhecida: {}",
                inscricao.relacao
            )));
        }
        if !eco.dominio().propositos.contains_key(&inscricao.proposito) {
            return Err(invalido(format!(
                "propósito não declarado: {}",
                inscricao.proposito
            )));
        }
        self.abrir_caixa(nome)?;
        self.inscricoes.insert(nome.into(), inscricao);
        self.gravar_inscricoes()
    }

    /// Para de avisar `nome`; os avisos já entregues continuam legíveis.
    pub fn desinscrever(&mut self, nome: &str) -> io::Result<()> {
        if self.inscricoes.remove(nome).is_some() {
            self.gravar_inscricoes()?;
        }
        Ok(())
    }

    /// Se alguém está inscrito: sem inscritos, nenhuma escrita produz aviso.
    pub fn tem_inscritos(&self) -> bool {
        !self.inscricoes.is_empty()
    }

    fn gravar_inscricoes(&self) -> io::Result<()> {
        let conteudo = serde_json::to_vec(&self.inscricoes).map_err(io::Error::other)?;
        gravar_atomicamente(&self.diretorio.join("inscricoes.json"), &conteudo)
    }

    pub fn inscricao(&self, nome: &str) -> Option<&Inscricao> {
        self.inscricoes.get(nome)
    }

    /// Até `maximo` avisos de `nome` com posição >= `desde`, em ordem.
    pub fn receber(&self, nome: &str, desde: u64, maximo: usize) -> Vec<Aviso> {
        self.caixas.get(nome).map_or_else(Vec::new, |c| {
            c.avisos
                .iter()
                .skip(desde as usize)
                .take(maximo)
                .cloned()
                .collect()
        })
    }

    pub fn frescor(&self) -> &BTreeMap<(String, u32), Marca> {
        self.leitor.frescor()
    }

    pub fn atraso(&self, eco: &(impl Vista + ?Sized)) -> u64 {
        self.leitor.atraso(eco)
    }

    /// Lê até `maximo` entradas por partição, grava e sincroniza os avisos, e só então confirma a posição. Em erro,
    /// nada entra em memória e o trecho é entregue de novo. Devolve quantos avisos novos foram gravados.
    pub fn processar_pendentes(
        &mut self,
        eco: &(impl Vista + ?Sized),
        maximo: usize,
    ) -> io::Result<u64> {
        let novos = self.andar(eco, maximo)?;
        self.confirmar()?;
        Ok(novos)
    }

    /// Como `processar_pendentes`, mas a posição só anda em memória: os avisos ficam gravados e sincronizados, e a
    /// posição no disco fica para `confirmar`. Se o processo cair antes, o trecho é lido de novo e a caixa descarta o
    /// que já tem; a posição gravada nunca passa à frente dos avisos gravados (spec 50).
    pub fn andar(&mut self, eco: &(impl Vista + ?Sized), maximo: usize) -> io::Result<u64> {
        let mut entradas = Vec::new();
        let resultado = self
            .leitor
            .entregar(eco, maximo, |entrada| {
                if !entrada.efeitos.is_empty() || entrada.tipo == "titular_esquecido" {
                    entradas.push(entrada.clone());
                }
                Ok(())
            })
            .and_then(|_| self.gravar(eco, &entradas));
        match resultado {
            Ok(novos) => Ok(novos),
            Err(e) => {
                self.leitor.desfazer();
                // Uma caixa pode ter gravado antes de outra falhar: a memória volta a ser o que está no disco.
                let nomes: Vec<String> = self.caixas.keys().cloned().collect();
                self.caixas.clear();
                for nome in nomes {
                    self.abrir_caixa(&nome)?;
                }
                Err(e)
            }
        }
    }

    /// Grava a posição alcançada, se ela mudou.
    pub fn confirmar(&mut self) -> io::Result<()> {
        self.leitor.confirmar()
    }

    fn gravar(&mut self, eco: &(impl Vista + ?Sized), entradas: &[Entrada]) -> io::Result<u64> {
        let mut novos: BTreeMap<String, Vec<Aviso>> = BTreeMap::new();
        // O trecho vem partição por partição: os esquecimentos vão por último, depois de todo fato do trecho.
        let esquecimento = |e: &&Entrada| e.tipo == "titular_esquecido";
        let ordem = entradas
            .iter()
            .filter(|e| !esquecimento(e))
            .chain(entradas.iter().filter(esquecimento));
        for entrada in ordem {
            // Quem já foi avisado sobre um titular esquecido é avisado do esquecimento, inscrito ou não (MODELO 11.4).
            if entrada.tipo == "titular_esquecido"
                && let Some(titular) = entrada.papeis.get("titular")
            {
                for (nome, caixa) in &self.caixas {
                    // Avisado antes, ou neste mesmo trecho.
                    let avisado = caixa.avisos.iter().any(|a| &a.entidade == titular)
                        || novos
                            .get(nome)
                            .is_some_and(|f| f.iter().any(|a| &a.entidade == titular));
                    if !avisado {
                        continue;
                    }
                    let fila = novos.entry(nome.clone()).or_default();
                    let aviso = Aviso {
                        posicao: (caixa.avisos.len() + fila.len()) as u64,
                        acontecimento: entrada.id.clone(),
                        tipo: entrada.tipo.clone(),
                        instante: entrada.instante,
                        entidade: titular.clone(),
                        relacao: "esquecimento".into(),
                        valor: entrada
                            .dados
                            .get("finalidades")
                            .cloned()
                            .unwrap_or(Valor::Texto { v: String::new() }),
                    };
                    let k = chave(&aviso);
                    if !caixa.vistos.contains(&k) && !fila.iter().any(|a| chave(a) == k) {
                        fila.push(aviso);
                    }
                }
                continue;
            }
            for (nome, inscricao) in &self.inscricoes {
                let alcanca = eco
                    .dominio()
                    .propositos
                    .get(&inscricao.proposito)
                    .is_some_and(|s| s.contains(&entrada.sensibilidade));
                if !alcanca {
                    continue;
                }
                let caixa = &self.caixas[nome];
                let fila = novos.entry(nome.clone()).or_default();
                for (entidade, relacao, valor) in &entrada.efeitos {
                    let casa = *relacao == inscricao.relacao
                        && inscricao.entidade.as_ref().is_none_or(|e| e == entidade);
                    let aviso = Aviso {
                        posicao: (caixa.avisos.len() + fila.len()) as u64,
                        acontecimento: entrada.id.clone(),
                        tipo: entrada.tipo.clone(),
                        instante: entrada.instante,
                        entidade: entidade.clone(),
                        relacao: relacao.clone(),
                        valor: valor.clone(),
                    };
                    let k = chave(&aviso);
                    if casa && !caixa.vistos.contains(&k) && !fila.iter().any(|a| chave(a) == k) {
                        fila.push(aviso);
                    }
                }
            }
        }
        // Grava e sincroniza tudo; só então os avisos aparecem em memória.
        let mut total = 0;
        for (nome, fila) in &novos {
            if fila.is_empty() {
                continue;
            }
            let mut texto = Vec::new();
            for aviso in fila {
                serde_json::to_writer(&mut texto, aviso).map_err(io::Error::other)?;
                texto.push(b'\n');
            }
            let caixa = self
                .caixas
                .get_mut(nome)
                .expect("caixa aberta ao inscrever");
            caixa.arquivo.write_all(&texto)?;
            caixa.arquivo.sync_data()?;
        }
        for (nome, fila) in novos {
            let caixa = self
                .caixas
                .get_mut(&nome)
                .expect("caixa aberta ao inscrever");
            for aviso in fila {
                caixa.vistos.insert(chave(&aviso));
                caixa.avisos.push(aviso);
                total += 1;
            }
        }
        Ok(total)
    }
}
