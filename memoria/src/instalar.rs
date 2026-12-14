//! `memoria instalar --mcp`: mostra o comando que registra `memoria mcp` no Claude Code, e só o roda com `--sim`.
//! `memoria instalar --hooks`: acrescenta os hooks da captura a `~/.claude/settings.json`. `memoria desinstalar`:
//! tira de lá só esses hooks.
//!
//! Com `--codex`, o mesmo no Codex: os hooks vão a `~/.codex/hooks.json` e o MCP passa por `codex mcp add`. O
//! `desinstalar --codex` tira só os hooks da memória e roda `codex mcp remove memoria`. O `config.toml` do Codex nunca
//! é escrito daqui: o registro do MCP e a confiança nos hooks ficam com o próprio Codex.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::consolidar::achar_no_path;
use crate::diretorio::gravar_privado;
use crate::ferramentas::instante_iso;

const USO: &str =
    "uso: memoria instalar [--codex] [--mcp [--sim]] [--hooks] | memoria desinstalar [--codex]";

/// Os eventos que a captura trata, cada um com um hook.
pub const EVENTOS: [&str; 6] = [
    "SessionStart",
    "UserPromptSubmit",
    "PostToolUse",
    "PreCompact",
    "Stop",
    "SessionEnd",
];
const SUBCOMANDO_DO_HOOK: &str = "hook";
/// O prazo, em segundos, de cada hook da memória no Codex. Sem ele, o `SessionEnd` do Codex mata o hook em 1 s, antes
/// dos 1,5 s que o hook se dá para gravar ou enfileirar; 3 s é o teto que o Codex aceita para o `SessionEnd`.
const PRAZO_DO_HOOK_NO_CODEX: u64 = 3;

/// O agente em que a memória se instala.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Alvo {
    ClaudeCode,
    Codex,
}

impl Alvo {
    fn dos_argumentos(argumentos: &[String]) -> Alvo {
        if argumentos.iter().any(|a| a == "--codex") {
            Alvo::Codex
        } else {
            Alvo::ClaudeCode
        }
    }

    /// O programa de linha de comando do agente.
    fn programa(self) -> &'static str {
        match self {
            Alvo::ClaudeCode => "claude",
            Alvo::Codex => "codex",
        }
    }

    /// O arquivo onde ficam os hooks do agente.
    fn arquivo_dos_hooks(self) -> io::Result<PathBuf> {
        let casa = std::env::home_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "sem pasta pessoal"));
        match self {
            Alvo::ClaudeCode => Ok(casa?.join(".claude").join("settings.json")),
            // O Codex lê a pasta dele de `CODEX_HOME` quando ela está definida.
            Alvo::Codex => match std::env::var_os("CODEX_HOME").filter(|c| !c.is_empty()) {
                Some(pasta) => Ok(PathBuf::from(pasta).join("hooks.json")),
                None => Ok(casa?.join(".codex").join("hooks.json")),
            },
        }
    }

    /// O caminho como vai no comando. O Claude Code roda os hooks num shell, que no Windows é o bash do Git: ali `\`
    /// dentro de aspas pode virar escape, e `/` vale nos dois mundos. O Codex os roda no PowerShell, onde `\` dentro
    /// de aspas é só `\`.
    fn caminho_no_comando(self, binario: &str) -> String {
        if cfg!(windows) && self == Alvo::ClaudeCode {
            binario.replace('\\', "/")
        } else {
            binario.to_string()
        }
    }

    /// O comando de cada hook, que também marca o hook como desta instalação: o caminho do binário seguido de `hook`.
    /// No PowerShell, que o Codex usa no Windows, uma string entre aspas só roda como programa depois de `&`.
    fn comando_do_hook(self, binario: &str) -> String {
        let caminho = self.caminho_no_comando(binario);
        match self {
            Alvo::ClaudeCode => format!("\"{caminho}\" {SUBCOMANDO_DO_HOOK}"),
            Alvo::Codex if cfg!(windows) => {
                format!("& \"{caminho}\" {SUBCOMANDO_DO_HOOK} --agente codex")
            }
            Alvo::Codex => format!("\"{caminho}\" {SUBCOMANDO_DO_HOOK} --agente codex"),
        }
    }

    fn hook(self, binario: &str) -> Value {
        let mut hook = json!({"type": "command", "command": self.comando_do_hook(binario)});
        if self == Alvo::Codex {
            hook["timeout"] = json!(PRAZO_DO_HOOK_NO_CODEX);
        }
        hook
    }

    /// Sem `--scope user`, o registro no Claude Code valeria só no diretório onde a instalação rodou. O do Codex já é
    /// do usuário.
    fn argumentos_do_registro(self, binario: &str) -> Vec<String> {
        let argumentos: &[&str] = match self {
            Alvo::ClaudeCode => &[
                "mcp", "add", "--scope", "user", "memoria", "--", binario, "mcp",
            ],
            Alvo::Codex => &["mcp", "add", "memoria", "--", binario, "mcp"],
        };
        argumentos.iter().map(|a| a.to_string()).collect()
    }
}

pub fn instalar(argumentos: &[String]) -> ExitCode {
    let tem = |opcao: &str| argumentos.iter().any(|a| a == opcao);
    if !tem("--mcp") && !tem("--hooks") {
        eprintln!("{USO}");
        return ExitCode::from(2);
    }
    let alvo = Alvo::dos_argumentos(argumentos);
    let binario = match binario() {
        Ok(binario) => binario,
        Err(e) => {
            eprintln!("não achei o caminho do binário memoria: {e}");
            return ExitCode::FAILURE;
        }
    };
    if tem("--hooks") {
        let instalado = alvo
            .arquivo_dos_hooks()
            .and_then(|arquivo| mudar_json(&arquivo, |json| com_hooks(json, &alvo.hook(&binario))));
        if let Err(e) = instalado {
            eprintln!("os hooks não foram instalados: {e}");
            return ExitCode::FAILURE;
        }
        if alvo == Alvo::Codex {
            eprintln!(
                "o Codex só roda hooks revisados: na próxima sessão, aprove os hooks da memória quando ele pedir, ou \
                 em /hooks"
            );
        }
    }
    if tem("--mcp") {
        return instalar_mcp(alvo, &binario, tem("--sim"));
    }
    ExitCode::SUCCESS
}

pub fn desinstalar(argumentos: &[String]) -> ExitCode {
    let alvo = match argumentos {
        [] => Alvo::ClaudeCode,
        [opcao] if opcao == "--codex" => Alvo::Codex,
        _ => {
            eprintln!("{USO}");
            return ExitCode::from(2);
        }
    };
    let desinstalado = binario().and_then(|binario| {
        let caminho = alvo.caminho_no_comando(&binario);
        mudar_json(&alvo.arquivo_dos_hooks()?, |json| sem_hooks(json, &caminho))
    });
    if let Err(e) = desinstalado {
        eprintln!("os hooks não foram desinstalados: {e}");
        return ExitCode::FAILURE;
    }
    match alvo {
        Alvo::ClaudeCode => ExitCode::SUCCESS,
        Alvo::Codex => rodar_o_agente(alvo, &["mcp", "remove", "memoria"].map(String::from)),
    }
}

fn binario() -> io::Result<String> {
    Ok(std::env::current_exe()?.display().to_string())
}

fn instalar_mcp(alvo: Alvo, binario: &str, sim: bool) -> ExitCode {
    let argumentos = alvo.argumentos_do_registro(binario);
    println!("{} {}", alvo.programa(), argumentos.join(" "));
    if !sim {
        eprintln!("nada foi executado: rode de novo com --sim para registrar");
        return ExitCode::SUCCESS;
    }
    rodar_o_agente(alvo, &argumentos)
}

fn rodar_o_agente(alvo: Alvo, argumentos: &[String]) -> ExitCode {
    let programa = alvo.programa();
    match executar(alvo, argumentos) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!(
                "o {programa} falhou em: {programa} {}",
                argumentos.join(" ")
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("não consegui rodar o {programa}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// No Windows, o `codex` instalado pelo npm é um `.cmd`, que o `Command` não acha só pelo nome.
fn executar(alvo: Alvo, argumentos: &[String]) -> io::Result<bool> {
    let programa = match alvo {
        Alvo::ClaudeCode => PathBuf::from(alvo.programa()),
        Alvo::Codex => achar_no_path(alvo.programa(), std::env::var_os("PATH"))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "o codex não está no PATH"))?,
    };
    Ok(Command::new(programa).args(argumentos).status()?.success())
}

/// O hook é desta instalação quando o comando tem o caminho do binário, entre aspas, seguido de `hook` e de nada ou
/// de mais argumentos.
fn e_nosso(hook: &Value, caminho: &str) -> bool {
    let marca = format!("{caminho}\" {SUBCOMANDO_DO_HOOK}");
    hook["command"].as_str().is_some_and(|comando| {
        comando.match_indices(&marca).any(|(inicio, _)| {
            let resto = &comando[inicio + marca.len()..];
            resto.trim().is_empty() || resto.starts_with(' ')
        })
    })
}

/// Acrescenta um grupo com o hook a cada evento que ainda não tem o comando. Devolve se mudou algo.
fn com_hooks(json: &mut Value, hook: &Value) -> io::Result<bool> {
    let comando = &hook["command"];
    let hooks = objeto(json)?.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks
        .as_object_mut()
        .ok_or_else(|| invalido("\"hooks\" não é um objeto"))?;
    let mut mudou = false;
    for evento in EVENTOS {
        let grupos = hooks
            .entry(evento)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| invalido(&format!("\"hooks.{evento}\" não é uma lista")))?;
        let ja_tem = grupos
            .iter()
            .flat_map(|g| g["hooks"].as_array().into_iter().flatten())
            .any(|h| &h["command"] == comando);
        if !ja_tem {
            grupos.push(json!({"hooks": [hook]}));
            mudou = true;
        }
    }
    Ok(mudou)
}

/// Tira os hooks desta instalação. Um grupo, um evento ou o `hooks` que ficam vazios por causa disso saem também;
/// o que já estava vazio fica como estava.
fn sem_hooks(json: &mut Value, caminho: &str) -> io::Result<bool> {
    let raiz = objeto(json)?;
    let Some(hooks) = raiz.get_mut("hooks").and_then(Value::as_object_mut) else {
        return Ok(false);
    };
    let mut mudou = false;
    let mut eventos_esvaziados = Vec::new();
    for (evento, grupos) in hooks.iter_mut() {
        let Some(grupos) = grupos.as_array_mut() else {
            continue;
        };
        let antes = grupos.len();
        let mut tirou_do_evento = false;
        grupos.retain_mut(|grupo| {
            let Some(lista) = grupo.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let tamanho = lista.len();
            lista.retain(|h| !e_nosso(h, caminho));
            let tirou = lista.len() != tamanho;
            tirou_do_evento |= tirou;
            !(tirou && lista.is_empty())
        });
        mudou |= tirou_do_evento;
        if tirou_do_evento && grupos.is_empty() && antes > 0 {
            eventos_esvaziados.push(evento.clone());
        }
    }
    for evento in eventos_esvaziados {
        hooks.remove(&evento);
    }
    if mudou && hooks.is_empty() {
        raiz.remove("hooks");
    }
    Ok(mudou)
}

fn objeto(json: &mut Value) -> io::Result<&mut Map<String, Value>> {
    json.as_object_mut()
        .ok_or_else(|| invalido("o arquivo dos hooks não é um objeto"))
}

fn invalido(motivo: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, motivo.to_string())
}

/// Lê o arquivo dos hooks (ou começa de `{}`), aplica a mudança e, só se ela mudou algo, guarda uma cópia do original
/// e grava o novo de uma vez. Um arquivo que não é JSON não é tocado.
fn mudar_json(
    caminho: &Path,
    mudar: impl FnOnce(&mut Value) -> io::Result<bool>,
) -> io::Result<()> {
    let original = match fs::read(caminho) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut valor: Value = match &original {
        Some(bytes) => serde_json::from_slice(bytes)
            .map_err(|e| invalido(&format!("{} não é JSON: {e}", caminho.display())))?,
        None => json!({}),
    };
    if !mudar(&mut valor)? {
        eprintln!("nada a mudar em {}", caminho.display());
        return Ok(());
    }
    if let Some(bytes) = &original {
        let copia = copia_livre(caminho);
        fs::write(&copia, bytes)?;
        eprintln!("cópia do original em {}", copia.display());
    }
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta)?;
    }
    let mut texto = serde_json::to_vec_pretty(&valor).map_err(io::Error::other)?;
    texto.push(b'\n');
    gravar_privado(caminho, &texto)?;
    eprintln!("{} atualizado", caminho.display());
    Ok(())
}

/// `<arquivo>.memoria-<data>`, com um sufixo quando a cópia daquele segundo já existe: uma cópia nunca apaga outra.
fn copia_livre(caminho: &Path) -> PathBuf {
    let milissegundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let data = instante_iso(milissegundos).replace([':', '-'], "");
    let base = format!("{}.memoria-{data}", caminho.display());
    (1..)
        .map(|n| match n {
            1 => PathBuf::from(&base),
            n => PathBuf::from(format!("{base}-{n}")),
        })
        .find(|c| !c.exists())
        .expect("há sempre um sufixo livre")
}

#[cfg(test)]
mod testes {
    use super::*;

    const BINARIO: &str = "/opt/bin/memoria";

    fn comando() -> String {
        Alvo::ClaudeCode.comando_do_hook(BINARIO)
    }

    fn hook() -> Value {
        Alvo::ClaudeCode.hook(BINARIO)
    }

    fn original() -> Value {
        json!({
            "model": "opus",
            "permissions": {"allow": ["Bash(ls)"]},
            "hooks": {
                "PostToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "prettier --write"}]}],
            },
        })
    }

    /// C13: os seis hooks entram, as outras chaves e o hook do usuário ficam, e a segunda vez não muda nada.
    #[test]
    fn c13_instalar_acrescenta_sem_duplicar() {
        let mut settings = original();
        assert!(com_hooks(&mut settings, &hook()).unwrap());
        assert_eq!(settings["model"], "opus");
        assert_eq!(settings["permissions"], original()["permissions"]);
        for evento in EVENTOS {
            let grupos = settings["hooks"][evento].as_array().unwrap();
            let nossos = grupos
                .iter()
                .flat_map(|g| g["hooks"].as_array().unwrap())
                .filter(|h| h["command"] == comando())
                .count();
            assert_eq!(nossos, 1, "{evento}");
        }
        assert_eq!(
            settings["hooks"]["PostToolUse"][0],
            original()["hooks"]["PostToolUse"][0]
        );
        let uma_vez = settings.clone();
        assert!(!com_hooks(&mut settings, &hook()).unwrap());
        assert_eq!(settings, uma_vez);
    }

    /// C14: desinstalar devolve o settings.json ao que era antes de instalar.
    #[test]
    fn c14_desinstalar_tira_so_o_que_instalou() {
        let mut settings = original();
        com_hooks(&mut settings, &hook()).unwrap();
        assert!(sem_hooks(&mut settings, BINARIO).unwrap());
        assert_eq!(settings, original());
        assert!(!sem_hooks(&mut settings, BINARIO).unwrap());

        let mut vazio = json!({"model": "opus"});
        com_hooks(&mut vazio, &hook()).unwrap();
        sem_hooks(&mut vazio, BINARIO).unwrap();
        assert_eq!(vazio, json!({"model": "opus"}));
    }

    /// C13: o comando leva o caminho do binário seguido de `hook`.
    #[test]
    fn c13_comando_marca_o_hook() {
        assert_eq!(comando(), "\"/opt/bin/memoria\" hook");
        assert!(e_nosso(&json!({"command": comando()}), BINARIO));
        assert!(!e_nosso(
            &json!({"command": "\"/opt/bin/memoria\" mcp"}),
            BINARIO
        ));
        assert!(!e_nosso(&json!({"command": "outro hook"}), BINARIO));
    }

    /// Spec 68, C1: no Codex, o comando é o caminho seguido de `hook --agente codex`, no PowerShell com `&`, e é
    /// reconhecido como da memória; o de outra ferramenta no mesmo evento, não.
    #[test]
    fn spec68_c1_comando_do_codex() {
        let comando = Alvo::Codex.comando_do_hook(BINARIO);
        if cfg!(windows) {
            assert_eq!(comando, "& \"/opt/bin/memoria\" hook --agente codex");
        } else {
            assert_eq!(comando, "\"/opt/bin/memoria\" hook --agente codex");
        }
        let caminho = Alvo::Codex.caminho_no_comando(BINARIO);
        assert!(e_nosso(&json!({"command": comando}), &caminho));
        assert!(!e_nosso(
            &json!({"command": "& \"C:\\ai-memory.exe\" hook --event stop --agent codex"}),
            &caminho
        ));
        assert!(!e_nosso(
            &json!({"command": "& \"/opt/bin/memoria\" hooks"}),
            &caminho
        ));
        assert_eq!(
            Alvo::Codex.hook(BINARIO)["timeout"],
            json!(PRAZO_DO_HOOK_NO_CODEX)
        );
    }

    /// Spec 68, C1, C2 e C6: no `hooks.json` do Codex, a memória entra em cada evento ao lado das outras ferramentas
    /// e sai sem tocar nelas.
    #[test]
    fn spec68_c2_c6_hooks_do_codex_ao_lado_dos_outros() {
        let alheio = json!({
            "hooks": {
                "Stop": [{"matcher": "", "hooks": [{"type": "command", "command": "& \"C:\\outro.exe\" hook --event stop"}]}],
                "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "caveman hook", "timeout": 5}]}],
            }
        });
        let mut json = alheio.clone();
        assert!(com_hooks(&mut json, &Alvo::Codex.hook(BINARIO)).unwrap());
        assert_eq!(json["hooks"]["Stop"][0], alheio["hooks"]["Stop"][0]);
        assert_eq!(json["hooks"]["PreToolUse"], alheio["hooks"]["PreToolUse"]);
        for evento in EVENTOS {
            assert!(
                json["hooks"][evento]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|g| g["hooks"].as_array().unwrap())
                    .any(|h| h["command"]
                        .as_str()
                        .unwrap()
                        .ends_with("hook --agente codex")),
                "{evento}"
            );
        }
        assert!(sem_hooks(&mut json, &Alvo::Codex.caminho_no_comando(BINARIO)).unwrap());
        assert_eq!(json, alheio);
    }

    /// Spec 68, C5: o registro do MCP no Codex é `codex mcp add memoria -- <binário> mcp`.
    #[test]
    fn spec68_c5_registro_no_codex() {
        assert_eq!(Alvo::Codex.programa(), "codex");
        assert_eq!(
            Alvo::Codex.argumentos_do_registro(BINARIO),
            ["mcp", "add", "memoria", "--", BINARIO, "mcp"]
        );
    }
}
