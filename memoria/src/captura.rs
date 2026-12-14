//! O que um hook do Claude Code ou do Codex vira na memória. `capturar` reduz a entrada do hook a um `Evento` já
//! saneado e cortado, que pode esperar na fila sem nenhum segredo em claro. `aplicar` grava o evento pela porta: o mesmo código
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
/// A ferramenta de edição do Codex: a entrada dela é o patch inteiro, em `command`, e não um comando de shell.
const FERRAMENTA_DE_PATCH: &str = "apply_patch";
/// Os cabeçalhos do patch do Codex que nomeiam um arquivo editado.
const CABECALHOS_DO_PATCH: [&str; 3] = ["*** Add File:", "*** Update File:", "*** Delete File:"];
pub const SESSAO_ABERTA: &str = "aberta";
pub const SESSAO_ENCERRADA: &str = "encerrada";
pub const SESSAO_INTERROMPIDA: &str = "interrompida";

/// O agente cuja sessão o hook observa. Sem `--agente`, o hook é do Claude Code: as instalações anteriores ao Codex
/// não passam o argumento.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Agente {
    #[default]
    ClaudeCode,
    Codex,
}

impl Agente {
    pub fn nome(self) -> &'static str {
        match self {
            Agente::ClaudeCode => "claude-code",
            Agente::Codex => "codex",
        }
    }

    pub fn do_nome(nome: &str) -> Option<Agente> {
        [Agente::ClaudeCode, Agente::Codex]
            .into_iter()
            .find(|agente| agente.nome() == nome)
    }

    fn e_claude_code(&self) -> bool {
        *self == Agente::ClaudeCode
    }
}

/// Um evento de hook pronto para gravar. É também o que vai para a fila e o que a chave de idempotência resume.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evento {
    pub sessao: String,
    pub projeto: String,
    /// Milissegundos desde 1970, quando o hook rodou. Dois prompts iguais na mesma sessão são eventos diferentes.
    pub instante: i64,
    /// Fora do evento serializado quando é o Claude Code: a impressão dos eventos dele, que vira a chave de
    /// idempotência, continua a mesma de antes do Codex, e a fila escrita por um binário anterior drena igual.
    #[serde(default, skip_serializing_if = "Agente::e_claude_code")]
    pub agente: Agente,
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
        /// Os arquivos de um `apply_patch` do Codex. Fora do evento serializado quando vazio, pelo mesmo motivo do
        /// `agente`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        arquivos_do_patch: Vec<String>,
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
    agente: Agente,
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
        agente,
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
    if ferramenta == FERRAMENTA_DE_PATCH {
        return patch(campo("command").unwrap_or_default(), ignorar);
    }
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
        arquivos_do_patch: Vec::new(),
        comando: campo("command").is_some(),
    })
}

/// Um `apply_patch` do Codex: o resumo leva só os arquivos, como o de um `Edit` do Claude Code, e nunca o conteúdo
/// do patch. Um arquivo ignorado tira o uso inteiro.
fn patch(texto: &str, ignorar: &Ignorar) -> Option<Conteudo> {
    let arquivos = arquivos_do_patch(texto);
    if arquivos.iter().any(|arquivo| ignorar.casa(arquivo)) {
        return None;
    }
    let resumo = arquivos
        .iter()
        .map(|arquivo| format!("file_path: {arquivo}"))
        .collect::<Vec<_>>()
        .join("\n");
    Some(Conteudo::PostToolUse {
        ferramenta: FERRAMENTA_DE_PATCH.to_string(),
        resumo: cortar(&sanear(&resumo), LIMITE_DO_RESUMO),
        arquivo_editado: None,
        arquivos_do_patch: arquivos.iter().map(|arquivo| sanear(arquivo)).collect(),
        comando: false,
    })
}

/// Os arquivos que os cabeçalhos do patch nomeiam, na ordem, sem repetir.
fn arquivos_do_patch(texto: &str) -> Vec<String> {
    let mut arquivos: Vec<String> = Vec::new();
    for linha in texto.lines() {
        let Some(arquivo) = CABECALHOS_DO_PATCH
            .iter()
            .find_map(|cabecalho| linha.strip_prefix(cabecalho))
            .map(str::trim)
            .filter(|arquivo| !arquivo.is_empty())
        else {
            continue;
        };
        if !arquivos.iter().any(|a| a == arquivo) {
            arquivos.push(arquivo.to_string());
        }
    }
    arquivos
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
                "agente": {"t": "texto", "v": evento.agente.nome()},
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
        agente: evento.agente.nome(),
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
        capturar(
            &entrada,
            Agente::ClaudeCode,
            &Ignorar::de(PADRAO),
            1,
            |_| "proj".into(),
        )
        .unwrap()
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
        assert!(
            capturar(
                &sem_sessao,
                Agente::ClaudeCode,
                &Ignorar::de(PADRAO),
                1,
                |_| "p".into()
            )
            .is_err()
        );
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
            ..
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

    /// Spec 68, C12 e C14: um `apply_patch` conta os arquivos dos três cabeçalhos, sem repetir, não conta como
    /// comando nem leva o conteúdo do patch; com um `.env`, não gera nada.
    #[test]
    fn spec68_c12_c14_apply_patch() {
        let patch = "*** Begin Patch\n*** Add File: a.txt\n+oi token=abc\n*** Update File: src/b.rs\n@@\n-x\n+y\n\
                     *** Delete File: c.md\n*** Update File: a.txt\n*** End Patch";
        let Some(Evento {
            conteudo:
                Conteudo::PostToolUse {
                    ferramenta,
                    resumo,
                    arquivo_editado,
                    arquivos_do_patch,
                    comando,
                },
            ..
        }) = uso("apply_patch", json!({"command": patch}))
        else {
            panic!("não é PostToolUse");
        };
        assert_eq!(ferramenta, "apply_patch");
        assert_eq!(arquivos_do_patch, ["a.txt", "src/b.rs", "c.md"]);
        assert_eq!(arquivo_editado, None);
        assert!(!comando);
        assert_eq!(
            resumo,
            "file_path: a.txt\nfile_path: src/b.rs\nfile_path: c.md"
        );
        let com_env = "*** Begin Patch\n*** Add File: /x/.env\n+SEGREDO=1\n*** End Patch";
        assert!(uso("apply_patch", json!({"command": com_env})).is_none());
    }

    /// Spec 69, C14: sem `<dir>/ignorar`, um uso de ferramenta sobre um caminho dos padrões novos não gera
    /// observação, nos eventos do Claude Code e nos do Codex.
    #[test]
    fn spec69_c14_caminhos_novos_nos_dois_agentes() {
        let ignorar = Ignorar::do_arquivo(Path::new("/nao/existe/ignorar"));
        let caminhos = [
            "/x/cliente.pfx",
            "/x/cliente.p12",
            "/x/servidor.key",
            "/x/chaves.jks",
            "/x/infra/prod.tfvars",
            "/home/a/.netrc",
            "/x/.npmrc",
            "/home/a/.kube/kubeconfig",
            "/x/kubeconfig-prod",
            "/x/credentials",
        ];
        let evento = |agente, ferramenta: &str, entrada: Value| {
            let hook = json!({
                "session_id": "s", "cwd": "/x", "hook_event_name": "PostToolUse",
                "tool_name": ferramenta, "tool_input": entrada,
            });
            capturar(&hook, agente, &ignorar, 1, |_| "proj".into()).unwrap()
        };
        for caminho in caminhos {
            let claude = evento(Agente::ClaudeCode, "Read", json!({"file_path": caminho}));
            assert!(claude.is_none(), "Claude Code: {caminho}");
            let patch =
                format!("*** Begin Patch\n*** Update File: {caminho}\n@@\n-a\n+b\n*** End Patch");
            let codex = evento(Agente::Codex, "apply_patch", json!({"command": patch}));
            assert!(codex.is_none(), "Codex: {caminho}");
        }
        let permitido = evento(
            Agente::ClaudeCode,
            "Read",
            json!({"file_path": "/x/src/key.rs"}),
        );
        assert!(permitido.is_some());
    }

    /// Spec 68, C11: o evento leva o agente, e o do Claude Code serializa como antes do Codex.
    #[test]
    fn spec68_c11_agente_no_evento() {
        let entrada = json!({"session_id": "s", "cwd": "/x", "hook_event_name": "SessionStart"});
        let ignorar = Ignorar::de(PADRAO);
        let codex = capturar(&entrada, Agente::Codex, &ignorar, 1, |_| "p".into())
            .unwrap()
            .unwrap();
        assert_eq!(codex.agente, Agente::Codex);
        assert!(
            serde_json::to_string(&codex)
                .unwrap()
                .contains("\"agente\":\"codex\"")
        );
        let claude = capturar(&entrada, Agente::ClaudeCode, &ignorar, 1, |_| "p".into())
            .unwrap()
            .unwrap();
        assert!(!serde_json::to_string(&claude).unwrap().contains("agente"));
        let antigo: Evento = serde_json::from_str(
            r#"{"sessao":"s","projeto":"p","instante":1,"conteudo":{"evento":"SessionStart"}}"#,
        )
        .unwrap();
        assert_eq!(antigo.agente, Agente::ClaudeCode);
    }

    #[test]
    fn sessao_vira_titular_valido() {
        assert_eq!(sessao_valida(" AB:c/d ").as_deref(), Some("ab-c-d"));
        assert_eq!(sessao_valida(""), None);
    }
}
