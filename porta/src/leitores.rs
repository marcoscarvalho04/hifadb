//! Os leitores que só leem (vizinhança e avisos) e as consultas que dependem deles (travessia, inscrição, espera de
//! avisos), numa thread própria (spec 28). Eles leem o fluxo de todas as partições do ecossistema pela `Malha`: as
//! daqui pelo decisor local, as de outros nós pela rede. Por isso ficam fora da thread do decisor.

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

use nucleo::{
    Achado, Aviso, Avisos, Busca, Inscricao, Resultado, Travessia, Vizinhanca, atravessar,
};

use crate::decisor::{INTERVALO_DOS_LEITORES, Resposta};
use crate::malha::Malha;

/// Partes da vizinhança: fixo, como as partições de uma fonte (ARQUITETURA 6).
const PARTES_DA_VIZINHANCA: u32 = 4;

pub enum Leitura {
    Atravessar(Travessia, Resposta<Resultado>),
    Inscrever(String, Inscricao, Resposta<()>),
    /// Nome, desde, máximo, prazo: responde quando houver aviso ou quando o prazo vencer.
    Avisos(String, u64, usize, Instant, Resposta<Vec<Aviso>>),
    /// Texto, propósito, relação, máximo: os achados e se havia mais (spec 44).
    Buscar(Buscado, Resposta<(Vec<Achado>, bool)>),
    /// O que a vizinhança, os avisos e a busca ainda não leram.
    Atrasos(Resposta<(u64, u64, u64)>),
    /// O decisor sincronizou escritas ou aplicou fluxo: os leitores andam já, sem esperar o intervalo (spec 35).
    Acordar,
    Parar,
}

/// Um pedido de busca: texto, propósito, relação e máximo.
pub struct Buscado {
    pub texto: String,
    pub proposito: String,
    pub relacao: Option<String>,
    pub maximo: usize,
}

/// O que as leituras de uma volta pedem.
#[derive(Default)]
struct Pedidos {
    acordar: bool,
    parar: bool,
}

/// Um pedido de avisos com a conexão aberta: nome, desde, máximo, prazo.
type Espera = (String, u64, usize, Instant, Resposta<Vec<Aviso>>);

pub struct Leitores {
    malha: Malha,
    vizinhanca: Vizinhanca,
    avisos: Avisos,
    busca: Busca,
    esperando: Vec<Espera>,
}

fn texto(e: io::Error) -> String {
    e.to_string()
}

impl Leitores {
    /// Abre a vizinhança e os avisos na posição gravada. Só lê arquivos daqui: nenhuma chamada à rede.
    pub fn abrir(malha: Malha) -> io::Result<Leitores> {
        Ok(Leitores {
            vizinhanca: Vizinhanca::abrir(&malha, PARTES_DA_VIZINHANCA)?,
            avisos: Avisos::abrir(&malha)?,
            busca: Busca::abrir(&malha)?,
            malha,
            esperando: Vec::new(),
        })
    }

    /// Atende as leituras que chegam e, a cada intervalo, faz os leitores andarem. Um erro num leitor (um nó que não
    /// responde) não para a thread: ele tenta na volta seguinte, da posição confirmada.
    pub fn rodar(mut self, leituras: Receiver<Leitura>) {
        let mut ultima_volta: Option<Instant> = None;
        loop {
            let mut chegadas = Vec::new();
            match leituras.recv_timeout(std::time::Duration::from_millis(5)) {
                Ok(leitura) => chegadas.push(leitura),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            chegadas.extend(leituras.try_iter());
            let Pedidos { acordar, parar } = self.atender(chegadas);
            // A volta inteira, a cada intervalo: também para as partições de outros nós, que nenhuma escrita daqui
            // acorda.
            if parar || ultima_volta.is_none_or(|u| u.elapsed() >= INTERVALO_DOS_LEITORES) {
                let _ = self.avisos.processar_pendentes(&self.malha, 10_000);
                let _ = self.vizinhanca.processar_pendentes(&self.malha, 10_000);
                let _ = self.busca.processar_pendentes(&self.malha, 10_000);
                ultima_volta = Some(Instant::now());
            } else if acordar && self.avisos.tem_inscritos() {
                // A escrita acorda só os avisos, e só com alguém inscrito: cada volta de um leitor grava no disco
                // antes de confirmar, e acordar todos a cada lote tira o disco das escritas (spec 35).
                let _ = self.avisos.processar_pendentes(&self.malha, 10_000);
            }
            self.responder_esperas(parar);
            if parar {
                break;
            }
        }
    }

    /// Vários `Acordar` na mesma volta contam como um.
    fn atender(&mut self, chegadas: Vec<Leitura>) -> Pedidos {
        let mut pedidos = Pedidos::default();
        for leitura in chegadas {
            match leitura {
                Leitura::Atravessar(travessia, r) => {
                    let _ = r
                        .send(atravessar(&self.malha, &self.vizinhanca, &travessia).map_err(texto));
                }
                Leitura::Inscrever(nome, inscricao, r) => {
                    let _ = r.send(
                        self.avisos
                            .inscrever(&self.malha, &nome, inscricao)
                            .map_err(texto),
                    );
                }
                Leitura::Avisos(nome, desde, maximo, prazo, r) => {
                    self.esperando.push((nome, desde, maximo, prazo, r));
                }
                Leitura::Buscar(b, r) => {
                    let _ = r.send(Ok(self.busca.buscar(
                        &b.texto,
                        &b.proposito,
                        b.relacao.as_deref(),
                        b.maximo,
                    )));
                }
                Leitura::Atrasos(r) => {
                    let _ = r.send(Ok((
                        self.vizinhanca.atraso(&self.malha),
                        self.avisos.atraso(&self.malha),
                        self.busca.atraso(&self.malha),
                    )));
                }
                Leitura::Acordar => pedidos.acordar = true,
                Leitura::Parar => pedidos.parar = true,
            }
        }
        pedidos
    }

    fn responder_esperas(&mut self, todas: bool) {
        let agora = Instant::now();
        let avisos = &self.avisos;
        self.esperando.retain(|(nome, desde, maximo, prazo, r)| {
            let chegaram = avisos.receber(nome, *desde, *maximo);
            if !chegaram.is_empty() || agora >= *prazo || todas {
                let _ = r.send(Ok(chegaram));
                false
            } else {
                true
            }
        });
    }
}
