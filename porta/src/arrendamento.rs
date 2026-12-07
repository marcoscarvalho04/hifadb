//! Troca de decisor por época com arrendamento (ARQUITETURA 15.3; ROTEIRO, decisão 6).
//!
//! Cada época é um registro criado com exclusividade: só uma candidata vence a corrida por uma época. A dona a renova
//! regravando o próprio registro, e só decide enquanto o relógio está antes do vencimento menos uma margem. Quem quer
//! assumir só toma a época seguinte depois do vencimento da mais alta. Entre o último instante em que a antiga decide
//! e o primeiro em que a nova decide fica sempre a margem, e nunca há dois decisores ao mesmo tempo.
//!
//! O vencimento é o relógio de quem grava, comparado com o de quem lê: a diferença entre os relógios das máquinas tem
//! de ficar abaixo da margem.
//!
//! As épocas ficam num diretório compartilhado (um volume entre containers da mesma máquina) ou num balde do GCS, para
//! candidatas em máquinas diferentes (spec 33).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize)]
pub struct ConfiguracaoDeArrendamento {
    /// Diretório compartilhado pelas candidatas. Ou ele, ou `gcs`.
    #[serde(default)]
    pub diretorio: Option<PathBuf>,
    #[serde(default)]
    pub gcs: Option<ConfiguracaoDoGcs>,
    pub duracao_ms: u64,
    /// Quem se candidata: aparece no registro da época.
    pub dono: String,
}

impl ConfiguracaoDeArrendamento {
    pub fn em_diretorio(diretorio: &Path, duracao_ms: u64, dono: &str) -> Self {
        ConfiguracaoDeArrendamento {
            diretorio: Some(diretorio.to_path_buf()),
            gcs: None,
            duracao_ms,
            dono: dono.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConfiguracaoDoGcs {
    pub balde: String,
    /// As épocas são os objetos `<prefixo>/epoca-<n>.json`.
    pub prefixo: String,
    /// Só para testes e emuladores; o padrão é a API do GCS.
    #[serde(default = "api_do_gcs")]
    pub api: String,
    /// Só para testes; o padrão é o servidor de metadados da VM.
    #[serde(default = "metadados_da_vm")]
    pub metadados: String,
}

fn api_do_gcs() -> String {
    "https://storage.googleapis.com".into()
}

fn metadados_da_vm() -> String {
    "http://metadata.google.internal".into()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Epoca {
    pub dono: String,
    pub vence_em: i64,
}

/// Um registro que ainda não pôde ser lido conta como arrendamento válido: na dúvida, ninguém assume.
fn epoca_ou_valida(bytes: Option<&[u8]>) -> Epoca {
    bytes
        .and_then(|b| serde_json::from_slice(b).ok())
        .unwrap_or(Epoca {
            dono: String::new(),
            vence_em: i64::MAX,
        })
}

pub fn agora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn nome(epoca: u64) -> String {
    format!("epoca-{epoca:020}.json")
}

fn numero(nome: &str) -> Option<u64> {
    nome.strip_prefix("epoca-")?
        .strip_suffix(".json")?
        .parse()
        .ok()
}

/// Onde as épocas ficam. A geração identifica uma gravação do registro: regravar exige a geração da última gravação
/// de quem regrava.
trait Epocas: Send + Sync {
    /// O número da época mais alta, sem ler o que está nela.
    fn maior(&self) -> io::Result<Option<u64>>;
    /// A época mais alta e o que está nela.
    fn mais_alta(&self) -> io::Result<Option<(u64, Epoca)>>;
    /// Cria a época `n` e devolve a geração; `None` se outra candidata já a criou.
    fn criar(&self, n: u64, epoca: &Epoca) -> io::Result<Option<u64>>;
    /// Regrava a época `n` e devolve a nova geração; `None` se o registro mudou desde a gravação `geracao`.
    fn regravar(&self, n: u64, epoca: &Epoca, geracao: u64) -> io::Result<Option<u64>>;
}

struct Diretorio(PathBuf);

fn gravar(arquivo: &mut File, epoca: &Epoca) -> io::Result<()> {
    arquivo.write_all(&serde_json::to_vec(epoca).map_err(io::Error::other)?)?;
    arquivo.sync_all()
}

impl Epocas for Diretorio {
    fn maior(&self) -> io::Result<Option<u64>> {
        if !self.0.exists() {
            return Ok(None);
        }
        let mut maior = None;
        for item in fs::read_dir(&self.0)? {
            maior = maior.max(numero(&item?.file_name().to_string_lossy()));
        }
        Ok(maior)
    }

    fn mais_alta(&self) -> io::Result<Option<(u64, Epoca)>> {
        let Some(n) = self.maior()? else {
            return Ok(None);
        };
        let bytes = fs::read(self.0.join(nome(n))).ok();
        Ok(Some((n, epoca_ou_valida(bytes.as_deref()))))
    }

    fn criar(&self, n: u64, epoca: &Epoca) -> io::Result<Option<u64>> {
        fs::create_dir_all(&self.0)?;
        let mut arquivo = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.0.join(nome(n)))
        {
            Ok(arquivo) => arquivo,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(None),
            Err(e) => return Err(e),
        };
        gravar(&mut arquivo, epoca)?;
        Ok(Some(0))
    }

    /// No diretório só a dona grava o próprio arquivo, e quem a supera cria outro: não há geração a conferir.
    fn regravar(&self, n: u64, epoca: &Epoca, _geracao: u64) -> io::Result<Option<u64>> {
        let destino = self.0.join(nome(n));
        let temporario = destino.with_extension("tmp");
        gravar(&mut File::create(&temporario)?, epoca)?;
        fs::rename(&temporario, &destino)?;
        Ok(Some(0))
    }
}

/// As épocas num balde do GCS, pela API JSON (spec 33). Criar é enviar com `ifGenerationMatch=0`; regravar, com a
/// geração da última gravação. A leitura e a listagem do GCS são fortemente consistentes.
struct Gcs {
    configuracao: ConfiguracaoDoGcs,
    agente: ureq::Agent,
    /// O token de acesso e até quando ele é reusado.
    token: Mutex<Option<(String, Instant)>>,
}

/// O GCS aceita uma gravação por segundo no mesmo objeto, e responde 429 acima disso. A renovação regrava a época a
/// cada quarto da duração; com 4 s, uma vez por segundo.
pub const DURACAO_MINIMA_NO_GCS_MS: u64 = 4_000;

/// O token é trocado 60 s antes de vencer.
const FOLGA_DO_TOKEN: Duration = Duration::from_secs(60);

fn falha_do_gcs(e: ureq::Error) -> io::Error {
    match e {
        ureq::Error::Status(status, resposta) => io::Error::other(format!(
            "o GCS respondeu {status}: {}",
            resposta.into_string().unwrap_or_default()
        )),
        ureq::Error::Transport(t) => io::Error::other(format!("o GCS não respondeu: {t}")),
    }
}

fn json(resposta: ureq::Response) -> io::Result<Value> {
    serde_json::from_reader(resposta.into_reader().take(1 << 20)).map_err(io::Error::other)
}

impl Gcs {
    fn novo(configuracao: ConfiguracaoDoGcs) -> Gcs {
        Gcs {
            configuracao,
            agente: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(1))
                .timeout(Duration::from_secs(3))
                .build(),
            token: Mutex::new(None),
        }
    }

    fn token(&self) -> io::Result<String> {
        let mut guardado = self.token.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((token, ate)) = guardado.as_ref()
            && Instant::now() < *ate
        {
            return Ok(token.clone());
        }
        let resposta: Value = self
            .agente
            .get(&format!(
                "{}/computeMetadata/v1/instance/service-accounts/default/token",
                self.configuracao.metadados
            ))
            .set("Metadata-Flavor", "Google")
            .call()
            .map_err(falha_do_gcs)
            .and_then(json)?;
        let (Some(token), Some(segundos)) = (
            resposta["access_token"].as_str(),
            resposta["expires_in"].as_u64(),
        ) else {
            return Err(io::Error::other("os metadados não deram um token"));
        };
        let ate = Instant::now() + Duration::from_secs(segundos).saturating_sub(FOLGA_DO_TOKEN);
        *guardado = Some((token.to_string(), ate));
        Ok(token.to_string())
    }

    fn objeto(&self, n: u64) -> String {
        format!("{}/{}", self.configuracao.prefixo, nome(n))
    }

    fn enviar(&self, n: u64, epoca: &Epoca, condicao: u64) -> io::Result<Option<u64>> {
        let c = &self.configuracao;
        let resposta = self
            .agente
            .post(&format!("{}/upload/storage/v1/b/{}/o", c.api, c.balde))
            .query("uploadType", "media")
            .query("name", &self.objeto(n))
            .query("ifGenerationMatch", &condicao.to_string())
            .set("Authorization", &format!("Bearer {}", self.token()?))
            .set("Content-Type", "application/json")
            .send_bytes(&serde_json::to_vec(epoca).map_err(io::Error::other)?);
        match resposta {
            Ok(resposta) => {
                let objeto = json(resposta)?;
                objeto["generation"]
                    .as_str()
                    .and_then(|g| g.parse().ok())
                    .map(Some)
                    .ok_or_else(|| io::Error::other("o GCS não deu a geração do objeto"))
            }
            // A condição falhou: o objeto já existe, ou mudou desde a gravação `condicao`.
            Err(ureq::Error::Status(412, _)) => Ok(None),
            Err(e) => Err(falha_do_gcs(e)),
        }
    }
}

impl Epocas for Gcs {
    fn maior(&self) -> io::Result<Option<u64>> {
        let c = &self.configuracao;
        let prefixo = format!("{}/", c.prefixo);
        let mut maior = None;
        let mut pagina: Option<String> = None;
        loop {
            let mut pedido = self
                .agente
                .get(&format!("{}/storage/v1/b/{}/o", c.api, c.balde))
                .query("prefix", &prefixo)
                .query("fields", "items(name),nextPageToken")
                .set("Authorization", &format!("Bearer {}", self.token()?));
            if let Some(pagina) = &pagina {
                pedido = pedido.query("pageToken", pagina);
            }
            let lista = pedido.call().map_err(falha_do_gcs).and_then(json)?;
            for item in lista["items"].as_array().into_iter().flatten() {
                let numero = item["name"]
                    .as_str()
                    .and_then(|n| n.strip_prefix(&prefixo))
                    .and_then(numero);
                maior = maior.max(numero);
            }
            match lista["nextPageToken"].as_str() {
                Some(proxima) => pagina = Some(proxima.to_string()),
                None => break,
            }
        }
        Ok(maior)
    }

    fn mais_alta(&self) -> io::Result<Option<(u64, Epoca)>> {
        let Some(n) = self.maior()? else {
            return Ok(None);
        };
        let c = &self.configuracao;
        let resposta = self
            .agente
            .get(&format!(
                "{}/storage/v1/b/{}/o/{}",
                c.api,
                c.balde,
                crate::http::codificar(&self.objeto(n), false)
            ))
            .query("alt", "media")
            .set("Authorization", &format!("Bearer {}", self.token()?))
            .call()
            .map_err(falha_do_gcs)?;
        let mut bytes = Vec::new();
        resposta
            .into_reader()
            .take(64 << 10)
            .read_to_end(&mut bytes)?;
        Ok(Some((n, epoca_ou_valida(Some(&bytes)))))
    }

    fn criar(&self, n: u64, epoca: &Epoca) -> io::Result<Option<u64>> {
        self.enviar(n, epoca, 0)
    }

    fn regravar(&self, n: u64, epoca: &Epoca, geracao: u64) -> io::Result<Option<u64>> {
        self.enviar(n, epoca, geracao)
    }
}

/// Quem disputa o arrendamento: onde as épocas ficam, a duração e o nome que vai no registro.
pub struct Candidata {
    epocas: Box<dyn Epocas>,
    duracao_ms: u64,
    dono: String,
}

impl Candidata {
    /// Recusa a configuração com `diretorio` e `gcs` juntos, ou sem nenhum dos dois.
    pub fn nova(configuracao: &ConfiguracaoDeArrendamento) -> io::Result<Arc<Candidata>> {
        let epocas: Box<dyn Epocas> = match (&configuracao.diretorio, &configuracao.gcs) {
            (Some(diretorio), None) => Box::new(Diretorio(diretorio.clone())),
            (None, Some(_)) if configuracao.duracao_ms < DURACAO_MINIMA_NO_GCS_MS => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "o GCS aceita uma gravação por segundo no mesmo objeto, e a renovação regrava a época a \
                         cada quarto da duração: no GCS, a duração mínima é de {DURACAO_MINIMA_NO_GCS_MS} ms"
                    ),
                ));
            }
            (None, Some(gcs)) => Box::new(Gcs::novo(gcs.clone())),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "o arrendamento fica em `diretorio` ou em `gcs`: um dos dois, e só um",
                ));
            }
        };
        Ok(Arc::new(Candidata {
            epocas,
            duracao_ms: configuracao.duracao_ms,
            dono: configuracao.dono.clone(),
        }))
    }

    /// A época mais alta e o que está nela.
    pub fn mais_alta(&self) -> io::Result<Option<(u64, Epoca)>> {
        self.epocas.mais_alta()
    }

    /// De quanto em quanto tempo a dona renova, e a réplica olha se a época venceu: um quarto da duração.
    pub fn intervalo_ms(&self) -> u64 {
        (self.duracao_ms / 4).max(1)
    }

    /// Cria a época `n`. Se outra candidata já a criou, devolve `None`: a criação exclusiva decide a corrida.
    pub fn tomar(self: &Arc<Self>, n: u64) -> io::Result<Option<Arrendamento>> {
        let vence_em = agora_ms() + self.duracao_ms as i64;
        let epoca = Epoca {
            dono: self.dono.clone(),
            vence_em,
        };
        Ok(self.epocas.criar(n, &epoca)?.map(|geracao| Arrendamento {
            candidata: Arc::clone(self),
            epoca: n,
            vence_em,
            geracao,
        }))
    }

    /// Toma a época seguinte se não há nenhuma ou se a mais alta já venceu.
    pub fn tomar_se_livre(self: &Arc<Self>) -> io::Result<Option<Arrendamento>> {
        match self.mais_alta()? {
            None => self.tomar(1),
            Some((n, epoca)) if epoca.vence_em <= agora_ms() => self.tomar(n + 1),
            Some(_) => Ok(None),
        }
    }
}

pub struct Arrendamento {
    candidata: Arc<Candidata>,
    pub epoca: u64,
    vence_em: i64,
    geracao: u64,
}

impl Arrendamento {
    fn margem(&self) -> i64 {
        (self.candidata.duracao_ms / 5) as i64
    }

    /// Até quando esta dona pode decidir.
    pub fn valido_ate(&self) -> i64 {
        self.vence_em - self.margem()
    }

    fn superado(&self) -> io::Result<bool> {
        Ok(self
            .candidata
            .epocas
            .maior()?
            .is_some_and(|n| n > self.epoca))
    }

    /// Estende o arrendamento. Devolve `false` se a dona foi deposta: a validade já tinha passado, uma época maior
    /// existe, o registro mudou desde a última gravação dela, ou a regravação terminou tarde demais para quem lê ter
    /// visto a extensão a tempo. Um erro não depõe: a validade de antes continua, e quem chama tenta de novo.
    pub fn renovar(&mut self) -> io::Result<bool> {
        let limite = self.valido_ate();
        let inicio = agora_ms();
        if inicio >= limite || self.superado()? {
            return Ok(false);
        }
        let vence_em = inicio + self.candidata.duracao_ms as i64;
        let epoca = Epoca {
            dono: self.candidata.dono.clone(),
            vence_em,
        };
        let Some(geracao) = self
            .candidata
            .epocas
            .regravar(self.epoca, &epoca, self.geracao)?
        else {
            return Ok(false);
        };
        self.geracao = geracao;
        if agora_ms() >= limite || self.superado()? {
            return Ok(false);
        }
        self.vence_em = vence_em;
        Ok(true)
    }

    pub fn intervalo_de_renovacao_ms(&self) -> u64 {
        self.candidata.intervalo_ms()
    }

    /// Depois de deposta, toma a época seguinte se a mais alta ainda é a desta dona e já venceu: ninguém decidiu
    /// depois dela, então o registro daqui está completo. `Ok(None)` enquanto a época ainda vale; `Err` com
    /// `ErrorKind::AlreadyExists` quando outra dona tomou uma época maior, e esta não retoma nunca mais.
    pub fn retomar(&self) -> io::Result<Option<Arrendamento>> {
        match self.candidata.mais_alta()? {
            Some((n, epoca)) if n == self.epoca && epoca.vence_em <= agora_ms() => {
                self.candidata.tomar(n + 1)
            }
            Some((n, _)) if n > self.epoca => Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("a época {n} é de outra dona"),
            )),
            _ => Ok(None),
        }
    }
}
