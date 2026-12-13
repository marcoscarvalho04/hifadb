//! `memoria hook`: lê do stdin a entrada de um hook do Claude Code e a entrega à memória. Nunca atrapalha a sessão:
//! sai sempre com código 0, em menos de 2 s, aconteça o que acontecer. Se o servidor não responde em 1,5 s, o evento
//! vai para `<dir>/fila/`, que o servidor drena ao subir.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::panic;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::captura::{self, Conteudo, Evento, Falha};
use crate::cliente::Cliente;
use crate::diretorio::{self, Diretorio, gravar_privado};
use crate::ignorar::Ignorar;
use crate::projeto;
use crate::resumo::Anotacoes;

/// O mais que o hook espera o servidor, contando a subida dele.
const PRAZO_DO_SERVIDOR: Duration = Duration::from_millis(1_500);
/// O mais que o processo vive. Abaixo dos 2 s prometidos, com folga para o sistema criar e encerrar o processo.
const PRAZO_DO_PROCESSO: Duration = Duration::from_millis(1_800);
/// O prazo de cada evento quando o servidor drena a fila: ali ninguém espera, e o servidor é do próprio processo.
const PRAZO_DA_DRENAGEM: Duration = Duration::from_secs(10);
const EXTENSAO_NA_FILA: &str = "json";

pub fn executar() -> ExitCode {
    if desligada(std::env::var_os("MEMORIA_DESLIGADA").as_deref()) {
        return ExitCode::SUCCESS;
    }
    let inicio = Instant::now();
    let (enviar, receber) = mpsc::channel();
    // O trabalho roda numa thread para o processo poder sair no prazo mesmo com o stdin aberto, o git lento ou o disco
    // preso: ao `main` retornar, a thread morre com ele.
    thread::spawn(move || {
        let resultado = panic::catch_unwind(|| capturar_e_entregar(inicio))
            .unwrap_or_else(|_| Err("a captura entrou em pânico".into()));
        let _ = enviar.send(resultado);
    });
    match receber.recv_timeout(PRAZO_DO_PROCESSO.saturating_sub(inicio.elapsed())) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => eprintln!("memoria hook: {e}"),
        Err(_) => eprintln!("memoria hook: o prazo acabou e o evento ficou de fora"),
    }
    ExitCode::SUCCESS
}

fn desligada(valor: Option<&OsStr>) -> bool {
    valor.is_some_and(|v| !v.is_empty() && v != "0")
}

fn capturar_e_entregar(inicio: Instant) -> Result<(), String> {
    let diretorio = Diretorio::new(diretorio::do_ambiente().map_err(|e| e.to_string())?);
    let mut texto = String::new();
    io::stdin()
        .read_to_string(&mut texto)
        .map_err(|e| format!("não li o stdin: {e}"))?;
    let entrada = serde_json::from_str(&texto).map_err(|e| format!("a entrada não é JSON: {e}"))?;
    let ignorar = Ignorar::do_arquivo(&diretorio.ignorar());
    let Some(mut evento) = captura::capturar(&entrada, &ignorar, agora(), projeto::do_diretorio)?
    else {
        return Ok(());
    };
    anotar(&diretorio, &mut evento);
    entregar(&diretorio, &evento, inicio + PRAZO_DO_SERVIDOR)
}

fn agora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Anota o que o resumo da sessão pede, e põe no `SessionEnd` o resumo montado. Uma anotação que falha não impede a
/// observação: o resumo sai mais pobre, e a sessão não percebe.
fn anotar(diretorio: &Diretorio, evento: &mut Evento) {
    let anotacoes = Anotacoes::da_sessao(diretorio, &evento.sessao);
    let anotado = match &mut evento.conteudo {
        Conteudo::UserPromptSubmit { prompt } => anotacoes.prompt(prompt),
        Conteudo::PostToolUse {
            arquivo_editado,
            comando,
            ..
        } => {
            let arquivo = arquivo_editado
                .as_deref()
                .map_or(Ok(()), |a| anotacoes.arquivo(a));
            arquivo.and_then(|()| {
                if *comando {
                    anotacoes.comando()
                } else {
                    Ok(())
                }
            })
        }
        Conteudo::SessionEnd { resumo } => {
            *resumo = anotacoes.resumo();
            Ok(())
        }
        Conteudo::SessionStart | Conteudo::PreCompact { .. } => Ok(()),
    };
    if let Err(e) = anotado {
        eprintln!("memoria hook: não anotei o resumo da sessão: {e}");
    }
}

fn entregar(diretorio: &Diretorio, evento: &Evento, prazo: Instant) -> Result<(), String> {
    let falha = match Cliente::conectar_ate(diretorio, prazo) {
        Ok(cliente) => match captura::aplicar(evento, &cliente, prazo) {
            Ok(()) => return Ok(()),
            Err(falha) => falha,
        },
        Err(e) => Falha::Indisponivel(e),
    };
    match falha {
        Falha::Recusada(motivo) => Err(format!("a memória recusou o evento: {motivo}")),
        Falha::Indisponivel(_) => enfileirar(diretorio, evento)
            .map(drop)
            .map_err(|e| format!("o evento não entrou na fila: {e}")),
    }
}

/// Um arquivo por evento, com nome ordenável pelo instante em nanossegundos, o processo e a sequência dentro dele.
/// Gravado num temporário e renomeado: a drenagem nunca lê um evento pela metade.
pub fn enfileirar(diretorio: &Diretorio, evento: &Evento) -> io::Result<PathBuf> {
    static SEQUENCIA: AtomicU32 = AtomicU32::new(0);
    let fila = diretorio.fila();
    fs::create_dir_all(&fila)?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let arquivo = fila.join(format!(
        "{nanos:020}-{:010}-{:06}.{EXTENSAO_NA_FILA}",
        std::process::id(),
        SEQUENCIA.fetch_add(1, Ordering::SeqCst)
    ));
    gravar_privado(
        &arquivo,
        &serde_json::to_vec(evento).map_err(io::Error::other)?,
    )?;
    Ok(arquivo)
}

/// O que uma drenagem fez.
#[derive(Debug, Default)]
pub struct Drenagem {
    pub aplicados: usize,
    pub recusados: usize,
}

/// Aplica os eventos da fila em ordem, cada um apagado só depois de aceito. Um evento recusado, ou ilegível, vai para
/// `fila/recusados/`, para não travar os que vêm depois. Para no primeiro que não chega à porta, e volta à fila
/// enquanto chegarem eventos novos durante a drenagem.
pub fn drenar(diretorio: &Diretorio, cliente: &Cliente) -> io::Result<Drenagem> {
    let mut drenagem = Drenagem::default();
    loop {
        let pendentes = pendentes(&diretorio.fila())?;
        if pendentes.is_empty() {
            return Ok(drenagem);
        }
        for arquivo in pendentes {
            let evento = fs::read(&arquivo)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Evento>(&bytes).ok());
            let Some(evento) = evento else {
                por_de_lado(&arquivo)?;
                drenagem.recusados += 1;
                continue;
            };
            match captura::aplicar(&evento, cliente, Instant::now() + PRAZO_DA_DRENAGEM) {
                Ok(()) => {
                    fs::remove_file(&arquivo)?;
                    drenagem.aplicados += 1;
                }
                Err(Falha::Recusada(_)) => {
                    por_de_lado(&arquivo)?;
                    drenagem.recusados += 1;
                }
                Err(Falha::Indisponivel(e)) => return Err(e),
            }
        }
    }
}

fn pendentes(fila: &Path) -> io::Result<Vec<PathBuf>> {
    let entradas = match fs::read_dir(fila) {
        Ok(entradas) => entradas,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut arquivos: Vec<PathBuf> = entradas
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == EXTENSAO_NA_FILA))
        .collect();
    arquivos.sort();
    Ok(arquivos)
}

fn por_de_lado(arquivo: &Path) -> io::Result<()> {
    let recusados = arquivo
        .parent()
        .map_or_else(|| PathBuf::from("recusados"), |p| p.join("recusados"));
    fs::create_dir_all(&recusados)?;
    let nome = arquivo.file_name().unwrap_or_default();
    fs::rename(arquivo, recusados.join(nome))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// C12: `MEMORIA_DESLIGADA=1` desliga; ausente, vazia ou `0`, não.
    #[test]
    fn c12_desligada() {
        assert!(desligada(Some(OsStr::new("1"))));
        assert!(!desligada(Some(OsStr::new("0"))));
        assert!(!desligada(Some(OsStr::new(""))));
        assert!(!desligada(None));
    }

    /// C10: a fila lista só os eventos completos, em ordem de nome.
    #[test]
    fn c10_fila_em_ordem() {
        let raiz = std::env::temp_dir().join(format!("memoria-fila-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let diretorio = Diretorio::new(raiz.clone());
        let evento = |instante| Evento {
            sessao: "s".into(),
            projeto: "p".into(),
            instante,
            conteudo: Conteudo::SessionStart,
        };
        let primeiro = enfileirar(&diretorio, &evento(1)).unwrap();
        let segundo = enfileirar(&diretorio, &evento(2)).unwrap();
        fs::write(diretorio.fila().join("meio.tmp"), b"{").unwrap();
        assert_eq!(pendentes(&diretorio.fila()).unwrap(), [primeiro, segundo]);
        let _ = fs::remove_dir_all(&raiz);
    }
}
