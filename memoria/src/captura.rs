//! O que um hook do Claude Code vira na memória. `capturar` reduz a entrada do hook a um `Evento` já saneado e
//! cortado, que pode esperar na fila sem nenhum segredo em claro. `aplicar` grava o evento pela porta: o mesmo código
//! serve ao hook, com o servidor no ar, e ao servidor, quando ele drena a fila ao subir.

use std::io;
use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cliente::Cliente;
use crate::diretorio::{NOME_DO_PARTICIPANTE, PROPOSITO};
use crate::ferramentas::{EscritaDePagina, escrita_de_pagina};
use crate::ignorar::Ignorar;
use crate::projeto;
use crate::resumo::{self, ResumoDaSessao};
use crate::saneador::sanear;

/// O mais de um prompt que entra numa observação.
pub const LIMITE_DO_PROMPT: usize = 16 * 1024;
/// O mais do resumo de um uso de ferramenta, ou de uma compactação.
pub const LIMITE_DO_RESUMO: usize = 2 * 1024;

/// As ferramentas cujo `file_path` conta como arquivo editado.
const FERRAMENTAS_DE_EDICAO: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
/// Os campos da entrada de uma ferramenta que vão ao resumo. A saída da ferramenta nunca entra.
const CAMPOS_DO_RESUMO: [&str; 4] = ["file_path", "notebook_path", "command", "pattern"];
/// Os campos que nomeiam um caminho, conferidos contra `ignorar`.
const CAMPOS_DE_CAMINHO: [&str; 3] = ["file_path", "notebook_path", "path"];

/// Quem escreve a página de resumo: o hook roda dentro de uma sessão do Claude Code.
const AGENTE_DO_HOOK: &str = "claude-code";
pub const SESSAO_ABERTA: &str = "aberta";
pub const SESSAO_ENCERRADA: &str = "encerrada";
pub const SESSAO_INTERROMPIDA: &str = "interrompida";

/// Um evento de hook pronto para gravar. É também o que vai para a fila e o que a chave de idempotência resume.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evento {
    pub sessao: String,
    pub projeto: String,
    /// Milissegundos desde 1970, quando o hook rodou. Dois prompts iguais na mesma sessão são eventos diferentes.
    pub instante: i64,
    pub conteudo: Conteudo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "evento")]
pub enum Conteudo {
    SessionStart,
    UserPromptSubmit {
        prompt: String,
    },
    PostToolUse {
        ferramenta: String,
        resumo: String,
        arquivo_editado: Option<String>,
        comando: bool,
    },
    PreCompact {
        resumo: String,
    },
    SessionEnd {
        resumo: ResumoDaSessao,
    },
    /// Uma sessão que ficou aberta sem `SessionEnd`, fechada pelo `SessionStart` seguinte do mesmo projeto.
    SessaoInterrompida {
        resumo: ResumoDaSessao,
    },
}

/// O evento de uma entrada de hook, ou nada quando não há o que gravar: o `Stop` (a resposta do assistente fica de
/// fora), um evento desconhecido ou um uso de ferramenta sobre um caminho ignorado.
pub fn capturar(
    entrada: &Value,
    ignorar: &Ignorar,
    instante: i64,
    projeto_de: impl Fn(&Path) -> String,
) -> Result<Option<Evento>, String> {
    let texto = |campo: &str| entrada[campo].as_str().unwrap_or_default();
    let nome = entrada["hook_event_name"]
        .as_str()
        .ok_or("a entrada não tem hook_event_name")?;
    let sessao = sessao_valida(texto("session_id")).ok_or("a entrada não tem session_id")?;
    let conteudo = match nome {
        "SessionStart" => Conteudo::SessionStart,
        "UserPromptSubmit" => Conteudo::UserPromptSubmit {
            prompt: cortar(&sanear(texto("prompt")), LIMITE_DO_PROMPT),
        },
        "PostToolUse" => {
            let Some(conteudo) =
                uso_de_ferramenta(texto("tool_name"), &entrada["tool_input"], ignorar)
            else {
                return Ok(None);
            };
            conteudo
        }
        "PreCompact" => Conteudo::PreCompact {
            resumo: cortar(&sanear(&compactacao(entrada)), LIMITE_DO_RESUMO),
        },
        "SessionEnd" => Conteudo::SessionEnd {
            resumo: ResumoDaSessao::default(),
        },
        _ => return Ok(None),
    };
    Ok(Some(Evento {
        sessao,
        projeto: projeto_de(Path::new(texto("cwd"))),
        instante,
        conteudo,
    }))
}

/// O id da sessão vira parte de entidades e o titular do cofre, que só aceita minúsculas, dígitos, `_` e `-`.
pub(crate) fn sessao_valida(id: &str) -> Option<String> {
    let id: String = id
        .trim()
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9' | '_' | '-') => c,
            _ => '-',
        })
        .collect();
    (!id.is_empty()).then_some(id)
}

fn uso_de_ferramenta(ferramenta: &str, entrada: &Value, ignorar: &Ignorar) -> Option<Conteudo> {
    let campo = |nome: &str| entrada[nome].as_str().filter(|v| !v.is_empty());
    if CAMPOS_DE_CAMINHO
        .iter()
        .filter_map(|c| campo(c))
        .any(|caminho| ignorar.casa(caminho))
    {
        return None;
    }
    let resumo = CAMPOS_DO_RESUMO
        .iter()
        .filter_map(|c| campo(c).map(|v| format!("{c}: {v}")))
        .collect::<Vec<_>>()
        .join("\n");
    let arquivo_editado = FERRAMENTAS_DE_EDICAO
        .contains(&ferramenta)
        .then(|| campo("file_path").or(campo("notebook_path")))
        .flatten()
        .map(sanear);
    Some(Conteudo::PostToolUse {
        ferramenta: ferramenta.to_string(),
        resumo: cortar(&sanear(&resumo), LIMITE_DO_RESUMO),
        arquivo_editado,
        comando: campo("command").is_some(),
    })
}

fn compactacao(entrada: &Value) -> String {
    let gatilho = entrada["trigger"].as_str().unwrap_or("desconhecido");
    match entrada["custom_instructions"]
        .as_str()
        .filter(|i| !i.trim().is_empty())
    {
        Some(instrucoes) => format!("compactação {gatilho}: {instrucoes}"),
        None => format!("compactação {gatilho}"),
    }
}

/// O texto até `limite` bytes, sem partir um caractere, com uma marca de corte quando passa.
pub fn cortar(texto: &str, limite: usize) -> String {
    if texto.len() <= limite {
        return texto.to_string();
    }
    let mut fim = limite;
    while !texto.is_char_boundary(fim) {
        fim -= 1;
    }
    format!(
        "{}\n[cortado: {fim} de {} bytes]",
        &texto[..fim],
        texto.len()
    )
}

/// Por que um evento não foi gravado.
#[derive(Debug)]
pub enum Falha {
    /// O servidor não respondeu, ou respondeu com erro dele: o evento espera na fila.
    Indisponivel(io::Error),
    /// A memória recusou o evento: reenviar daria a mesma recusa.
    Recusada(String),
}

impl From<io::Error> for Falha {
    fn from(e: io::Error) -> Falha {
        Falha::Indisponivel(e)
    }
}

/// Grava o evento. Cada escrita leva a chave `<sessao>/<impressão do evento>`: reenviar o mesmo evento da fila, mesmo
/// depois de ele ter entrado em parte, não duplica nada.
pub fn aplicar(evento: &Evento, cliente: &Cliente, prazo: Instant) -> Result<(), Falha> {
    let porta = Porta { cliente, prazo };
    let sessao = format!("sessao:{}", evento.sessao);
    let chave = format!("{}/{}", evento.sessao, impressao(evento));
    let observacao = |nome: &str, ferramenta: &str, origem: &str, texto: &str| {
        porta.observar(&Observacao {
            entidade: format!("observacao:{chave}"),
            sessao: &sessao,
            evento: nome,
            ferramenta,
            origem,
            texto,
            chave: &chave,
        })
    };
    match &evento.conteudo {
        // Retomar a sessão dispara outro `SessionStart`: a chave é a da sessão, e não a do evento, para não registrar
        // a mesma sessão duas vezes.
        Conteudo::SessionStart => porta.escrever(json!({
            "tipo": "sessao_iniciada",
            "papeis": {"sessao": sessao, "projeto": projeto::entidade(&evento.projeto)},
            "dados": {
                "projeto": {"t": "referencia", "v": projeto::entidade(&evento.projeto)},
                "inicio": {"t": "instante", "v": evento.instante},
                "estado": {"t": "texto", "v": SESSAO_ABERTA},
            },
            "chave": format!("{}/sessao_iniciada", evento.sessao),
        })),
        Conteudo::UserPromptSubmit { prompt } => {
            observacao("UserPromptSubmit", "", "usuario", prompt)
        }
        Conteudo::PostToolUse {
            ferramenta, resumo, ..
        } => observacao("PostToolUse", ferramenta, "agente", resumo),
        Conteudo::PreCompact { resumo } => observacao("PreCompact", "", "sistema", resumo),
        Conteudo::SessionEnd { resumo } => {
            encerrar(&porta, evento, &chave, resumo, SESSAO_ENCERRADA)
        }
        Conteudo::SessaoInterrompida { resumo } => {
            encerrar(&porta, evento, &chave, resumo, SESSAO_INTERROMPIDA)
        }
    }
}

/// Fecha a sessão com o estado dado e grava a página `sessoes/<id>` com o resumo. Os trechos de prompt vão ao cofre,
/// com a sessão como titular, e não ao corpo da página: o registro é imutável, e esquecer a sessão tem de apagá-los.
fn encerrar(
    porta: &Porta,
    evento: &Evento,
    chave: &str,
    resumo: &ResumoDaSessao,
    estado: &str,
) -> Result<(), Falha> {
    let sessao = format!("sessao:{}", evento.sessao);
    let trechos = porta.guardar(&sessao, &sanear(&resumo::trechos_de_prompt(resumo)))?;
    porta.escrever(json!({
        "tipo": "sessao_encerrada",
        "papeis": {"sessao": sessao},
        "dados": {
            "fim": {"t": "instante", "v": evento.instante},
            "estado": {"t": "texto", "v": estado},
            "resumo": {"t": "texto", "v": resumo::linha(resumo)},
            "trechos": {"t": "texto", "v": trechos},
        },
        "chave": format!("{chave}/sessao_encerrada"),
    }))?;
    let mut pagina = escrita_de_pagina(&EscritaDePagina {
        projeto: &evento.projeto,
        caminho: &format!("sessoes/{}", evento.sessao),
        titulo: &resumo::titulo(&evento.sessao),
        corpo: &resumo::corpo(&evento.sessao, resumo),
        tipo: "sessao",
        agente: AGENTE_DO_HOOK,
        sessao: Some(&evento.sessao),
    });
    pagina["chave"] = json!(format!("{chave}/pagina"));
    porta.escrever(pagina)
}

/// FNV-1a de 64 bits do evento serializado. Precisa ser a mesma em qualquer versão do binário, porque a fila pode ser
/// drenada por um binário mais novo do que o que a escreveu; o `DefaultHasher` da biblioteca padrão não promete isso.
fn impressao(evento: &Evento) -> String {
    const BASE: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIMO: u64 = 0x0100_0000_01b3;
    let bytes = serde_json::to_vec(evento).unwrap_or_default();
    let hash = bytes
        .iter()
        .fold(BASE, |h, b| (h ^ u64::from(*b)).wrapping_mul(PRIMO));
    format!("{hash:016x}")
}

struct Observacao<'a> {
    entidade: String,
    sessao: &'a str,
    evento: &'a str,
    ferramenta: &'a str,
    origem: &'a str,
    texto: &'a str,
    chave: &'a str,
}

/// Os pedidos que a captura faz à porta, todos dentro do mesmo prazo.
struct Porta<'a> {
    cliente: &'a Cliente,
    prazo: Instant,
}

impl Porta<'_> {
    fn pedir(&self, alvo: &str, corpo: &Value) -> Result<Value, Falha> {
        let (status, resposta) = self
            .cliente
            .pedir_ate("POST", alvo, Some(corpo), self.prazo)?;
        match status {
            200 => Ok(resposta),
            400..=499 => Err(Falha::Recusada(format!(
                "{alvo} respondeu {status}: {resposta}"
            ))),
            _ => Err(Falha::Indisponivel(io::Error::other(format!(
                "{alvo} respondeu {status}: {resposta}"
            )))),
        }
    }

    fn escrever(&self, mut acontecimento: Value) -> Result<(), Falha> {
        acontecimento["autor"] = json!(NOME_DO_PARTICIPANTE);
        acontecimento["proposito"] = json!(PROPOSITO);
        self.pedir("/escrever", &acontecimento).map(drop)
    }

    /// Guarda o texto no cofre, com a sessão como titular, e devolve a referência.
    fn guardar(&self, sessao: &str, texto: &str) -> Result<String, Falha> {
        let guardado = self.pedir(
            "/cofre",
            &json!({
                "titular": sessao,
                "finalidade": PROPOSITO,
                "texto": texto,
                "proposito": PROPOSITO,
            }),
        )?;
        guardado["referencia"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| {
                Falha::Indisponivel(io::Error::other(format!(
                    "o cofre não devolveu referência: {guardado}"
                )))
            })
    }

    /// O conteúdo vai ao cofre; o registro guarda só a referência.
    fn observar(&self, observacao: &Observacao) -> Result<(), Falha> {
        let referencia = self.guardar(observacao.sessao, observacao.texto)?;
        self.escrever(json!({
            "tipo": "observacao_registrada",
            "papeis": {"observacao": observacao.entidade, "sessao": observacao.sessao},
            "dados": {
                "sessao": {"t": "referencia", "v": observacao.sessao},
                "evento": {"t": "texto", "v": observacao.evento},
                "ferramenta": {"t": "texto", "v": observacao.ferramenta},
                "origem": {"t": "texto", "v": observacao.origem},
                "conteudo": {"t": "texto", "v": referencia},
            },
            "chave": observacao.chave,
        }))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::ignorar::PADRAO;

    fn capturado(entrada: Value) -> Option<Evento> {
        capturar(&entrada, &Ignorar::de(PADRAO), 1, |_| "proj".into()).unwrap()
    }

    fn uso(ferramenta: &str, entrada: Value) -> Option<Evento> {
        capturado(json!({
            "session_id": "abc-123",
            "cwd": "/x",
            "hook_event_name": "PostToolUse",
            "tool_name": ferramenta,
            "tool_input": entrada,
            "tool_response": {"stdout": "SAIDA-DA-FERRAMENTA"},
        }))
    }

    /// C1: os seis eventos são tratados; o `Stop` e um evento desconhecido não geram nada.
    #[test]
    fn c1_eventos_tratados() {
        for nome in [
            "SessionStart",
            "UserPromptSubmit",
            "PreCompact",
            "SessionEnd",
        ] {
            let evento =
                capturado(json!({"session_id": "s", "cwd": "/x", "hook_event_name": nome}));
            assert!(evento.is_some(), "{nome}");
        }
        assert!(uso("Read", json!({"file_path": "/x/a.rs"})).is_some());
        for nome in ["Stop", "Notification"] {
            let evento =
                capturado(json!({"session_id": "s", "cwd": "/x", "hook_event_name": nome}));
            assert!(evento.is_none(), "{nome}");
        }
        let sem_sessao = json!({"cwd": "/x", "hook_event_name": "SessionStart"});
        assert!(capturar(&sem_sessao, &Ignorar::de(PADRAO), 1, |_| "p".into()).is_err());
    }

    /// C3: o prompt entra na observação, saneado.
    #[test]
    fn c3_prompt() {
        let evento = capturado(json!({
            "session_id": "S1", "cwd": "/x", "hook_event_name": "UserPromptSubmit",
            "prompt": "corrija o teste, token=abc",
        }))
        .unwrap();
        assert_eq!(evento.sessao, "s1");
        assert_eq!(evento.projeto, "proj");
        assert_eq!(
            evento.conteudo,
            Conteudo::UserPromptSubmit {
                prompt: "corrija o teste, token=[removido:segredo]".into()
            }
        );
    }

    /// C4: o resumo leva `file_path`, `command` e `pattern`, e nunca a saída da ferramenta.
    #[test]
    fn c4_resumo_da_entrada_sem_a_saida() {
        let evento = uso(
            "Grep",
            json!({"pattern": "fn main", "path": "/x/src", "output_mode": "content"}),
        )
        .unwrap();
        let Conteudo::PostToolUse {
            ferramenta,
            resumo,
            arquivo_editado,
            comando,
        } = evento.conteudo
        else {
            panic!("não é PostToolUse");
        };
        assert_eq!(ferramenta, "Grep");
        assert_eq!(resumo, "pattern: fn main");
        assert_eq!(arquivo_editado, None);
        assert!(!comando);
        let Some(Evento {
            conteudo: Conteudo::PostToolUse {
                resumo, comando, ..
            },
            ..
        }) = uso("Bash", json!({"command": "cargo test", "description": "x"}))
        else {
            panic!("não é PostToolUse");
        };
        assert_eq!(resumo, "command: cargo test");
        assert!(comando);
        let Some(Evento {
            conteudo: Conteudo::PostToolUse {
                arquivo_editado, ..
            },
            ..
        }) = uso(
            "Edit",
            json!({"file_path": "/x/a.rs", "old_string": "a", "new_string": "b"}),
        )
        else {
            panic!("não é PostToolUse");
        };
        assert_eq!(arquivo_editado.as_deref(), Some("/x/a.rs"));
        let serializado = serde_json::to_string(&uso("Bash", json!({"command": "ls"}))).unwrap();
        assert!(!serializado.contains("SAIDA-DA-FERRAMENTA"));
    }

    /// C7: um prompt acima de 16 KiB e um resumo acima de 2 KiB são cortados, com a marca.
    #[test]
    fn c7_corte() {
        let prompt = "á".repeat(10_000);
        let Some(Evento {
            conteudo: Conteudo::UserPromptSubmit { prompt: cortado },
            ..
        }) = capturado(json!({
            "session_id": "s", "cwd": "/x", "hook_event_name": "UserPromptSubmit", "prompt": prompt,
        }))
        else {
            panic!("não é prompt");
        };
        let (texto, marca) = cortado.split_once("\n[cortado: ").unwrap();
        assert!(texto.len() <= LIMITE_DO_PROMPT && texto.len() > LIMITE_DO_PROMPT - 4);
        assert_eq!(marca, format!("{} de 20000 bytes]", texto.len()));
        let Some(Evento {
            conteudo: Conteudo::PostToolUse { resumo, .. },
            ..
        }) = uso("Bash", json!({"command": "x".repeat(3000)}))
        else {
            panic!("não é PostToolUse");
        };
        assert!(
            resumo.ends_with(&format!("[cortado: {LIMITE_DO_RESUMO} de 3009 bytes]")),
            "{resumo}"
        );
        assert_eq!(cortar("curto", LIMITE_DO_RESUMO), "curto");
    }

    /// C8: um uso de ferramenta sobre um caminho ignorado não gera observação.
    #[test]
    fn c8_caminho_ignorado() {
        assert!(uso("Read", json!({"file_path": "/x/.env"})).is_none());
        assert!(uso("Edit", json!({"file_path": "C:\\x\\secrets\\k.json"})).is_none());
        assert!(uso("Grep", json!({"pattern": "x", "path": "/x/secrets/"})).is_none());
        assert!(uso("Read", json!({"file_path": "/x/src/env.rs"})).is_some());
    }

    /// Contrato técnico: a chave de idempotência é a mesma para o mesmo evento e muda com o instante.
    #[test]
    fn impressao_do_evento() {
        let a = capturado(json!({"session_id": "s", "cwd": "/x", "hook_event_name": "UserPromptSubmit", "prompt": "ok"})).unwrap();
        let mut b = a.clone();
        assert_eq!(impressao(&a), impressao(&b));
        b.instante += 1;
        assert_ne!(impressao(&a), impressao(&b));
    }

    #[test]
    fn sessao_vira_titular_valido() {
        assert_eq!(sessao_valida(" AB:c/d ").as_deref(), Some("ab-c-d"));
        assert_eq!(sessao_valida(""), None);
    }
}
