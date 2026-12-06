//! Troca de decisor por época com arrendamento (ARQUITETURA 15.3; ROTEIRO, decisão 6).
//!
//! Cada época é um arquivo `epoca-<n>.json`, criado com exclusividade: só um processo vence a corrida por uma época. O
//! dono a renova regravando o próprio arquivo, e só decide enquanto o relógio está antes do vencimento menos uma
//! margem. Quem quer assumir só toma a época seguinte depois do vencimento da mais alta. Entre o último instante em que
//! o antigo decide e o primeiro em que o novo decide fica sempre a margem, e nunca há dois decisores ao mesmo tempo.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize)]
pub struct ConfiguracaoDeArrendamento {
    /// Diretório compartilhado pelos candidatos a decisor.
    pub diretorio: PathBuf,
    pub duracao_ms: u64,
    /// Quem se candidata: aparece no arquivo da época.
    pub dono: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Epoca {
    pub dono: String,
    pub vence_em: i64,
}

pub fn agora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn caminho(diretorio: &Path, epoca: u64) -> PathBuf {
    diretorio.join(format!("epoca-{epoca:020}.json"))
}

/// A época mais alta e o que está nela. Um arquivo que ainda não pôde ser lido (acabou de ser criado) conta como
/// arrendamento válido: na dúvida, ninguém assume.
pub fn mais_alta(diretorio: &Path) -> io::Result<Option<(u64, Epoca)>> {
    if !diretorio.exists() {
        return Ok(None);
    }
    let mut maior = None;
    for item in fs::read_dir(diretorio)? {
        let nome = item?.file_name().to_string_lossy().into_owned();
        if let Some(n) = nome
            .strip_prefix("epoca-")
            .and_then(|r| r.strip_suffix(".json"))
            .and_then(|n| n.parse::<u64>().ok())
        {
            maior = maior.max(Some(n));
        }
    }
    let Some(n) = maior else { return Ok(None) };
    let epoca = fs::read(caminho(diretorio, n))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Epoca {
            dono: String::new(),
            vence_em: i64::MAX,
        });
    Ok(Some((n, epoca)))
}

pub struct Arrendamento {
    configuracao: ConfiguracaoDeArrendamento,
    pub epoca: u64,
    vence_em: i64,
}

fn gravar(arquivo: &mut File, epoca: &Epoca) -> io::Result<()> {
    arquivo.write_all(&serde_json::to_vec(epoca).map_err(io::Error::other)?)?;
    arquivo.sync_all()
}

/// Cria a época `n`. Se outro já a criou, devolve `None`: a criação exclusiva é o que decide a corrida.
pub fn tomar(
    configuracao: &ConfiguracaoDeArrendamento,
    n: u64,
) -> io::Result<Option<Arrendamento>> {
    fs::create_dir_all(&configuracao.diretorio)?;
    let mut arquivo = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(caminho(&configuracao.diretorio, n))
    {
        Ok(arquivo) => arquivo,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(None),
        Err(e) => return Err(e),
    };
    let vence_em = agora_ms() + configuracao.duracao_ms as i64;
    gravar(
        &mut arquivo,
        &Epoca {
            dono: configuracao.dono.clone(),
            vence_em,
        },
    )?;
    Ok(Some(Arrendamento {
        configuracao: configuracao.clone(),
        epoca: n,
        vence_em,
    }))
}

/// Toma a época seguinte se não há nenhuma ou se a mais alta já venceu.
pub fn tomar_se_livre(
    configuracao: &ConfiguracaoDeArrendamento,
) -> io::Result<Option<Arrendamento>> {
    match mais_alta(&configuracao.diretorio)? {
        None => tomar(configuracao, 1),
        Some((n, epoca)) if epoca.vence_em <= agora_ms() => tomar(configuracao, n + 1),
        Some(_) => Ok(None),
    }
}

impl Arrendamento {
    fn margem(&self) -> i64 {
        (self.configuracao.duracao_ms / 5) as i64
    }

    /// Até quando este dono pode decidir.
    pub fn valido_ate(&self) -> i64 {
        self.vence_em - self.margem()
    }

    fn superado(&self) -> io::Result<bool> {
        Ok(mais_alta(&self.configuracao.diretorio)?.is_some_and(|(n, _)| n > self.epoca))
    }

    /// Estende o arrendamento. Devolve `false` se o dono foi deposto: a validade já tinha passado, uma época maior
    /// existe, ou a regravação terminou tarde demais para quem lê o arquivo ter visto a extensão a tempo.
    pub fn renovar(&mut self) -> io::Result<bool> {
        let limite = self.valido_ate();
        let inicio = agora_ms();
        if inicio >= limite || self.superado()? {
            return Ok(false);
        }
        let vence_em = inicio + self.configuracao.duracao_ms as i64;
        let destino = caminho(&self.configuracao.diretorio, self.epoca);
        let temporario = destino.with_extension("tmp");
        gravar(
            &mut File::create(&temporario)?,
            &Epoca {
                dono: self.configuracao.dono.clone(),
                vence_em,
            },
        )?;
        fs::rename(&temporario, &destino)?;
        if agora_ms() >= limite || self.superado()? {
            return Ok(false);
        }
        self.vence_em = vence_em;
        Ok(true)
    }

    pub fn intervalo_de_renovacao_ms(&self) -> u64 {
        (self.configuracao.duracao_ms / 4).max(1)
    }
}
