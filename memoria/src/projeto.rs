//! O projeto de um diretório de trabalho: o remoto `origin` do git sem o host ou, sem remoto, o nome da pasta.

use std::path::Path;
use std::process::{Command, Stdio};

/// O projeto reservado ao que vale para todos.
pub const GLOBAL: &str = "_global";

pub fn do_diretorio(cwd: &Path) -> String {
    remoto_de(cwd)
        .and_then(|url| id_do_remoto(&url))
        .unwrap_or_else(|| nome_da_pasta(cwd))
}

/// A entidade do projeto no grafo.
pub fn entidade(projeto: &str) -> String {
    format!("projeto:{projeto}")
}

fn remoto_de(cwd: &Path) -> Option<String> {
    // A saída do git é capturada: nada dele pode chegar ao stdout do `memoria mcp`.
    let saida = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(["config", "--get", "remote.origin.url"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let url = String::from_utf8(saida.stdout).ok()?;
    (saida.status.success() && !url.trim().is_empty()).then(|| url.trim().to_string())
}

/// `git@github.com:a/b.git`, `https://github.com/a/b.git` e `ssh://git@host:22/a/b` são `a/b`. Um remoto que é uma
/// pasta local não tem host a tirar, e não vale como id.
pub fn id_do_remoto(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    let caminho = match url.split_once("://") {
        Some((_, resto)) => resto.split_once('/')?.1,
        None => {
            let (host, resto) = url.split_once(':')?;
            // `C:\repos\x` e `/srv/x:y` são pastas, e não `host:caminho`.
            if host.len() < 2 || host.contains(['/', '\\']) {
                return None;
            }
            resto
        }
    };
    let caminho = caminho.trim_matches('/');
    (!caminho.is_empty()).then(|| caminho.to_string())
}

fn nome_da_pasta(cwd: &Path) -> String {
    cwd.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "sem-nome".into())
}

#[cfg(test)]
mod testes {
    use super::*;

    /// C10: o id do projeto é o remoto sem o host.
    #[test]
    fn c10_remoto_sem_o_host() {
        for url in [
            "git@github.com:a/b.git",
            "https://github.com/a/b.git",
            "https://github.com/a/b",
            "ssh://git@host.com:22/a/b.git",
            "git@gitlab.com:a/b/\n",
        ] {
            assert_eq!(id_do_remoto(url).as_deref(), Some("a/b"), "{url}");
        }
    }

    /// C10: um remoto que é pasta local não vale como id.
    #[test]
    fn c10_remoto_local_nao_vale() {
        for url in [r"C:\repos\x", "/srv/repos/x", "relativo"] {
            assert_eq!(id_do_remoto(url), None, "{url}");
        }
    }

    /// C10: sem remoto, o nome da pasta.
    #[test]
    fn c10_sem_remoto_o_nome_da_pasta() {
        assert_eq!(nome_da_pasta(Path::new("/tmp/meu-projeto")), "meu-projeto");
    }
}
