//! O sistema nervoso (ARQUITETURA.md, 5): leitores com nome e posição sobre o registro de cada partição.
//!
//! Um leitor só lê. Se ele atrasa, fica mais atrás; a escrita não espera por ele. A entrega é pelo menos uma vez: a
//! posição é gravada depois do tratamento, então quem trata é idempotente pela posição ou pelo id da entrada.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::acontecimento::Entrada;
use crate::segmentos::gravar_atomicamente;
use crate::vista::Vista;

/// Até onde um leitor chegou numa partição: a posição e o instante da última entrada tratada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marca {
    pub posicao: u64,
    pub instante: Option<i64>,
}

/// O arquivo de posições: `{"particoes": [{"fonte", "indice", "posicao", "instante"}]}`.
#[derive(Serialize, Deserialize)]
struct Arquivo {
    particoes: Vec<Posicao>,
}

#[derive(Serialize, Deserialize)]
struct Posicao {
    fonte: String,
    indice: u32,
    posicao: u64,
    instante: Option<i64>,
}

pub struct Leitor {
    pub nome: String,
    caminho: PathBuf,
    marcas: BTreeMap<(String, u32), Marca>,
    /// A posição em memória está à frente da gravada.
    pendente: bool,
    /// A última posição gravada, para `desfazer` voltar a ela.
    confirmadas: BTreeMap<(String, u32), Marca>,
}

fn nome_valido(nome: &str) -> bool {
    !nome.is_empty()
        && nome
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn caminho_do_leitor(eco: &(impl Vista + ?Sized), nome: &str) -> PathBuf {
    eco.diretorio()
        .join("leitores")
        .join(format!("{nome}.json"))
}

impl Leitor {
    /// Abre o leitor com este nome, na posição gravada; um leitor novo começa do início do registro.
    pub fn abrir(eco: &(impl Vista + ?Sized), nome: &str) -> io::Result<Leitor> {
        if !nome_valido(nome) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("nome de leitor inválido: {nome:?} (só a-z, 0-9, '-' e '_')"),
            ));
        }
        let caminho = caminho_do_leitor(eco, nome);
        let mut marcas = BTreeMap::new();
        match fs::read_to_string(&caminho) {
            Ok(texto) => {
                let arquivo: Arquivo = serde_json::from_str(&texto).map_err(io::Error::other)?;
                for p in arquivo.particoes {
                    let marca = Marca {
                        posicao: p.posicao,
                        instante: p.instante,
                    };
                    marcas.insert((p.fonte, p.indice), marca);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        Ok(Leitor {
            nome: nome.into(),
            caminho,
            confirmadas: marcas.clone(),
            marcas,
            pendente: false,
        })
    }

    /// Abre o leitor; se ele é novo, começa no fim do registro de hoje e recebe só o que vier depois.
    pub fn abrir_desde_o_fim(eco: &(impl Vista + ?Sized), nome: &str) -> io::Result<Leitor> {
        let mut leitor = Leitor::abrir(eco, nome)?;
        if leitor.marcas.is_empty() {
            for (fonte, indice) in eco.particoes_lidas() {
                let posicao = eco.total(&fonte, indice)?;
                let ultima = match posicao {
                    0 => None,
                    n => eco.trecho(&fonte, indice, n - 1, 1)?.pop(),
                };
                let marca = Marca {
                    posicao,
                    instante: ultima.map(|e| e.instante),
                };
                leitor.marcas.insert((fonte, indice), marca);
            }
            leitor.gravar()?;
            leitor.confirmadas = leitor.marcas.clone();
        }
        Ok(leitor)
    }

    /// Entrega, partição a partição e na ordem do registro, até `maximo` entradas pendentes de cada partição, e
    /// grava a posição. Devolve quantas foram tratadas. Se `tratar` falha, a posição fica na última tratada e o erro
    /// volta.
    pub fn processar_pendentes(
        &mut self,
        eco: &(impl Vista + ?Sized),
        maximo: usize,
        tratar: impl FnMut(&Entrada) -> io::Result<()>,
    ) -> io::Result<u64> {
        let resultado = self.entregar(eco, maximo, tratar);
        self.confirmar()?;
        resultado
    }

    /// Como `processar_pendentes`, mas só avança a posição em memória: quem trata grava o que produziu e então chama
    /// `confirmar`, para a posição nunca passar à frente do que foi gravado.
    pub fn entregar(
        &mut self,
        eco: &(impl Vista + ?Sized),
        maximo: usize,
        mut tratar: impl FnMut(&Entrada) -> io::Result<()>,
    ) -> io::Result<u64> {
        let mut tratadas = 0;
        for chave in eco.particoes_lidas() {
            let marca = self.marcas.get(&chave).copied().unwrap_or_default();
            for entrada in eco.trecho(&chave.0, chave.1, marca.posicao, maximo)? {
                tratar(&entrada)?;
                let marca = self.marcas.entry(chave.clone()).or_default();
                marca.posicao += 1;
                marca.instante = Some(entrada.instante);
                self.pendente = true;
                tratadas += 1;
            }
        }
        Ok(tratadas)
    }

    /// Apaga a posição gravada do leitor com este nome: aberto de novo, ele recomeça do início do registro.
    pub fn recomecar(eco: &(impl Vista + ?Sized), nome: &str) -> io::Result<()> {
        match fs::remove_file(caminho_do_leitor(eco, nome)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Grava a posição alcançada, se ela mudou desde a última gravação.
    pub fn confirmar(&mut self) -> io::Result<()> {
        if self.pendente {
            self.gravar()?;
            self.confirmadas = self.marcas.clone();
            self.pendente = false;
        }
        Ok(())
    }

    /// Volta à última posição gravada: o que foi entregue e não confirmado será entregue de novo.
    pub fn desfazer(&mut self) {
        self.marcas = self.confirmadas.clone();
        self.pendente = false;
    }

    /// Por partição, a posição gravada: o que já foi tratado e confirmado.
    pub fn confirmadas(&self) -> BTreeMap<(String, u32), u64> {
        self.confirmadas
            .iter()
            .map(|(chave, marca)| (chave.clone(), marca.posicao))
            .collect()
    }

    /// Por partição, até onde o leitor chegou: a marca de frescor (P20).
    pub fn frescor(&self) -> &BTreeMap<(String, u32), Marca> {
        &self.marcas
    }

    /// Quantas entradas, somando as partições da vista, o leitor ainda não tratou. Uma partição que não responde
    /// agora (num nó parado) fica fora da soma.
    pub fn atraso(&self, eco: &(impl Vista + ?Sized)) -> u64 {
        eco.particoes_lidas()
            .into_iter()
            .map(|chave| {
                let lidas = self.marcas.get(&chave).map_or(0, |m| m.posicao);
                eco.total(&chave.0, chave.1)
                    .map_or(0, |total| total.saturating_sub(lidas))
            })
            .sum()
    }

    fn gravar(&self) -> io::Result<()> {
        let arquivo = Arquivo {
            particoes: self
                .marcas
                .iter()
                .map(|((fonte, indice), m)| Posicao {
                    fonte: fonte.clone(),
                    indice: *indice,
                    posicao: m.posicao,
                    instante: m.instante,
                })
                .collect(),
        };
        if let Some(pai) = self.caminho.parent() {
            fs::create_dir_all(pai)?;
        }
        gravar_atomicamente(
            &self.caminho,
            &serde_json::to_vec(&arquivo).map_err(io::Error::other)?,
        )
    }
}
