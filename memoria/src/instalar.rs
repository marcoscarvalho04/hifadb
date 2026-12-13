//! `memoria instalar --mcp`: mostra o comando que registra `memoria mcp` no Claude Code, e só o roda com `--sim`.
//! `memoria instalar --hooks`: acrescenta os hooks da captura a `~/.claude/settings.json`. `memoria desinstalar`:
//! tira de lá só esses hooks.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::diretorio::gravar_privado;
use crate::ferramentas::instante_iso;

const USO: &str = "uso: memoria instalar [--mcp [--sim]] [--hooks]";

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

pub fn instalar(argumentos: &[String]) -> ExitCode {
    let tem = |opcao: &str| argumentos.iter().any(|a| a == opcao);
    if !tem("--mcp") && !tem("--hooks") {
        eprintln!("{USO}");
        return ExitCode::from(2);
    }
    let binario = match binario() {
        Ok(binario) => binario,
        Err(e) => {
            eprintln!("não achei o caminho do binário memoria: {e}");
            return ExitCode::FAILURE;
        }
    };
    if tem("--hooks") {
        let instalado = mudar_settings(|settings| com_hooks(settings, &comando_do_hook(&binario)));
        if let Err(e) = instalado {
            eprintln!("os hooks não foram instalados: {e}");
            return ExitCode::FAILURE;
        }
    }
    if tem("--mcp") {
        return instalar_mcp(&binario, tem("--sim"));
    }
    ExitCode::SUCCESS
}

pub fn desinstalar() -> ExitCode {
    let desinstalado = binario().and_then(|binario| {
        mudar_settings(|settings| sem_hooks(settings, &caminho_no_comando(&binario)))
    });
    match desinstalado {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("os hooks não foram desinstalados: {e}");
            ExitCode::FAILURE
        }
    }
}

fn binario() -> io::Result<String> {
    Ok(std::env::current_exe()?.display().to_string())
}

fn instalar_mcp(binario: &str, sim: bool) -> ExitCode {
    let argumentos_do_claude = argumentos_do_claude(binario);
    println!("claude {}", argumentos_do_claude.join(" "));
    if !sim {
        eprintln!("nada foi executado: rode de novo com --sim para registrar");
        return ExitCode::SUCCESS;
    }
    match executar(&argumentos_do_claude) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("o claude não registrou a memória");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("não consegui rodar o claude: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Sem `--scope user`, o registro valeria só no diretório onde a instalação rodou.
fn argumentos_do_claude(binario: &str) -> Vec<String> {
    [
        "mcp", "add", "--scope", "user", "memoria", "--", binario, "mcp",
    ]
    .map(String::from)
    .to_vec()
}

fn executar(argumentos: &[String]) -> io::Result<bool> {
    Ok(Command::new("claude").args(argumentos).status()?.success())
}

/// O caminho como vai no comando. O Claude Code roda os hooks num shell, que no Windows é o bash do Git: ali `\` dentro
/// de aspas pode virar escape, e `/` vale nos dois mundos.
fn caminho_no_comando(binario: &str) -> String {
    if cfg!(windows) {
        binario.replace('\\', "/")
    } else {
        binario.to_string()
    }
}

/// O comando de cada hook, que também marca o hook como desta instalação: o caminho do binário seguido de `hook`.
fn comando_do_hook(binario: &str) -> String {
    format!("\"{}\" {SUBCOMANDO_DO_HOOK}", caminho_no_comando(binario))
}

fn e_nosso(hook: &Value, caminho: &str) -> bool {
    hook["command"].as_str().is_some_and(|comando| {
        comando.contains(caminho) && comando.trim_end().ends_with(SUBCOMANDO_DO_HOOK)
    })
}

/// Acrescenta um grupo com o hook a cada evento que ainda não tem o comando. Devolve se mudou algo.
fn com_hooks(settings: &mut Value, comando: &str) -> io::Result<bool> {
    let hooks = objeto(settings)?
        .entry("hooks")
        .or_insert_with(|| json!({}));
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
            .any(|h| h["command"] == comando);
        if !ja_tem {
            grupos.push(json!({"hooks": [{"type": "command", "command": comando}]}));
            mudou = true;
        }
    }
    Ok(mudou)
}

/// Tira os hooks desta instalação. Um grupo, um evento ou o `hooks` que ficam vazios por causa disso saem também;
/// o que já estava vazio fica como estava.
fn sem_hooks(settings: &mut Value, caminho: &str) -> io::Result<bool> {
    let raiz = objeto(settings)?;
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

fn objeto(settings: &mut Value) -> io::Result<&mut Map<String, Value>> {
    settings
        .as_object_mut()
        .ok_or_else(|| invalido("o settings.json não é um objeto"))
}

fn invalido(motivo: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, motivo.to_string())
}

fn settings() -> io::Result<PathBuf> {
    std::env::home_dir()
        .map(|casa| casa.join(".claude").join("settings.json"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "sem pasta pessoal"))
}

/// Lê o `settings.json` (ou começa de `{}`), aplica a mudança e, só se ela mudou algo, guarda uma cópia do original e
/// grava o novo de uma vez. Um `settings.json` que não é JSON não é tocado.
fn mudar_settings(mudar: impl FnOnce(&mut Value) -> io::Result<bool>) -> io::Result<()> {
    let caminho = settings()?;
    let original = match fs::read(&caminho) {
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
        let copia = copia_livre(&caminho);
        fs::write(&copia, bytes)?;
        eprintln!("cópia do original em {}", copia.display());
    }
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta)?;
    }
    let mut texto = serde_json::to_vec_pretty(&valor).map_err(io::Error::other)?;
    texto.push(b'\n');
    gravar_privado(&caminho, &texto)?;
    eprintln!("{} atualizado", caminho.display());
    Ok(())
}

/// `settings.json.memoria-<data>`, com um sufixo quando a cópia daquele segundo já existe: uma cópia nunca apaga
/// outra.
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
        comando_do_hook(BINARIO)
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
        assert!(com_hooks(&mut settings, &comando()).unwrap());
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
        assert!(!com_hooks(&mut settings, &comando()).unwrap());
        assert_eq!(settings, uma_vez);
    }

    /// C14: desinstalar devolve o settings.json ao que era antes de instalar.
    #[test]
    fn c14_desinstalar_tira_so_o_que_instalou() {
        let mut settings = original();
        com_hooks(&mut settings, &comando()).unwrap();
        assert!(sem_hooks(&mut settings, BINARIO).unwrap());
        assert_eq!(settings, original());
        assert!(!sem_hooks(&mut settings, BINARIO).unwrap());

        let mut vazio = json!({"model": "opus"});
        com_hooks(&mut vazio, &comando()).unwrap();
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
}
