//! Os leitores que só leem (vizinhança e avisos) e as consultas que dependem deles (travessia, inscrição, espera de
//! avisos), numa thread própria (spec 28). Eles leem o fluxo de todas as partições do ecossistema pela `Malha`: as
//! daqui pelo decisor local, as de outros nós pela rede. Por isso ficam fora da thread do decisor.

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

use nucleo::{
    Achado, Aviso, Avisos, Busca, Colunar, Inscricao, PorEntidade, Ranking, Resultado, Travessia,
    Vista, Vizinhanca, atravessar,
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
    /// O agregado por entidade de uma relação, da projeção colunar (spec 46).
    Agregar(PorEntidade, Resposta<Ranking>),
    /// O que a vizinhança, os avisos, a busca e a colunar ainda não leram.
    Atrasos(Resposta<Atrasos>),
    /// O decisor sincronizou escritas ou aplicou fluxo: os leitores andam já, sem esperar o intervalo (spec 35).
    Acordar,
    Parar,
}

/// O que cada leitor ainda não leu.
pub struct Atrasos {
    pub vizinhanca: u64,
    pub avisos: u64,
    pub busca: u64,
    pub colunar: u64,
}

/// Um pedido de busca: texto, propósito, relação e máximo.
pub struct Buscado {
    pub texto: String,
    pub proposito: String,
    pub relacao: Option<String>,
    pub maximo: usize,
    /// Só entidades que aparecem num acontecimento junto desta (spec 48).
    pub com: Option<String>,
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
    colunar: Colunar,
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
            colunar: Colunar::abrir(&malha)?,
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
            let Pedidos { acordar, mut parar } = self.atender(chegadas);
            // A volta inteira, a cada intervalo: também para as partições de outros nós, que nenhuma escrita daqui
            // acorda. Entre um leitor e o seguinte, as leituras que chegaram são atendidas: cada leitor grava no
            // disco, e uma consulta não espera a volta inteira, só o passo em curso.
            if parar || ultima_volta.is_none_or(|u| u.elapsed() >= INTERVALO_DOS_LEITORES) {
                for passo in 0..4 {
                    let _ = match passo {
                        0 => self.avisos.processar_pendentes(&self.malha, 10_000),
                        1 => self.vizinhanca.processar_pendentes(&self.malha, 10_000),
                        2 => self.busca.processar_pendentes(&self.malha, 10_000),
                        _ => self.colunar.processar_pendentes(&self.malha, 10_000),
                    };
                    let no_meio = self.atender(leituras.try_iter().collect());
                    parar |= no_meio.parar;
                    if no_meio.acordar && self.avisos.tem_inscritos() {
                        let _ = self.avisos.processar_pendentes(&self.malha, 10_000);
                    }
                    self.responder_esperas(false);
                }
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
                    let resposta = match &b.com {
                        None => self.busca.buscar(
                            &b.texto,
                            &b.proposito,
                            b.relacao.as_deref(),
                            b.maximo,
                        ),
                        Some(com) => {
                            let alcancadas = self.malha.dominio().propositos.get(&b.proposito);
                            let aceita = self.vizinhanca.junto_de(com, alcancadas);
                            self.busca.buscar_onde(
                                &b.texto,
                                &b.proposito,
                                b.relacao.as_deref(),
                                b.maximo,
                                &aceita,
                            )
                        }
                    };
                    let _ = r.send(Ok(resposta));
                }
                Leitura::Agregar(pedido, r) => {
                    let _ = r.send(self.colunar.por_entidade(&pedido).map_err(texto));
                }
                Leitura::Atrasos(r) => {
                    let _ = r.send(Ok(Atrasos {
                        vizinhanca: self.vizinhanca.atraso(&self.malha),
                        avisos: self.avisos.atraso(&self.malha),
                        busca: self.busca.atraso(&self.malha),
                        colunar: self.colunar.atraso(&self.malha),
                    }));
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
