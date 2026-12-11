//! Spec 57-visualizador-pela-porta, critérios C1 a C3: a página servida pela porta, sem nada de fora e sem guardar o
//! token.

mod comum;

use std::io::{Read, Write};
use std::net::TcpStream;

use comum::*;

const PAGINA: &str = include_str!("../src/ver.html");

fn pedir_pagina(a: &Ambiente) -> (String, String) {
    let mut conexao = TcpStream::connect(a.endereco()).unwrap();
    conexao
        .write_all(b"GET /ver HTTP/1.1\r\nHost: porta\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resposta = Vec::new();
    conexao.read_to_end(&mut resposta).unwrap();
    let resposta = String::from_utf8(resposta).unwrap();
    let (cabecalho, corpo) = resposta.split_once("\r\n\r\n").unwrap();
    (cabecalho.to_string(), corpo.to_string())
}

#[test]
fn c1_ver_serve_a_pagina_sem_token() {
    let a = Ambiente::novo();
    let (cabecalho, corpo) = pedir_pagina(&a);
    assert!(cabecalho.starts_with("HTTP/1.1 200"), "{cabecalho}");
    assert!(
        cabecalho.contains("Content-Type: text/html; charset=utf-8"),
        "{cabecalho}"
    );
    assert!(
        cabecalho.contains("Content-Security-Policy: default-src 'none'"),
        "{cabecalho}"
    );
    assert!(cabecalho.contains("connect-src 'self'"), "{cabecalho}");
    assert_eq!(corpo, PAGINA);
    // As rotas de dados continuam pedindo token.
    let (status, _) = a
        .cliente()
        .pedir("GET", "/especies?proposito=atendimento", None, None);
    assert_eq!(status, 401);
}

#[test]
fn c2_nada_de_fora() {
    for proibido in [
        "<script src",
        "<link ",
        "@import",
        "url(http",
        "fetch(\"http",
        "fetch('http",
        "fetch(`http",
    ] {
        assert!(!PAGINA.contains(proibido), "{proibido}");
    }
}

#[test]
fn c3_o_token_so_fica_na_memoria() {
    for proibido in [
        "localStorage",
        "sessionStorage",
        "document.cookie",
        "indexedDB",
    ] {
        assert!(!PAGINA.contains(proibido), "{proibido}");
    }
}
