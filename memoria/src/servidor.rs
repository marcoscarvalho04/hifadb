//! `memoria servir`: um servidor só por diretório. Quem decide que já há servidor é a trava do arquivo, que o sistema
//! solta quando o processo morre; o `servidor.json` só diz onde ele escuta.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use porta::Porta;
use serde::{Deserialize, Serialize};

use crate::briefing;
use crate::cliente::Cliente;
use crate::diretorio::{Diretorio, gravar_privado};
use crate::hook::{self, Drenagem};
use crate::varredura::{self, Agenda};

pub const VERSAO: &str = env!("CARGO_PKG_VERSION");

/// De quanto em quanto tempo o servidor confere a ociosidade e o pedido de encerrar.
const VOLTA: Duration = Duration::from_millis(100);

/// O que `<dir>/servidor.json` guarda.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Anuncio {
    pub endereco: String,
    pub pid: u32,
    pub versao: String,
}

/// Por que `servir` não subiu.
#[derive(Debug)]
pub enum Falha {
    JaHaServidor,
    Io(io::Error),
}

impl From<io::Error> for Falha {
    fn from(e: io::Error) -> Falha {
        Falha::Io(e)
    }
}

/// Escreve no `servidor.log` e no stderr; desligado do terminal, o stderr é nulo e fica só o log.
pub fn registrar(diretorio: &Diretorio, mensagem: &str) {
    eprintln!("{mensagem}");
    let instante = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    if let Ok(mut log) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(diretorio.log())
    {
        let _ = writeln!(log, "{instante} [{}] {mensagem}", std::process::id());
    }
}

/// Sobe a porta, anuncia o endereço e encerra por ociosidade ou por SIGTERM. Antes da trava, nada do registro é aberto.
pub fn servir(diretorio: &Diretorio) -> Result<(), Falha> {
    diretorio.preparar()?;
    let trava = travar(diretorio)?;
    let token = diretorio.token_ou_criar()?;
    let (configuracao, ocioso_minutos) = diretorio.gerar_configuracao(&token)?;
    let ociosidade = Duration::from_secs_f64(ocioso_minutos * 60.0);
    sinal::instalar();
    let porta = Porta::iniciar_embutida(
        configuracao,
        briefing::rotas(diretorio.briefing_caracteres()),
        vetorizador(diretorio),
    )?;
    let anuncio = Anuncio {
        endereco: porta.endereco().to_string(),
        pid: std::process::id(),
        versao: VERSAO.into(),
    };
    // A fila drena antes do anúncio: nenhum hook acha o servidor antes de os eventos que esperavam entrarem, e a
    // ordem entre os da fila e os novos fica a de captura.
    drenar_a_fila(diretorio, &anuncio, &token);
    gravar_privado(
        &diretorio.servidor(),
        &serde_json::to_vec(&anuncio).map_err(io::Error::other)?,
    )?;
    let anunciado = Instant::now();
    let cliente = Cliente::de_anuncio(anuncio.clone(), token.clone());
    let limites = diretorio.limites_da_varredura();
    let mut agenda = Agenda::nova(anunciado, varredura::INTERVALO);
    registrar(
        diretorio,
        &format!(
            "memoria {VERSAO} escutando em {} sobre {}",
            anuncio.endereco,
            diretorio.raiz.display()
        ),
    );
    let motivo = loop {
        if sinal::recebido() {
            break "pedido de encerrar";
        }
        if agenda.vencida(Instant::now()) {
            varrer(diretorio, &cliente, &limites);
        }
        // A ociosidade conta do anúncio em diante: antes dele ninguém podia achar o servidor, e uma partida lenta
        // (drenar a fila, o `sync` do anúncio) não pode fazê-lo encerrar logo depois de anunciar.
        if porta.ociosa_ha().min(anunciado.elapsed()) >= ociosidade {
            break "ociosidade";
        }
        thread::sleep(VOLTA);
    };
    // A porta fecha o registro antes de o anúncio sumir: quem lê `servidor.json` nunca acha um servidor que já fechou
    // o registro e ainda parece no ar por muito tempo.
    porta.parar();
    let _ = fs::remove_file(diretorio.servidor());
    registrar(diretorio, &format!("memoria encerrada por {motivo}"));
    drop(trava);
    Ok(())
}

/// O modelo de embeddings, se o binário tem a feature `sentido` e a pasta tem os arquivos. Sem ele, a porta sobe sem
/// vetores e a busca é só por palavra.
#[cfg(feature = "sentido")]
fn vetorizador(diretorio: &Diretorio) -> Option<porta::VetorizadorEmbutido> {
    use std::sync::Arc;

    use crate::sentido::{self, Sentido};

    /// As relações que ganham vetor: o título e o corpo das páginas. As observações nunca, nem os metadados que elas
    /// têm em claro (evento, ferramenta, origem).
    const RELACOES_COM_SENTIDO: [&str; 2] = ["titulo", "corpo"];

    let escolhido = diretorio.sentido();
    // SAFETY: `servir` chama antes de subir a porta, com o processo ainda numa thread só.
    unsafe { sentido::limitar_threads_do_processo(escolhido.threads) };
    let pasta = diretorio.modelo();
    let modelo = match crate::modelo::conferir(&pasta, &escolhido.modelo) {
        Ok(modelo) => modelo,
        Err(motivo) => {
            registrar(diretorio, &format!("busca só por palavra: {motivo}"));
            return None;
        }
    };
    let carregado = Arc::new(Sentido::novo(&pasta, modelo, escolhido.threads));
    if let Err(e) = Sentido::aquecer(&carregado) {
        registrar(
            diretorio,
            &format!("o modelo carrega na primeira busca: {e}"),
        );
    }
    Some(porta::VetorizadorEmbutido {
        vetorizador: carregado,
        relacoes: Some(RELACOES_COM_SENTIDO.iter().map(|r| r.to_string()).collect()),
    })
}

#[cfg(not(feature = "sentido"))]
fn vetorizador(_: &Diretorio) -> Option<porta::VetorizadorEmbutido> {
    None
}

fn varrer(diretorio: &Diretorio, cliente: &Cliente, limites: &varredura::Limites) {
    let agora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    match varredura::varrer(cliente, agora, limites) {
        Ok(arquivadas) if arquivadas.is_empty() => {}
        Ok(arquivadas) => registrar(
            diretorio,
            &format!(
                "varredura: {} páginas arquivadas por desuso",
                arquivadas.len()
            ),
        ),
        Err(e) => registrar(diretorio, &format!("a varredura não terminou: {e}")),
    }
}

fn drenar_a_fila(diretorio: &Diretorio, anuncio: &Anuncio, token: &str) {
    let cliente = Cliente::de_anuncio(anuncio.clone(), token.to_string());
    match hook::drenar(diretorio, &cliente) {
        Ok(Drenagem {
            aplicados: 0,
            recusados: 0,
        }) => {}
        Ok(drenagem) => registrar(
            diretorio,
            &format!(
                "fila drenada: {} eventos aplicados, {} postos em fila/recusados",
                drenagem.aplicados, drenagem.recusados
            ),
        ),
        Err(e) => registrar(diretorio, &format!("a fila não drenou até o fim: {e}")),
    }
}

/// A trava vale enquanto o arquivo fica aberto, e o sistema a solta quando o processo morre de qualquer jeito.
fn travar(diretorio: &Diretorio) -> Result<File, Falha> {
    let arquivo = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(diretorio.trava())?;
    match arquivo.try_lock() {
        Ok(()) => Ok(arquivo),
        Err(TryLockError::WouldBlock) => Err(Falha::JaHaServidor),
        Err(TryLockError::Error(e)) => Err(Falha::Io(e)),
    }
}

/// SIGTERM e SIGINT viram um pedido de encerrar que o laço do servidor atende, para a porta fechar o registro e o
/// anúncio sumir. A declaração vem da libc, que todo binário unix já liga: não há dependência nova.
#[cfg(unix)]
mod sinal {
    use std::sync::atomic::{AtomicBool, Ordering};

    static RECEBIDO: AtomicBool = AtomicBool::new(false);
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;

    unsafe extern "C" {
        fn signal(sinal: i32, tratador: extern "C" fn(i32)) -> usize;
    }

    extern "C" fn tratar(_: i32) {
        RECEBIDO.store(true, Ordering::SeqCst);
    }

    pub fn instalar() {
        // SAFETY: o tratador só grava um atômico, o que é seguro dentro de um sinal.
        unsafe {
            signal(SIGTERM, tratar);
            signal(SIGINT, tratar);
        }
    }

    pub fn recebido() -> bool {
        RECEBIDO.load(Ordering::SeqCst)
    }
}

/// No Windows, usado só para desenvolver, o servidor encerra por ociosidade.
#[cfg(not(unix))]
mod sinal {
    pub fn instalar() {}

    pub fn recebido() -> bool {
        false
    }
}
