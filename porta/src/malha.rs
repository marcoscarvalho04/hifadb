//! A vista do ecossistema pela rede (spec 26): lê o fluxo de uma partição daqui pelo decisor local, e o de uma
//! partição de outro nó pela rota `/fluxo` de lá; escreve levando cada acontecimento ao nó dono. Só é usada fora da
//! thread do decisor, porque espera a rede.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use nucleo::{Acontecimento, Decisao, Dominio, Entrada, Vista};

use crate::decisor::{Ordem, PedidoDeFluxo};
use crate::nos::ParticaoId;
use crate::{Contexto, Saida, chamar_no, decidir_nos_donos, pedir};

/// O mais que um trecho de fluxo espera outro nó.
const ESPERA_DO_FLUXO: Duration = Duration::from_secs(1);
/// Depois de um nó não responder, quanto tempo a malha não pergunta a ele de novo. Um nó mudo prende os leitores daqui
/// por no máximo `ESPERA_DO_FLUXO` a cada `RECUO`.
const RECUO: Duration = Duration::from_secs(5);

pub struct Malha {
    contexto: Arc<Contexto>,
    diretorio: PathBuf,
    particoes: Vec<ParticaoId>,
    /// Nó que não respondeu -> até quando não perguntar a ele.
    recuo: RefCell<BTreeMap<String, Instant>>,
}

/// O nó dono não está ao alcance agora: nada novo se lê dele nesta volta.
fn fora_do_ar(no: &str, motivo: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotConnected,
        format!("o nó {no} não responde: {motivo}"),
    )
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
            recuo: RefCell::new(BTreeMap::new()),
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
        let mapa = self.contexto.mapa.atual();
        if mapa.local(&particao) {
            let pedido = PedidoDeFluxo {
                fonte: particao.0,
                indice,
                desde,
                maximo,
                replica: false,
                mudanca: false,
                ate: None,
            };
            return pedir(&self.contexto.ordens, |resposta| {
                Ordem::Fluxo(pedido, resposta)
            })
            .map_err(falha);
        }
        let dono = mapa.dono(&particao);
        if let Some(ate) = self.recuo.borrow().get(dono)
            && Instant::now() < *ate
        {
            return Err(fora_do_ar(dono, "em recuo"));
        }
        let alvo = format!("/fluxo?fonte={fonte}&indice={indice}&desde={desde}&maximo={maximo}");
        let resposta = chamar_no(&self.contexto, dono, "GET", &alvo, None, ESPERA_DO_FLUXO);
        let (status, corpo) = match resposta {
            Ok((503, corpo)) => Err(fora_do_ar(dono, corpo)),
            Ok(resposta) => Ok(resposta),
            Err(e) => Err(fora_do_ar(dono, e)),
        }
        .inspect_err(|_| {
            self.recuo
                .borrow_mut()
                .insert(dono.to_string(), Instant::now() + RECUO);
        })?;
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
        // A rota limita cada pedido; o leitor pede de novo na volta seguinte. Uma partição de nó fora do ar não tem
        // nada novo agora: o leitor fica na posição dela e segue com as outras.
        match self.fluxo(fonte, indice, desde, maximo.min(10_000)) {
            Ok((entradas, _)) => Ok(entradas),
            Err(e) if e.kind() == io::ErrorKind::NotConnected => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    fn total(&self, fonte: &str, indice: u32) -> io::Result<u64> {
        Ok(self.fluxo(fonte, indice, 0, 0)?.1)
    }

    fn escrever_lote(&mut self, acontecimentos: &[Acontecimento]) -> io::Result<Vec<Decisao>> {
        decidir_nos_donos(&self.contexto, acontecimentos, false).map_err(falha)
    }
}
