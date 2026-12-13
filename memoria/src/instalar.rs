//! `memoria instalar --mcp`: mostra o comando que registra `memoria mcp` no Claude Code, e só o roda com `--sim`.

use std::io;
use std::process::{Command, ExitCode};

const USO: &str = "uso: memoria instalar --mcp [--sim]";

pub fn instalar(argumentos: &[String]) -> ExitCode {
    let tem = |opcao: &str| argumentos.iter().any(|a| a == opcao);
    if !tem("--mcp") {
        eprintln!("{USO}");
        return ExitCode::from(2);
    }
    let binario = match std::env::current_exe() {
        Ok(caminho) => caminho.display().to_string(),
        Err(e) => {
            eprintln!("não achei o caminho do binário memoria: {e}");
            return ExitCode::FAILURE;
        }
    };
    let argumentos_do_claude = argumentos_do_claude(&binario);
    println!("claude {}", argumentos_do_claude.join(" "));
    if !tem("--sim") {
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
