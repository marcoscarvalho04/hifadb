//! O que os leitores que gravam linhas (vizinhança, avisos) fazem igual com os seus arquivos.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;

/// Uma queda no meio de uma linha a deixa sem LF; o que vier depois se colaria a ela. O resto incompleto sai: o
/// leitor entrega de novo o que ele continha.
pub(crate) fn cortar_linha_incompleta(caminho: &Path) -> io::Result<()> {
    let conteudo = fs::read(caminho)?;
    if conteudo.last().is_some_and(|b| *b != b'\n') {
        let fim = conteudo
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |i| i + 1);
        let arquivo = OpenOptions::new().write(true).open(caminho)?;
        arquivo.set_len(fim as u64)?;
        arquivo.sync_all()?;
    }
    Ok(())
}
