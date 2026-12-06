//! O cofre (MODELO 11; ARQUITETURA 9.2): o conteúdo pessoal de cada titular, cifrado com uma chave por finalidade.
//!
//! No grafo fica só a referência `cofre:<titular>/<n>`. Esquecer é destruir chaves: o conteúdo daquela finalidade
//! fica ilegível em todo lugar ao mesmo tempo, e o registro continua estruturalmente intacto (P1, P23).

pub mod esquecedor;

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

pub use esquecedor::Esquecedor;

/// A chave de uma finalidade, guardada pelo guardião do titular.
#[derive(Serialize, Deserialize)]
struct Chave {
    /// 32 bytes, em hexadecimal.
    chave: String,
    /// Instante (ms) a partir do qual a chave se destrói: o esquecimento programado.
    validade: Option<i64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Guardiao {
    chaves: BTreeMap<String, Chave>,
}

/// Uma linha de `conteudo.jsonl`.
#[derive(Serialize, Deserialize)]
struct Linha {
    referencia: String,
    finalidade: String,
    nonce: String,
    cifrado: String,
}

pub struct Cofre {
    diretorio: PathBuf,
}

fn invalido(motivo: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, motivo)
}

fn titular_valido(titular: &str) -> bool {
    !titular.is_empty()
        && titular
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '_' | '-'))
}

fn finalidade_valida(finalidade: &str) -> bool {
    !finalidade.is_empty()
        && finalidade
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '_' | '-'))
}

/// Nome de pasta injetivo: `_` vira `_5f` e `:` vira `_3a`.
fn pasta_do_titular(titular: &str) -> String {
    titular.replace('_', "_5f").replace(':', "_3a")
}

fn titular_da_pasta(pasta: &str) -> String {
    pasta.replace("_3a", ":").replace("_5f", "_")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> io::Result<Vec<u8>> {
    if !texto.len().is_multiple_of(2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "hexadecimal ímpar",
        ));
    }
    (0..texto.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&texto[i..i + 2], 16)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "hexadecimal inválido"))
        })
        .collect()
}

/// Liga o cifrado ao lugar dele: trocar um conteúdo de titular, de referência ou de finalidade falha a autenticação.
fn associados(titular: &str, referencia: &str, finalidade: &str) -> String {
    format!("{titular}|{referencia}|{finalidade}")
}

fn gravar_atomicamente(caminho: &Path, conteudo: &[u8]) -> io::Result<()> {
    let temporario = caminho.with_extension("tmp");
    let mut arquivo = File::create(&temporario)?;
    arquivo.write_all(conteudo)?;
    arquivo.sync_all()?;
    fs::rename(&temporario, caminho)?;
    if let Some(pai) = caminho.parent()
        && let Ok(pasta) = File::open(pai)
    {
        let _ = pasta.sync_all();
    }
    Ok(())
}

impl Cofre {
    pub fn abrir(diretorio: &Path) -> io::Result<Cofre> {
        let diretorio = diretorio.join("cofre");
        fs::create_dir_all(&diretorio)?;
        Ok(Cofre { diretorio })
    }

    fn pasta(&self, titular: &str) -> io::Result<PathBuf> {
        if !titular_valido(titular) {
            return Err(invalido(format!("titular inválido: {titular:?}")));
        }
        Ok(self.diretorio.join(pasta_do_titular(titular)))
    }

    fn guardiao(&self, pasta: &Path) -> io::Result<Guardiao> {
        let caminho = pasta.join("chaves.json");
        if !caminho.exists() {
            return Ok(Guardiao::default());
        }
        serde_json::from_slice(&fs::read(caminho)?).map_err(io::Error::other)
    }

    fn gravar_guardiao(&self, pasta: &Path, guardiao: &Guardiao) -> io::Result<()> {
        let conteudo = serde_json::to_vec(guardiao).map_err(io::Error::other)?;
        gravar_atomicamente(&pasta.join("chaves.json"), &conteudo)
    }

    fn linhas(&self, pasta: &Path) -> io::Result<Vec<Linha>> {
        let caminho = pasta.join("conteudo.jsonl");
        if !caminho.exists() {
            return Ok(Vec::new());
        }
        BufReader::new(File::open(caminho)?)
            .lines()
            .filter(|l| l.as_ref().map_or(true, |l| !l.trim().is_empty()))
            .map(|l| serde_json::from_str(&l?).map_err(io::Error::other))
            .collect()
    }

    /// Cifra `texto` com a chave da finalidade (criada se não existe, com a validade dada) e devolve a referência.
    pub fn guardar(
        &self,
        titular: &str,
        finalidade: &str,
        texto: &str,
        validade: Option<i64>,
    ) -> io::Result<String> {
        if !finalidade_valida(finalidade) {
            return Err(invalido(format!("finalidade inválida: {finalidade:?}")));
        }
        let pasta = self.pasta(titular)?;
        fs::create_dir_all(&pasta)?;
        let mut guardiao = self.guardiao(&pasta)?;
        if !guardiao.chaves.contains_key(finalidade) {
            let chave = XChaCha20Poly1305::generate_key(&mut OsRng);
            guardiao.chaves.insert(
                finalidade.into(),
                Chave {
                    chave: hex(&chave),
                    validade,
                },
            );
            self.gravar_guardiao(&pasta, &guardiao)?;
        }
        let chave = de_hex(&guardiao.chaves[finalidade].chave)?;
        let cifra = XChaCha20Poly1305::new(Key::from_slice(&chave));
        let referencia = format!("cofre:{titular}/{}", self.linhas(&pasta)?.len() + 1);
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let aad = associados(titular, &referencia, finalidade);
        let cifrado = cifra
            .encrypt(
                &nonce,
                Payload {
                    msg: texto.as_bytes(),
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| io::Error::other("falha ao cifrar"))?;
        let linha = Linha {
            referencia: referencia.clone(),
            finalidade: finalidade.into(),
            nonce: hex(&nonce),
            cifrado: hex(&cifrado),
        };
        let mut texto_da_linha = serde_json::to_vec(&linha).map_err(io::Error::other)?;
        texto_da_linha.push(b'\n');
        let mut arquivo = OpenOptions::new()
            .create(true)
            .append(true)
            .open(pasta.join("conteudo.jsonl"))?;
        arquivo.write_all(&texto_da_linha)?;
        arquivo.sync_data()?;
        Ok(referencia)
    }

    /// O texto guardado; `None` se a chave da finalidade foi destruída. Cifrado adulterado é erro, nunca texto errado.
    pub fn ler(&self, referencia: &str) -> io::Result<Option<String>> {
        let (titular, _) = referencia
            .strip_prefix("cofre:")
            .and_then(|r| r.rsplit_once('/'))
            .ok_or_else(|| invalido(format!("referência inválida: {referencia}")))?;
        let pasta = self.pasta(titular)?;
        let Some(linha) = self
            .linhas(&pasta)?
            .into_iter()
            .find(|l| l.referencia == referencia)
        else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("sem conteúdo: {referencia}"),
            ));
        };
        let guardiao = self.guardiao(&pasta)?;
        let Some(chave) = guardiao.chaves.get(&linha.finalidade) else {
            return Ok(None);
        };
        let chave = de_hex(&chave.chave)?;
        let nonce = de_hex(&linha.nonce)?;
        if nonce.len() != 24 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "nonce inválido"));
        }
        let cifra = XChaCha20Poly1305::new(Key::from_slice(&chave));
        let aad = associados(titular, referencia, &linha.finalidade);
        let claro = cifra
            .decrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &de_hex(&linha.cifrado)?,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "o conteúdo não passou na autenticação",
                )
            })?;
        String::from_utf8(claro)
            .map(Some)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "não é UTF-8"))
    }

    /// Destrói as chaves das finalidades: o arquivo do guardião é regravado sem elas. Devolve as que existiam.
    pub fn esquecer(&self, titular: &str, finalidades: &[String]) -> io::Result<Vec<String>> {
        let pasta = self.pasta(titular)?;
        if !pasta.exists() {
            return Ok(Vec::new());
        }
        let mut guardiao = self.guardiao(&pasta)?;
        let destruidas: Vec<String> = finalidades
            .iter()
            .filter(|f| guardiao.chaves.remove(*f).is_some())
            .cloned()
            .collect();
        if !destruidas.is_empty() {
            self.gravar_guardiao(&pasta, &guardiao)?;
        }
        Ok(destruidas)
    }

    /// As finalidades com chave viva.
    pub fn finalidades(&self, titular: &str) -> io::Result<Vec<String>> {
        let pasta = self.pasta(titular)?;
        Ok(self.guardiao(&pasta)?.chaves.into_keys().collect())
    }

    /// (titular, finalidade) cuja validade chegou em `agora`.
    pub fn vencidas(&self, agora: i64) -> io::Result<Vec<(String, String)>> {
        let mut vencidas = Vec::new();
        for item in fs::read_dir(&self.diretorio)? {
            let item = item?;
            if !item.file_type()?.is_dir() {
                continue;
            }
            let titular = titular_da_pasta(&item.file_name().to_string_lossy());
            for (finalidade, chave) in self.guardiao(&item.path())?.chaves {
                if chave.validade.is_some_and(|v| v <= agora) {
                    vencidas.push((titular.clone(), finalidade));
                }
            }
        }
        vencidas.sort();
        Ok(vencidas)
    }
}
