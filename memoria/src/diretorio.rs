//! O diretório da memória: onde ele fica, o token, as permissões e a configuração da porta gerada a cada subida.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use porta::Configuracao;
use serde_json::{Value, json};

use crate::briefing;
use crate::consolidar::Consolidacao;
use crate::modelo;
use crate::varredura::{self, Limites};

/// O domínio vai dentro do binário: a memória de uma versão nunca abre com o domínio de outra.
pub const DOMINIO: &str = include_str!("../dominio.json");

pub const NOME_DO_PARTICIPANTE: &str = "memoria";
pub const PROPOSITO: &str = "lembrar";
/// O propósito que a porta exige para destruir a chave de um titular no cofre.
pub const PROPOSITO_DE_ESQUECER: &str = "esquecer";
pub const FONTE: &str = "memoria";
pub const OCIOSO_MINUTOS_PADRAO: f64 = 30.0;

/// O que a configuração escolhe da busca pelo sentido (spec 65).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sentido {
    pub modelo: String,
    /// O mais de threads que a vetorização usa.
    pub threads: usize,
}

impl Sentido {
    /// O que a configuração declarou em `sentido`; o que faltar, o padrão: o modelo do catálogo e metade dos núcleos,
    /// no mínimo 1.
    pub fn da_configuracao(configuracao: &Value, nucleos: usize) -> Sentido {
        let sentido = &configuracao["sentido"];
        Sentido {
            modelo: sentido["modelo"]
                .as_str()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(modelo::PADRAO)
                .to_string(),
            threads: sentido["threads"]
                .as_u64()
                .filter(|t| *t > 0)
                .map_or((nucleos / 2).max(1), |t| t as usize),
        }
    }
}

/// Os bytes do token, antes de virarem hexadecimal.
const BYTES_DO_TOKEN: usize = 32;

/// `MEMORIA_DIR` quando existe; senão `~/.memoria`.
pub fn resolver(memoria_dir: Option<OsString>, casa: Option<PathBuf>) -> io::Result<PathBuf> {
    match (memoria_dir, casa) {
        (Some(dir), _) if !dir.is_empty() => Ok(PathBuf::from(dir)),
        (_, Some(casa)) => Ok(casa.join(".memoria")),
        _ => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "sem MEMORIA_DIR e sem pasta pessoal: não há onde guardar a memória",
        )),
    }
}

pub fn do_ambiente() -> io::Result<PathBuf> {
    resolver(std::env::var_os("MEMORIA_DIR"), std::env::home_dir())
}

/// Os arquivos de um diretório da memória.
#[derive(Clone, Debug)]
pub struct Diretorio {
    pub raiz: PathBuf,
}

impl Diretorio {
    pub fn new(raiz: PathBuf) -> Diretorio {
        Diretorio { raiz }
    }

    pub fn trava(&self) -> PathBuf {
        self.raiz.join("trava")
    }

    pub fn token(&self) -> PathBuf {
        self.raiz.join("token")
    }

    pub fn servidor(&self) -> PathBuf {
        self.raiz.join("servidor.json")
    }

    pub fn log(&self) -> PathBuf {
        self.raiz.join("servidor.log")
    }

    pub fn configuracao(&self) -> PathBuf {
        self.raiz.join("configuracao.json")
    }

    /// Os eventos de hook que esperam o servidor, um arquivo por evento.
    pub fn fila(&self) -> PathBuf {
        self.raiz.join("fila")
    }

    /// O que cada sessão anotou para o próprio resumo.
    pub fn sessoes(&self) -> PathBuf {
        self.raiz.join("sessoes")
    }

    /// Os arquivos do modelo de embeddings (spec 65).
    pub fn modelo(&self) -> PathBuf {
        self.raiz.join("modelo")
    }

    /// A última falha de `memoria consolidar`, para `memoria estado`.
    pub fn falha_da_consolidacao(&self) -> PathBuf {
        self.raiz.join("consolidacao_falha.json")
    }

    /// Os padrões de caminho que a captura não observa.
    pub fn ignorar(&self) -> PathBuf {
        self.raiz.join("ignorar")
    }

    fn dominio(&self) -> PathBuf {
        self.raiz.join("dominio.json")
    }

    fn registro(&self) -> PathBuf {
        self.raiz.join("registro")
    }

    /// Cria o diretório, só do dono em unix (0700).
    pub fn preparar(&self) -> io::Result<()> {
        fs::create_dir_all(&self.raiz)?;
        restringir_diretorio(&self.raiz)
    }

    /// O token do diretório, criado na primeira vez.
    pub fn token_ou_criar(&self) -> io::Result<String> {
        match fs::read_to_string(self.token()) {
            Ok(token) => return Ok(token.trim().to_string()),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            Err(_) => {}
        }
        let token = hex(&cofre::bytes_aleatorios::<BYTES_DO_TOKEN>());
        gravar_privado(&self.token(), token.as_bytes())?;
        Ok(token)
    }

    pub fn ler_token(&self) -> io::Result<String> {
        Ok(fs::read_to_string(self.token())?.trim().to_string())
    }

    fn configuracao_anterior(&self) -> Value {
        fs::read(self.configuracao())
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or(Value::Null)
    }

    /// Os minutos sem pedido depois dos quais o servidor encerra: o que a configuração anterior declarou, se declarou.
    pub fn ocioso_minutos(&self) -> f64 {
        self.configuracao_anterior()["ocioso_minutos"]
            .as_f64()
            .filter(|m| *m > 0.0)
            .unwrap_or(OCIOSO_MINUTOS_PADRAO)
    }

    /// O tamanho máximo do briefing do `SessionStart`, em caracteres.
    pub fn briefing_caracteres(&self) -> usize {
        self.configuracao_anterior()["briefing_caracteres"]
            .as_u64()
            .filter(|c| *c > 0)
            .map_or(briefing::CARACTERES_PADRAO, |c| c as usize)
    }

    /// O modelo e as threads da busca pelo sentido.
    pub fn sentido(&self) -> Sentido {
        let nucleos = std::thread::available_parallelism().map_or(1, usize::from);
        Sentido::da_configuracao(&self.configuracao_anterior(), nucleos)
    }

    /// O executor, o disparo automático e o tempo limite do consolidador (spec 66).
    pub fn consolidacao(&self) -> Consolidacao {
        Consolidacao::da_configuracao(&self.configuracao_anterior())
    }

    /// Os dias sem acesso depois dos quais a varredura arquiva uma sessão e uma nota.
    pub fn limites_da_varredura(&self) -> Limites {
        let configuracao = self.configuracao_anterior();
        let dias = |campo: &str, padrao: f64| {
            configuracao[campo]
                .as_f64()
                .filter(|d| *d > 0.0)
                .unwrap_or(padrao)
        };
        Limites::em_dias(
            dias("sessao_dias_sem_acesso", varredura::SESSAO_DIAS_PADRAO),
            dias("nota_dias_sem_acesso", varredura::NOTA_DIAS_PADRAO),
        )
    }

    /// Grava o domínio embutido e a configuração da porta, e devolve a configuração. Ela é refeita a cada subida para
    /// acompanhar o binário; só `ocioso_minutos`, `briefing_caracteres`, os dias da varredura, `sentido` e `consolidar`
    /// são mantidos, porque são as escolhas do usuário.
    pub fn gerar_configuracao(&self, token: &str) -> io::Result<(Configuracao, f64)> {
        fs::write(self.dominio(), DOMINIO)?;
        let ocioso_minutos = self.ocioso_minutos();
        let briefing_caracteres = self.briefing_caracteres();
        let limites = self.limites_da_varredura();
        let sentido = self.sentido();
        let consolidacao = self.consolidacao();
        let texto = json!({
            "endereco": "127.0.0.1:0",
            "diretorio": self.registro(),
            "dominio": self.dominio(),
            "particoes": {FONTE: 1},
            "participantes": {token: {
                "nome": NOME_DO_PARTICIPANTE,
                "propositos": [PROPOSITO, PROPOSITO_DE_ESQUECER],
            }},
            "ocioso_minutos": ocioso_minutos,
            "briefing_caracteres": briefing_caracteres,
            "sessao_dias_sem_acesso": limites.sessao_em_dias(),
            "nota_dias_sem_acesso": limites.nota_em_dias(),
            "sentido": {"modelo": sentido.modelo, "threads": sentido.threads},
            "consolidar": consolidacao.para_configuracao(),
        });
        // A configuração carrega o token: só o dono lê.
        gravar_privado(
            &self.configuracao(),
            serde_json::to_string_pretty(&texto)?.as_bytes(),
        )?;
        let configuracao = Configuracao::de_arquivo(&self.configuracao())?;
        Ok((configuracao, ocioso_minutos))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Grava num temporário criado já só do dono (0600 em unix) e troca de uma vez: o conteúdo nunca fica legível a
/// outros, nem pela metade.
pub fn gravar_privado(caminho: &Path, conteudo: &[u8]) -> io::Result<()> {
    let temporario = caminho.with_extension("tmp");
    let _ = fs::remove_file(&temporario);
    let mut opcoes = OpenOptions::new();
    opcoes.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    let mut arquivo: File = opcoes.open(&temporario)?;
    arquivo.write_all(conteudo)?;
    arquivo.sync_all()?;
    fs::rename(&temporario, caminho)
}

#[cfg(unix)]
fn restringir_diretorio(caminho: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(caminho, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn restringir_diretorio(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    /// C4: com `MEMORIA_DIR`, é ele.
    #[test]
    fn c4_memoria_dir_vale_quando_existe() {
        let dir = resolver(Some("/tmp/x".into()), Some("/home/a".into())).unwrap();
        assert_eq!(dir, PathBuf::from("/tmp/x"));
    }

    /// C4: sem `MEMORIA_DIR`, é `~/.memoria`.
    #[test]
    fn c4_sem_memoria_dir_e_a_pasta_pessoal() {
        let dir = resolver(None, Some("/home/a".into())).unwrap();
        assert_eq!(dir, PathBuf::from("/home/a").join(".memoria"));
    }

    /// Spec 65, C15: sem `sentido.threads`, metade dos núcleos, no mínimo 1; o modelo padrão é o e5 pequeno.
    #[test]
    fn spec65_c15_threads_padrao_e_metade_dos_nucleos() {
        let vazia = json!({});
        assert_eq!(Sentido::da_configuracao(&vazia, 8).threads, 4);
        assert_eq!(Sentido::da_configuracao(&vazia, 1).threads, 1);
        assert_eq!(Sentido::da_configuracao(&vazia, 3).threads, 1);
        assert_eq!(Sentido::da_configuracao(&vazia, 8).modelo, modelo::PADRAO);
        let escolhida = json!({"sentido": {"threads": 2, "modelo": "outro/modelo"}});
        assert_eq!(
            Sentido::da_configuracao(&escolhida, 8),
            Sentido {
                modelo: "outro/modelo".into(),
                threads: 2
            }
        );
        assert_eq!(
            Sentido::da_configuracao(&json!({"sentido": {"threads": 0}}), 8).threads,
            4
        );
    }

    /// C5: o token tem 32 bytes aleatórios e não muda depois de criado.
    #[test]
    fn c5_token_de_32_bytes_criado_uma_vez() {
        let raiz = std::env::temp_dir().join(format!("memoria-token-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let d = Diretorio::new(raiz.clone());
        d.preparar().unwrap();
        let token = d.token_ou_criar().unwrap();
        assert_eq!(token.len(), 2 * BYTES_DO_TOKEN);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(d.token_ou_criar().unwrap(), token);
        let outro = Diretorio::new(raiz.join("outro"));
        outro.preparar().unwrap();
        assert_ne!(outro.token_ou_criar().unwrap(), token);
        let _ = fs::remove_dir_all(&raiz);
    }
}
