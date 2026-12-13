//! O cofre (MODELO 11; ARQUITETURA 9.2): o conteúdo pessoal de cada titular, cifrado com uma chave por finalidade.
//!
//! No grafo fica só a referência `cofre:<titular>/<n>`. Esquecer é destruir chaves: o conteúdo daquela finalidade
//! fica ilegível em todo lugar ao mesmo tempo, e o registro continua estruturalmente intacto (P1, P23).

pub mod esquecedor;

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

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

/// Uma linha de `titulares.jsonl` (spec 53): a impressão da chave natural e a entidade emitida para ela.
#[derive(Clone, Serialize, Deserialize)]
struct Emissao {
    impressao: String,
    entidade: String,
}

/// O índice dos titulares, em memória e em `titulares.jsonl`. A chave natural nunca é gravada: só a impressão.
#[derive(Default)]
struct Indice {
    por_impressao: HashMap<String, String>,
    emitidas: HashMap<String, String>,
}

pub struct Cofre {
    diretorio: PathBuf,
    /// O segredo das impressões (32 bytes), criado na primeira abertura.
    segredo: Vec<u8>,
    indice: Mutex<Indice>,
    /// Guardar e destruir chaves são ler-e-gravar: uma escrita de cada vez neste processo.
    escrita: Mutex<()>,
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

/// Bytes da fonte de aleatoriedade do sistema, a mesma das chaves do cofre: quem precisa de um segredo (o token da
/// memória, spec 60) não traz outra dependência para isso.
pub fn bytes_aleatorios<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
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
        let caminho = diretorio.join("segredo");
        if !caminho.exists() {
            let mut novo = [0u8; 32];
            OsRng.fill_bytes(&mut novo);
            gravar_atomicamente(&caminho, hex(&novo).as_bytes())?;
        }
        let segredo = de_hex(fs::read_to_string(&caminho)?.trim())?;
        let mut indice = Indice::default();
        let titulares = diretorio.join("titulares.jsonl");
        if titulares.exists() {
            for linha in BufReader::new(File::open(titulares)?).lines() {
                let linha = linha?;
                if linha.trim().is_empty() {
                    continue;
                }
                let e: Emissao = serde_json::from_str(&linha).map_err(io::Error::other)?;
                indice
                    .emitidas
                    .insert(e.entidade.clone(), e.impressao.clone());
                indice.por_impressao.insert(e.impressao, e.entidade);
            }
        }
        Ok(Cofre {
            diretorio,
            segredo,
            indice: Mutex::new(indice),
            escrita: Mutex::new(()),
        })
    }

    fn indice(&self) -> MutexGuard<'_, Indice> {
        self.indice.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn impressao(&self, tipo: &str, chave: &str) -> String {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.segredo)
            .expect("HMAC aceita chave de qualquer tamanho");
        mac.update(tipo.as_bytes());
        mac.update(b"|");
        mac.update(chave.as_bytes());
        hex(&mac.finalize().into_bytes())
    }

    /// O identificador opaco da pessoa de chave natural `chave` (spec 53): o mesmo enquanto o titular não for
    /// esquecido por inteiro. A entidade é aleatória, e não derivada da chave.
    pub fn emitir(&self, tipo: &str, chave: &str) -> io::Result<String> {
        if !titular_valido(tipo) || tipo.ends_with(':') {
            return Err(invalido(format!("tipo de titular inválido: {tipo:?}")));
        }
        if chave.is_empty() {
            return Err(invalido("chave natural vazia".into()));
        }
        let impressao = self.impressao(tipo, chave);
        let mut indice = self.indice();
        if let Some(entidade) = indice.por_impressao.get(&impressao) {
            return Ok(entidade.clone());
        }
        let mut bytes = [0u8; 16];
        OsRng.fill_bytes(&mut bytes);
        let entidade = format!("{tipo}:{}", hex(&bytes));
        let emissao = Emissao {
            impressao: impressao.clone(),
            entidade: entidade.clone(),
        };
        let mut linha = serde_json::to_vec(&emissao).map_err(io::Error::other)?;
        linha.push(b'\n');
        let mut arquivo = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.diretorio.join("titulares.jsonl"))?;
        arquivo.write_all(&linha)?;
        arquivo.sync_data()?;
        indice.emitidas.insert(entidade.clone(), impressao.clone());
        indice.por_impressao.insert(impressao, entidade.clone());
        Ok(entidade)
    }

    /// A entidade foi emitida pelo cofre e o titular não foi esquecido por inteiro.
    pub fn emitido(&self, entidade: &str) -> bool {
        self.indice().emitidas.contains_key(entidade)
    }

    /// Tira o titular do índice: a mesma chave natural passa a receber outra entidade.
    fn desligar(&self, titular: &str) -> io::Result<()> {
        let mut indice = self.indice();
        let Some(impressao) = indice.emitidas.remove(titular) else {
            return Ok(());
        };
        indice.por_impressao.remove(&impressao);
        let mut conteudo = Vec::new();
        for (impressao, entidade) in &indice.por_impressao {
            let emissao = Emissao {
                impressao: impressao.clone(),
                entidade: entidade.clone(),
            };
            conteudo.extend(serde_json::to_vec(&emissao).map_err(io::Error::other)?);
            conteudo.push(b'\n');
        }
        gravar_atomicamente(&self.diretorio.join("titulares.jsonl"), &conteudo)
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
        let _escrita = self.escrita.lock().unwrap_or_else(PoisonError::into_inner);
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

    /// Destrói as chaves das finalidades: o arquivo do guardião é regravado sem elas. Devolve as que existiam. Sem
    /// nenhuma finalidade de pé, o titular sai também do índice de emissões (spec 53).
    pub fn esquecer(&self, titular: &str, finalidades: &[String]) -> io::Result<Vec<String>> {
        let _escrita = self.escrita.lock().unwrap_or_else(PoisonError::into_inner);
        let destruidas = self.destruir(titular, finalidades)?;
        if self.finalidades(titular)?.is_empty() {
            self.desligar(titular)?;
        }
        Ok(destruidas)
    }

    fn destruir(&self, titular: &str, finalidades: &[String]) -> io::Result<Vec<String>> {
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

    /// A finalidade com que a referência foi guardada, sem decifrar; `None` se a referência não existe (spec 54).
    pub fn finalidade_de(&self, referencia: &str) -> io::Result<Option<String>> {
        let (titular, _) = referencia
            .strip_prefix("cofre:")
            .and_then(|r| r.rsplit_once('/'))
            .ok_or_else(|| invalido(format!("referência inválida: {referencia}")))?;
        let pasta = self.pasta(titular)?;
        Ok(self
            .linhas(&pasta)?
            .into_iter()
            .find(|l| l.referencia == referencia)
            .map(|l| l.finalidade))
    }

    /// A chave da finalidade do titular tem validade e ela chegou em `agora`.
    pub fn vencida(&self, titular: &str, finalidade: &str, agora: i64) -> io::Result<bool> {
        let pasta = self.pasta(titular)?;
        Ok(self
            .guardiao(&pasta)?
            .chaves
            .get(finalidade)
            .and_then(|c| c.validade)
            .is_some_and(|v| v <= agora))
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
