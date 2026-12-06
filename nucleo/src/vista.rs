//! O que um leitor do fluxo precisa do ecossistema (ARQUITETURA 5; spec 26): as partições que ele lê, o trecho de
//! cada uma e um jeito de escrever que chega à partição dona.
//!
//! Num processo só, o próprio `Ecossistema` é a vista. Com as partições em nós diferentes, a porta dá uma vista que
//! lê e escreve pela rede, e o leitor não muda.

use std::io;
use std::path::Path;

use crate::acontecimento::{Acontecimento, Decisao, Entrada};
use crate::dominio::Dominio;
use crate::ecossistema::Ecossistema;

pub trait Vista {
    fn dominio(&self) -> &Dominio;

    /// Onde o leitor guarda a posição.
    fn diretorio(&self) -> &Path;

    /// As partições que esta vista lê, em ordem de (fonte, índice).
    fn particoes_lidas(&self) -> Vec<(String, u32)>;

    /// Até `maximo` entradas da partição, a partir da posição `desde` (quantas já foram lidas).
    fn trecho(
        &self,
        fonte: &str,
        indice: u32,
        desde: u64,
        maximo: usize,
    ) -> io::Result<Vec<Entrada>>;

    /// Quantas entradas a partição tem.
    fn total(&self, fonte: &str, indice: u32) -> io::Result<u64>;

    /// A entrada de um acontecimento pelo id (`<fonte>/p<i>/<posição>`), lida da partição dona.
    fn entrada(&self, id: &str) -> io::Result<Option<Entrada>> {
        let Some((fonte, resto)) = id.split_once("/p") else {
            return Ok(None);
        };
        let Some((indice, posicao)) = resto.split_once('/') else {
            return Ok(None);
        };
        let (Ok(indice), Ok(posicao)) = (indice.parse::<u32>(), posicao.parse::<u64>()) else {
            return Ok(None);
        };
        if posicao == 0
            || !self
                .particoes_lidas()
                .contains(&(fonte.to_string(), indice))
        {
            return Ok(None);
        }
        Ok(self
            .trecho(fonte, indice, posicao - 1, 1)?
            .pop()
            .filter(|e| e.id == id))
    }

    /// Decide cada acontecimento na partição dona, onde ela estiver, e devolve as decisões na ordem.
    fn escrever_lote(&mut self, acontecimentos: &[Acontecimento]) -> io::Result<Vec<Decisao>>;
}

impl Vista for Ecossistema {
    fn dominio(&self) -> &Dominio {
        &self.dominio
    }

    fn diretorio(&self) -> &Path {
        Ecossistema::diretorio(self)
    }

    fn particoes_lidas(&self) -> Vec<(String, u32)> {
        self.particoes()
            .map(|p| (p.fonte.clone(), p.indice))
            .collect()
    }

    fn trecho(
        &self,
        fonte: &str,
        indice: u32,
        desde: u64,
        maximo: usize,
    ) -> io::Result<Vec<Entrada>> {
        self.particao(fonte, indice).trecho(desde, maximo)
    }

    fn total(&self, fonte: &str, indice: u32) -> io::Result<u64> {
        Ok(self.particao(fonte, indice).total())
    }

    fn entrada(&self, id: &str) -> io::Result<Option<Entrada>> {
        Ecossistema::entrada(self, id)
    }

    fn escrever_lote(&mut self, acontecimentos: &[Acontecimento]) -> io::Result<Vec<Decisao>> {
        Ecossistema::escrever_lote(self, acontecimentos)
    }
}
