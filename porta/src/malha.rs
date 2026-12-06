//! A vista do ecossistema pela rede (spec 26): lê o fluxo de uma partição daqui pelo decisor local, e o de uma
//! partição de outro nó pela rota `/fluxo` de lá; escreve levando cada acontecimento ao nó dono. Só é usada fora da
//! thread do decisor, porque espera a rede.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nucleo::{Acontecimento, Decisao, Dominio, Entrada, Vista};

use crate::decisor::Ordem;
use crate::nos::ParticaoId;
use crate::{Contexto, ESPERA_DE_OUTRO_NO, Saida, decidir_nos_donos, http, pedir};

pub struct Malha {
    contexto: Arc<Contexto>,
    diretorio: PathBuf,
    particoes: Vec<ParticaoId>,
}

fn falha((status, corpo): Saida) -> io::Error {
    io::Error::other(format!("{status}: {corpo}"))
}

impl Malha {
    pub fn nova(contexto: Arc<Contexto>, diretorio: PathBuf, particoes: Vec<ParticaoId>) -> Malha {
        Malha {
            contexto,
            diretorio,
            particoes,
        }
    }

    /// O trecho e o total da partição, de onde ela estiver.
    fn fluxo(
        &self,
        fonte: &str,
        indice: u32,
        desde: u64,
        maximo: usize,
    ) -> io::Result<(Vec<Entrada>, u64)> {
        let particao = (fonte.to_string(), indice);
        let mapa = &self.contexto.mapa;
        if mapa.local(&particao) {
            return pedir(&self.contexto.ordens, |resposta| {
                Ordem::Fluxo(particao.0, indice, desde, maximo, false, resposta)
            })
            .map_err(falha);
        }
        let dono = mapa.dono(&particao);
        let token = mapa.token().expect("há outro nó, então há token dos nós");
        let alvo = format!("/fluxo?fonte={fonte}&indice={indice}&desde={desde}&maximo={maximo}");
        let (status, corpo) = http::obter(mapa.endereco(dono), &alvo, token, ESPERA_DE_OUTRO_NO)?;
        if status != 200 {
            return Err(falha((status, corpo)));
        }
        let entradas =
            serde_json::from_value(corpo["entradas"].clone()).map_err(io::Error::other)?;
        let total = corpo["total"]
            .as_u64()
            .ok_or_else(|| io::Error::other(format!("o nó {dono} não disse o total")))?;
        Ok((entradas, total))
    }
}

impl Vista for Malha {
    fn dominio(&self) -> &Dominio {
        &self.contexto.dominio
    }

    fn diretorio(&self) -> &Path {
        &self.diretorio
    }

    fn particoes_lidas(&self) -> Vec<(String, u32)> {
        self.particoes.clone()
    }

    fn trecho(
        &self,
        fonte: &str,
        indice: u32,
        desde: u64,
        maximo: usize,
    ) -> io::Result<Vec<Entrada>> {
        // A rota limita cada pedido; o leitor pede de novo na volta seguinte.
        Ok(self.fluxo(fonte, indice, desde, maximo.min(10_000))?.0)
    }

    fn total(&self, fonte: &str, indice: u32) -> io::Result<u64> {
        Ok(self.fluxo(fonte, indice, 0, 0)?.1)
    }

    fn escrever_lote(&mut self, acontecimentos: &[Acontecimento]) -> io::Result<Vec<Decisao>> {
        decidir_nos_donos(&self.contexto, acontecimentos, false).map_err(falha)
    }
}
