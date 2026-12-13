//! Os caminhos que a captura nunca observa. Vêm de `<dir>/ignorar`, um padrão por linha; sem o arquivo, valem os
//! padrões de sempre. Um padrão com `/` no fim é uma pasta em qualquer ponto do caminho; os outros casam com o nome do
//! arquivo, com `*` e `?`.

use std::fs;
use std::path::Path;

pub const PADRAO: [&str; 4] = [".env*", "*.pem", "id_rsa*", "secrets/"];

pub struct Ignorar {
    padroes: Vec<String>,
}

impl Ignorar {
    pub fn de(padroes: impl IntoIterator<Item = impl Into<String>>) -> Ignorar {
        Ignorar {
            padroes: padroes.into_iter().map(Into::into).collect(),
        }
    }

    /// O `<dir>/ignorar`, sem linhas vazias nem comentários (`#`), ou o padrão quando ele não existe.
    pub fn do_arquivo(arquivo: &Path) -> Ignorar {
        match fs::read_to_string(arquivo) {
            Ok(texto) => Ignorar::de(
                texto
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with('#')),
            ),
            Err(_) => Ignorar::de(PADRAO),
        }
    }

    pub fn casa(&self, caminho: &str) -> bool {
        let caminho = caminho.replace('\\', "/");
        let partes: Vec<&str> = caminho.split('/').filter(|p| !p.is_empty()).collect();
        let Some(nome) = partes.last() else {
            return false;
        };
        // A última parte também conta como pasta: o `path` de um Grep pode ser a própria pasta ignorada.
        self.padroes
            .iter()
            .any(|padrao| match padrao.strip_suffix('/') {
                Some(pasta) => partes.iter().any(|p| glob(pasta, p)),
                None => glob(padrao, nome),
            })
    }
}

/// `*` casa com qualquer sequência, inclusive vazia, e `?` com um caractere.
fn glob(padrao: &str, nome: &str) -> bool {
    let padrao: Vec<char> = padrao.chars().collect();
    let nome: Vec<char> = nome.chars().collect();
    let (mut p, mut n) = (0, 0);
    // A última estrela vista e onde o nome estava nela: um desencontro volta para lá e a estrela engole mais um.
    let mut retorno: Option<(usize, usize)> = None;
    while n < nome.len() {
        if p < padrao.len() && (padrao[p] == '?' || padrao[p] == nome[n]) {
            p += 1;
            n += 1;
        } else if p < padrao.len() && padrao[p] == '*' {
            retorno = Some((p, n));
            p += 1;
        } else if let Some((estrela, desde)) = retorno {
            p = estrela + 1;
            n = desde + 1;
            retorno = Some((estrela, desde + 1));
        } else {
            return false;
        }
    }
    padrao[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod testes {
    use super::*;

    /// C8: o padrão de `ignorar` casa com `.env*`, `*.pem`, `id_rsa*` e `secrets/`.
    #[test]
    fn c8_padrao() {
        let ignorar = Ignorar::de(PADRAO);
        for caminho in [
            "/proj/.env",
            "C:\\proj\\.env.local",
            "certs/servidor.pem",
            "/home/a/.ssh/id_rsa",
            "/home/a/.ssh/id_rsa.pub",
            "/proj/secrets/db.json",
            "secrets/a/b.txt",
        ] {
            assert!(ignorar.casa(caminho), "{caminho}");
        }
        for caminho in [
            "/proj/src/env.rs",
            "/proj/pem.txt",
            "/proj/secrets.md",
            "/proj/meu.env",
            "",
        ] {
            assert!(!ignorar.casa(caminho), "{caminho}");
        }
    }

    #[test]
    fn glob_com_estrela_e_interrogacao() {
        assert!(glob("a*b*c", "aXbYYc"));
        assert!(glob("a?c", "abc"));
        assert!(!glob("a*b", "aXc"));
        assert!(glob("*", ""));
    }
}
