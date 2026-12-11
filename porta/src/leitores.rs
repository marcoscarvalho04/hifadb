//! Os leitores que só leem (vizinhança, busca e colunar) e as consultas que dependem deles (travessia, busca,
//! agregado), numa thread própria (spec 28); os avisos têm a deles (spec 50). Eles leem o fluxo de todas as partições do ecossistema pela `Malha`: as
//! daqui pelo decisor local, as de outros nós pela rede. Por isso ficam fora da thread do decisor.

use std::collections::BTreeMap;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use nucleo::{
    Achado, Busca, Colunar, PorEntidade, Ranking, Resultado, Travessia, Vista, Vizinhanca,
    atravessar,
};

use crate::decisor::{INTERVALO_DOS_LEITORES, Resposta};
use crate::malha::Malha;

/// Partes da vizinhança: fixo, como as partições de uma fonte (ARQUITETURA 6).
const PARTES_DA_VIZINHANCA: u32 = 4;

pub enum Leitura {
    Atravessar(Travessia, Resposta<Resultado>),
    /// Texto, propósito, relação, máximo: os achados e se havia mais (spec 44).
    Buscar(Buscado, Resposta<(Vec<Achado>, bool)>),
    /// O agregado por entidade de uma relação, da projeção colunar (spec 46).
    Agregar(PorEntidade, Resposta<Ranking>),
    /// O que a vizinhança, a busca e a colunar ainda não leram.
    Atrasos(Resposta<Atrasos>),
    /// Propósito: quantas entidades de cada espécie ele alcança (spec 56).
    Especies(String, Resposta<BTreeMap<String, u64>>),
    /// As entidades de uma espécie, com as ligações de cada uma, e a próxima página (spec 56).
    Entidades(PedidoDeEntidades, Resposta<PaginaDeEntidades>),
    Parar,
}

/// Uma página de entidades: (identificador, ligações), e a última delas se há mais.
pub type PaginaDeEntidades = (Vec<(String, u64)>, Option<String>);

/// O que cada leitor ainda não leu.
pub struct Atrasos {
    pub vizinhanca: u64,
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

/// Uma página de entidades de uma espécie.
pub struct PedidoDeEntidades {
    pub especie: String,
    pub proposito: String,
    pub depois: Option<String>,
    pub maximo: usize,
}

pub struct Leitores {
    malha: Malha,
    vizinhanca: Vizinhanca,
    busca: Busca,
    colunar: Colunar,
}

fn texto(e: io::Error) -> String {
    e.to_string()
}

impl Leitores {
    /// Abre a vizinhança, a busca e a colunar na posição gravada. Só lê arquivos daqui: nenhuma chamada à rede.
    pub fn abrir(malha: Malha) -> io::Result<Leitores> {
        Ok(Leitores {
            vizinhanca: Vizinhanca::abrir(&malha, PARTES_DA_VIZINHANCA)?,
            busca: Busca::abrir(&malha)?,
            colunar: Colunar::abrir(&malha)?,
            malha,
        })
    }

    /// Atende as leituras que chegam e, a cada intervalo, faz os leitores andarem. Um erro num leitor (um nó que não
    /// responde) não para a thread: ele tenta na volta seguinte, da posição confirmada.
    pub fn rodar(mut self, leituras: Receiver<Leitura>) {
        let mut ultima_volta: Option<Instant> = None;
        loop {
            let espera = ultima_volta.map_or(Duration::ZERO, |u| {
                INTERVALO_DOS_LEITORES.saturating_sub(u.elapsed())
            });
            let mut chegadas = Vec::new();
            match leituras.recv_timeout(espera) {
                Ok(leitura) => chegadas.push(leitura),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            chegadas.extend(leituras.try_iter());
            let mut parar = self.atender(chegadas);
            // A volta inteira, a cada intervalo: também para as partições de outros nós. Entre um leitor e o seguinte,
            // as leituras que chegaram são atendidas: cada leitor grava no disco, e uma consulta não espera a volta
            // inteira, só o passo em curso.
            if parar || ultima_volta.is_none_or(|u| u.elapsed() >= INTERVALO_DOS_LEITORES) {
                for passo in 0..3 {
                    let _ = match passo {
                        0 => self.vizinhanca.processar_pendentes(&self.malha, 10_000),
                        1 => self.busca.processar_pendentes(&self.malha, 10_000),
                        _ => self.colunar.processar_pendentes(&self.malha, 10_000),
                    };
                    parar |= self.atender(leituras.try_iter().collect());
                }
                ultima_volta = Some(Instant::now());
            }
            if parar {
                break;
            }
        }
    }

    /// Responde as leituras; devolve se uma delas pediu para parar.
    fn atender(&mut self, chegadas: Vec<Leitura>) -> bool {
        let mut parar = false;
        for leitura in chegadas {
            match leitura {
                Leitura::Atravessar(travessia, r) => {
                    let _ = r
                        .send(atravessar(&self.malha, &self.vizinhanca, &travessia).map_err(texto));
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
                Leitura::Especies(proposito, r) => {
                    let alcancadas = self.malha.dominio().propositos.get(&proposito);
                    let _ = r.send(Ok(self.vizinhanca.especies(alcancadas)));
                }
                Leitura::Entidades(p, r) => {
                    let alcancadas = self.malha.dominio().propositos.get(&p.proposito);
                    let _ = r.send(Ok(self.vizinhanca.entidades(
                        &p.especie,
                        alcancadas,
                        p.depois.as_deref(),
                        p.maximo,
                    )));
                }
                Leitura::Atrasos(r) => {
                    let _ = r.send(Ok(Atrasos {
                        vizinhanca: self.vizinhanca.atraso(&self.malha),
                        busca: self.busca.atraso(&self.malha),
                        colunar: self.colunar.atraso(&self.malha),
                    }));
                }
                Leitura::Parar => parar = true,
            }
        }
        parar
    }
}
