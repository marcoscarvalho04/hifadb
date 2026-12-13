//! O cliente: acha o servidor do diretório ou sobe um em segundo plano, e faz pedidos à porta com o token.

use std::fs;
use std::io;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use porta::http;
use serde_json::Value;

use crate::diretorio::Diretorio;
use crate::servidor::Anuncio;

/// O mais que um cliente espera o servidor que ele subiu começar a responder.
const ESPERA_PELA_SUBIDA: Duration = Duration::from_millis(4_500);
const TEMPO_DE_PEDIDO: Duration = Duration::from_secs(10);
/// Uma conferência de que o servidor anunciado responde: curta, porque o anúncio pode ser de um processo morto.
const TEMPO_DE_CONFERENCIA: Duration = Duration::from_millis(500);

pub struct Cliente {
    pub anuncio: Anuncio,
    token: String,
    http: http::Cliente,
}

impl Cliente {
    /// O servidor no ar, ou um que este cliente sobe e espera responder.
    pub fn conectar(diretorio: &Diretorio) -> io::Result<Cliente> {
        Cliente::conectar_ate(diretorio, Instant::now() + ESPERA_PELA_SUBIDA)
    }

    /// Como `conectar`, mas sem esperar além de `prazo`: o servidor subido continua subindo depois dele.
    pub fn conectar_ate(diretorio: &Diretorio, prazo: Instant) -> io::Result<Cliente> {
        if let Some(cliente) = Cliente::no_ar(diretorio, prazo) {
            return Ok(cliente);
        }
        subir_em_segundo_plano(diretorio)?;
        // Outro cliente pode ter subido o servidor ao mesmo tempo: o que vale é haver um que responda.
        while Instant::now() < prazo {
            if let Some(cliente) = Cliente::no_ar(diretorio, prazo) {
                return Ok(cliente);
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "o servidor não respondeu a tempo; veja {}",
                diretorio.log().display()
            ),
        ))
    }

    /// Um cliente do servidor que o próprio processo serve, antes de ele se anunciar.
    pub fn de_anuncio(anuncio: Anuncio, token: String) -> Cliente {
        Cliente {
            anuncio,
            token,
            http: http::Cliente::novo(),
        }
    }

    /// O servidor anunciado, se ele responde com o token deste diretório. Um anúncio deixado por processo morto não
    /// responde e conta como nenhum.
    fn no_ar(diretorio: &Diretorio, prazo: Instant) -> Option<Cliente> {
        let anuncio: Anuncio =
            serde_json::from_slice(&fs::read(diretorio.servidor()).ok()?).ok()?;
        let token = diretorio.ler_token().ok()?;
        let cliente = Cliente::de_anuncio(anuncio, token);
        let prazo = prazo.min(Instant::now() + TEMPO_DE_CONFERENCIA);
        match cliente.pedir_ate("GET", "/saude", None, prazo) {
            Ok((200, _)) => Some(cliente),
            _ => None,
        }
    }

    pub fn pedir(
        &self,
        metodo: &str,
        alvo: &str,
        corpo: Option<&Value>,
    ) -> io::Result<(u16, Value)> {
        self.pedir_com_prazo(metodo, alvo, corpo, TEMPO_DE_PEDIDO)
    }

    /// Um pedido que desiste em `prazo`.
    pub fn pedir_ate(
        &self,
        metodo: &str,
        alvo: &str,
        corpo: Option<&Value>,
        prazo: Instant,
    ) -> io::Result<(u16, Value)> {
        let restante = prazo.saturating_duration_since(Instant::now());
        if restante.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "o prazo acabou"));
        }
        self.pedir_com_prazo(metodo, alvo, corpo, restante)
    }

    fn pedir_com_prazo(
        &self,
        metodo: &str,
        alvo: &str,
        corpo: Option<&Value>,
        tempo: Duration,
    ) -> io::Result<(u16, Value)> {
        let corpo = corpo.map(serde_json::to_vec).transpose()?;
        self.http.chamar(
            &self.anuncio.endereco,
            metodo,
            alvo,
            &self.token,
            corpo.as_deref(),
            tempo,
        )
    }
}

/// `memoria servir` desligado do terminal: sem stdin, stdout nem stderr, num grupo de processos próprio. O que ele
/// tiver a dizer vai ao `servidor.log`.
fn subir_em_segundo_plano(diretorio: &Diretorio) -> io::Result<()> {
    let mut comando = Command::new(std::env::current_exe()?);
    comando
        .arg("servir")
        .env("MEMORIA_DIR", &diretorio.raiz)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    desligar_do_terminal(&mut comando);
    // O filho não é esperado: ele vive além deste processo.
    comando.spawn().map(drop)
}

#[cfg(unix)]
fn desligar_do_terminal(comando: &mut Command) {
    use std::os::unix::process::CommandExt;
    comando.process_group(0);
}

#[cfg(windows)]
fn desligar_do_terminal(comando: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    comando.creation_flags(DETACHED_PROCESS);
}
