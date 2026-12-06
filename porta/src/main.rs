//! `porta <configuracao.json>`: abre o ecossistema e escuta até o processo ser encerrado.

use std::path::PathBuf;

use porta::{Configuracao, Porta};

fn main() {
    let Some(caminho) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("uso: porta <configuracao.json>");
        std::process::exit(2);
    };
    let porta = Configuracao::de_arquivo(&caminho)
        .and_then(Porta::iniciar)
        .unwrap_or_else(|e| {
            eprintln!("não abriu: {e}");
            std::process::exit(1);
        });
    println!("porta escutando em {}", porta.endereco());
    porta.esperar();
}
