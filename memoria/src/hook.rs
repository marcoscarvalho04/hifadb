//! `memoria hook [--agente claude-code | codex]`: lê do stdin a entrada de um hook do Claude Code ou do Codex e a
//! entrega à memória. Sem `--agente`, a entrada é do Claude Code. Nunca atrapalha a sessão:
//! sai sempre com código 0, em menos de 2 s, aconteça o que acontecer. Se o servidor não responde em 1 s, o evento
//! vai para `<dir>/fila/`, que o servidor drena ao subir.
//!
//! No `SessionEnd`, com `consolidar.automatico`, o hook dispara `memoria consolidar` desligado dele (spec 66).
//!
//! No `SessionStart`, com o servidor no ar, o hook também fecha como interrompidas as sessões do projeto que ficaram
//! abertas e escreve no stdout o briefing, que o agente põe no contexto da sessão. O stdout só recebe isso.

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

use serde_json::{Value, json};

use crate::briefing;
use crate::captura::{self, Agente, Conteudo, Evento, Falha, SESSAO_ABERTA};
use crate::cliente::{Cliente, ComPrazo, Pedidos, esperar_a_vizinhanca};
use crate::consolidar;
use crate::diretorio::{self, Diretorio, gravar_privado};
use crate::ignorar::Ignorar;
use crate::progresso::Progresso;
use crate::projeto;
use crate::resumo::Anotacoes;
use porta::http::codificar;

/// O mais que o hook espera o servidor, contando a subida dele. Fica abaixo de 1,5 s para sobrar tempo de enfileirar
/// antes de `PRAZO_DO_PROCESSO`: com a máquina carregada, gravar na fila leva centenas de milissegundos, e o evento
/// que não chega à fila antes do prazo do processo se perde.
const PRAZO_DO_SERVIDOR: Duration = Duration::from_millis(1_000);
/// O mais que o processo vive. Os 2 s prometidos são de relógio e contam a criação e o encerramento do processo, que
/// com a máquina carregada passam de 300 ms: a folga fica em meio segundo.
const PRAZO_DO_PROCESSO: Duration = Duration::from_millis(1_500);
/// O prazo de cada evento quando o servidor drena a fila: ali ninguém espera, e o servidor é do próprio processo.
const PRAZO_DA_DRENAGEM: Duration = Duration::from_secs(10);
const EXTENSAO_NA_FILA: &str = "json";

pub fn executar(argumentos: &[String]) -> ExitCode {
    if desligada(std::env::var_os("MEMORIA_DESLIGADA").as_deref()) {
        return ExitCode::SUCCESS;
    }
    let agente = match agente_dos_argumentos(argumentos) {
        Ok(agente) => agente,
        Err(e) => {
            eprintln!("memoria hook: {e}");
            return ExitCode::SUCCESS;
        }
    };
    let inicio = Instant::now();
    let (enviar, receber) = mpsc::channel();
    // O trabalho roda numa thread para o processo poder sair no prazo mesmo com o stdin aberto, o git lento ou o disco
    // preso: ao `main` retornar, a thread morre com ele.
    thread::spawn(move || {
        let resultado = panic::catch_unwind(|| capturar_e_entregar(agente, inicio))
            .unwrap_or_else(|_| Err("a captura entrou em pânico".into()));
        let _ = enviar.send(resultado);
    });
    match receber.recv_timeout(PRAZO_DO_PROCESSO.saturating_sub(inicio.elapsed())) {
        Ok(Ok(None)) => {}
        Ok(Ok(Some(saida))) => println!("{saida}"),
        Ok(Err(e)) => eprintln!("memoria hook: {e}"),
        Err(_) => eprintln!("memoria hook: o prazo acabou e o evento ficou de fora"),
    }
    ExitCode::SUCCESS
}

fn agente_dos_argumentos(argumentos: &[String]) -> Result<Agente, String> {
    match argumentos {
        [] => Ok(Agente::default()),
        [opcao, nome] if opcao == "--agente" => {
            Agente::do_nome(nome).ok_or_else(|| format!("agente desconhecido: {nome}"))
        }
        _ => Err(format!("argumentos inválidos: {argumentos:?}")),
    }
}

fn desligada(valor: Option<&OsStr>) -> bool {
    valor.is_some_and(|v| !v.is_empty() && v != "0")
}

/// O que o hook escreve no stdout, se escreve.
fn capturar_e_entregar(agente: Agente, inicio: Instant) -> Result<Option<String>, String> {
    let diretorio = Diretorio::new(diretorio::do_ambiente().map_err(|e| e.to_string())?);
    let mut texto = String::new();
    io::stdin()
        .read_to_string(&mut texto)
        .map_err(|e| format!("não li o stdin: {e}"))?;
    let entrada = serde_json::from_str(&texto).map_err(|e| format!("a entrada não é JSON: {e}"))?;
    let ignorar = Ignorar::do_arquivo(&diretorio.ignorar());
    let Some(mut evento) =
        captura::capturar(&entrada, agente, &ignorar, agora(), projeto::do_diretorio)?
    else {
        return Ok(None);
    };
    anotar(&diretorio, &mut evento);
    let prazo = inicio + PRAZO_DO_SERVIDOR;
    let cliente = entregar(&diretorio, &evento, prazo)?;
    consolidar_se_for_a_hora(&diretorio, &evento, cliente.is_some());
    match (&evento.conteudo, cliente) {
        (Conteudo::SessionStart, Some(cliente)) => {
            let memoria = ComPrazo {
                cliente: &cliente,
                prazo,
            };
            if let Err(e) = interromper_abertas(&diretorio, &memoria, &evento) {
                eprintln!("memoria hook: não fechei as sessões interrompidas: {e}");
            }
            briefar(&memoria, &evento.projeto).map(Some)
        }
        _ => Ok(None),
    }
}

/// A saída do `SessionStart` que o Claude Code e o Codex leem, no mesmo formato: o briefing vai para o contexto da sessão.
fn briefar(memoria: &impl Pedidos, projeto: &str) -> Result<String, String> {
    let resposta = memoria.pedir_json(
        "GET",
        &format!("{}?projeto={}", briefing::ROTA, codificar(projeto, false)),
        None,
    )?;
    let briefing = resposta["briefing"]
        .as_str()
        .ok_or_else(|| format!("a memória não devolveu o briefing: {resposta}"))?;
    Ok(json!({
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": briefing,
        }
    })
    .to_string())
}

/// Fecha como interrompidas as sessões do projeto que ficaram abertas, com o resumo do que anotaram.
fn interromper_abertas(
    diretorio: &Diretorio,
    memoria: &ComPrazo,
    evento: &Evento,
) -> Result<(), String> {
    // A travessia só vê o `SessionStart` de outra sessão depois que a vizinhança o alcança. A espera fica na metade do
    // que sobra do prazo do hook, para o briefing ainda caber nele.
    let sobra = memoria.prazo.saturating_duration_since(Instant::now());
    esperar_a_vizinhanca(memoria, sobra / 2);
    let entradas = memoria.atravessar(
        &[projeto::entidade(&evento.projeto)],
        &["sessao_iniciada", "sessao_encerrada"],
        2,
    )?;
    for sessao in sessoes_sem_fim(&entradas, &evento.projeto, &evento.sessao) {
        // O índice da travessia pode não ter chegado a um `SessionEnd` recém-gravado: o decisor confirma.
        let estado = memoria.ler(&format!("sessao:{sessao}"), "estado_da_sessao")?;
        if estado["v"] != SESSAO_ABERTA {
            continue;
        }
        let anotacoes = Anotacoes::da_sessao(diretorio, &sessao);
        let interrompida = Evento {
            projeto: evento.projeto.clone(),
            instante: agora(),
            agente: anotacoes.agente_da_sessao(),
            conteudo: Conteudo::SessaoInterrompida {
                resumo: anotacoes.resumo(),
            },
            sessao,
        };
        match captura::aplicar(&interrompida, memoria.cliente, memoria.prazo) {
            Ok(()) => {}
            Err(Falha::Recusada(motivo)) => return Err(motivo),
            Err(Falha::Indisponivel(_)) => {
                enfileirar(diretorio, &interrompida).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// As sessões do projeto, fora a atual, que começaram e não têm fim na travessia.
fn sessoes_sem_fim(entradas: &[Value], projeto: &str, atual: &str) -> Vec<String> {
    let do_projeto = projeto::entidade(projeto);
    let mut iniciadas = Vec::new();
    let mut encerradas = Vec::new();
    for entrada in entradas {
        let Some(sessao) = entrada["papeis"]["sessao"]
            .as_str()
            .and_then(|s| s.strip_prefix("sessao:"))
        else {
            continue;
        };
        match entrada["tipo"].as_str() {
            Some("sessao_iniciada") if entrada["papeis"]["projeto"] == do_projeto.as_str() => {
                iniciadas.push(sessao.to_string());
            }
            Some("sessao_encerrada") => encerradas.push(sessao.to_string()),
            _ => {}
        }
    }
    iniciadas.sort();
    iniciadas.dedup();
    iniciadas.retain(|s| s != atual && !encerradas.contains(s));
    iniciadas
}

fn agora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Os eventos que viram `observacao_registrada` no servidor, os que a contagem da spec 70 conta.
fn e_observacao(evento: &Evento) -> bool {
    matches!(
        evento.conteudo,
        Conteudo::UserPromptSubmit { .. }
            | Conteudo::PostToolUse { .. }
            | Conteudo::PreCompact { .. }
    )
}

/// Conta a observação e dispara a consolidação em segundo plano quando chega a hora (spec 70). Nada aqui espera o
/// servidor: a contagem é o tamanho de um arquivo, e uma falha não impede o hook de sair no prazo.
///
/// - A cada `a_cada_observacoes` observações novas, se o evento chegou ao servidor (C4, C5, C15) e não há consolidação
///   da sessão rodando (C6). O disparo marca a contagem, e uma falha só se repete com mais N observações (C7).
/// - No `SessionEnd`, com `consolidar.automatico`, a rodada final só sai se há observações que a última consolidação
///   não leu; uma sessão nunca consolidada sai como sempre saiu (C11).
fn consolidar_se_for_a_hora(diretorio: &Diretorio, evento: &Evento, entregue: bool) {
    let progresso = Progresso::da_sessao(diretorio, &evento.sessao);
    let configuracao = diretorio.consolidacao();
    let observacao = e_observacao(evento);
    // Só conta o que o servidor aceitou: o evento que foi para a fila conta quando a fila drena (`drenar`), e a
    // consolidação nunca espera por uma observação que o servidor ainda não tem.
    if observacao
        && entregue
        && let Err(e) = progresso.contar_observacao()
    {
        eprintln!("memoria hook: a contagem de observações falhou: {e}");
        return;
    }
    let final_da_sessao = matches!(evento.conteudo, Conteudo::SessionEnd { .. });
    let hora = if final_da_sessao {
        configuracao.automatico && progresso.tem_observacoes_novas() != Some(false)
    } else {
        observacao
            && entregue
            && progresso.devida(configuracao.a_cada_observacoes)
            && !progresso.em_andamento()
    };
    if !hora {
        return;
    }
    if let Err(e) = progresso.marcar_tentativa(progresso.contagem()) {
        eprintln!("memoria hook: a tentativa não ficou marcada: {e}");
    }
    if let Err(e) =
        consolidar::disparar_em_segundo_plano(diretorio, &evento.sessao, final_da_sessao)
    {
        eprintln!("memoria hook: a consolidação automática não foi disparada: {e}");
    }
}

/// Anota o que o resumo da sessão pede, e põe no `SessionEnd` o resumo montado. Uma anotação que falha não impede a
/// observação: o resumo sai mais pobre, e a sessão não percebe.
fn anotar(diretorio: &Diretorio, evento: &mut Evento) {
    let anotacoes = Anotacoes::da_sessao(diretorio, &evento.sessao);
    let anotado = match &mut evento.conteudo {
        Conteudo::UserPromptSubmit { prompt } => anotacoes.prompt(prompt),
        Conteudo::PostToolUse {
            arquivo_editado,
            arquivos_do_patch,
            comando,
            ..
        } => {
            let arquivos = arquivo_editado
                .iter()
                .chain(arquivos_do_patch.iter())
                .try_for_each(|a| anotacoes.arquivo(a));
            arquivos.and_then(|()| {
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
        Conteudo::SessionStart => anotacoes.agente(evento.agente),
        Conteudo::PreCompact { .. } | Conteudo::SessaoInterrompida { .. } => Ok(()),
    };
    if let Err(e) = anotado {
        eprintln!("memoria hook: não anotei o resumo da sessão: {e}");
    }
}

/// Grava o evento e devolve o cliente do servidor que o aceitou; sem servidor, o evento vai para a fila.
fn entregar(
    diretorio: &Diretorio,
    evento: &Evento,
    prazo: Instant,
) -> Result<Option<Cliente>, String> {
    let falha = match Cliente::conectar_ate(diretorio, prazo) {
        Ok(cliente) => match captura::aplicar(evento, &cliente, prazo) {
            Ok(()) => return Ok(Some(cliente)),
            Err(falha) => falha,
        },
        Err(e) => Falha::Indisponivel(e),
    };
    match falha {
        Falha::Recusada(motivo) => Err(format!("a memória recusou o evento: {motivo}")),
        Falha::Indisponivel(_) => enfileirar(diretorio, evento)
            .map(|_| None)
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
                    if e_observacao(&evento)
                        && let Err(e) =
                            Progresso::da_sessao(diretorio, &evento.sessao).contar_observacao()
                    {
                        eprintln!("memoria hook: a contagem de observações falhou: {e}");
                    }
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

    /// Spec 68, C15: sem `--agente`, o evento é do Claude Code; com ele, do agente nomeado.
    #[test]
    fn spec68_c15_agente_dos_argumentos() {
        let argumentos = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(agente_dos_argumentos(&[]), Ok(Agente::ClaudeCode));
        assert_eq!(
            agente_dos_argumentos(&argumentos(&["--agente", "codex"])),
            Ok(Agente::Codex)
        );
        assert_eq!(
            agente_dos_argumentos(&argumentos(&["--agente", "claude-code"])),
            Ok(Agente::ClaudeCode)
        );
        assert!(agente_dos_argumentos(&argumentos(&["--agente", "outro"])).is_err());
        assert!(agente_dos_argumentos(&argumentos(&["--agente"])).is_err());
    }

    /// Spec 63, C14: as sessões do projeto sem fim, fora a atual e as de outro projeto.
    #[test]
    fn spec63_c14_sessoes_sem_fim() {
        let iniciada = |sessao: &str, projeto: &str| {
            json!({"tipo": "sessao_iniciada",
                   "papeis": {"sessao": format!("sessao:{sessao}"), "projeto": format!("projeto:{projeto}")}})
        };
        let encerrada = |sessao: &str| json!({"tipo": "sessao_encerrada", "papeis": {"sessao": format!("sessao:{sessao}")}});
        let entradas = [
            iniciada("velha", "p"),
            iniciada("fechada", "p"),
            encerrada("fechada"),
            iniciada("atual", "p"),
            iniciada("alheia", "q"),
            iniciada("outra", "p"),
        ];
        assert_eq!(sessoes_sem_fim(&entradas, "p", "atual"), ["outra", "velha"]);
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
            agente: Agente::ClaudeCode,
            conteudo: Conteudo::SessionStart,
        };
        let primeiro = enfileirar(&diretorio, &evento(1)).unwrap();
        let segundo = enfileirar(&diretorio, &evento(2)).unwrap();
        fs::write(diretorio.fila().join("meio.tmp"), b"{").unwrap();
        assert_eq!(pendentes(&diretorio.fila()).unwrap(), [primeiro, segundo]);
        let _ = fs::remove_dir_all(&raiz);
    }
}
