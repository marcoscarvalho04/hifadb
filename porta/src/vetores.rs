//! A thread dos vetores (spec 58): faz o índice de `nucleo::Vetores` andar, chamando o servidor de vetores, e responde
//! as consultas por sentido. Vetorizar leva segundos; numa thread própria, como os avisos (spec 50), as outras leituras
//! não esperam por isso.

use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use nucleo::vetores::TEXTOS_POR_PEDIDO;
use nucleo::{Semelhante, Vetores};
use serde_json::json;

use crate::decisor::{INTERVALO_DOS_LEITORES, Resposta};
use crate::http::Cliente;
use crate::malha::Malha;

/// Entradas lidas por volta, por partição. As consultas não esperam a volta: são atendidas entre um pedaço de textos e
/// outro.
const ENTRADAS_POR_VOLTA: usize = 2_000;
/// Depois de uma falha do servidor de vetores, quanto esperar antes de tentar de novo.
const ESPERA_DEPOIS_DE_FALHA: Duration = Duration::from_secs(2);
/// Quanto o servidor de vetores tem para responder um lote.
const PRAZO_DO_SERVIDOR: Duration = Duration::from_secs(120);

pub enum PedidoDeVetores {
    Semelhantes(Consulta, Resposta<Vec<Semelhante>>),
    /// O que o índice ainda não leu.
    Atraso(Resposta<u64>),
    Parar,
}

/// Uma consulta por sentido, com o texto já vetorizado.
pub struct Consulta {
    pub vetor: Vec<f32>,
    pub proposito: String,
    pub especie: Option<String>,
    pub maximo: usize,
}

/// O servidor de vetores: transforma textos em vetores, e mais nada.
#[derive(Clone)]
pub struct Servidor {
    endereco: String,
    cliente: Arc<Cliente>,
}

impl Servidor {
    pub fn novo(endereco: String) -> Servidor {
        Servidor {
            endereco,
            cliente: Arc::new(Cliente::novo()),
        }
    }

    /// Um vetor por texto, na mesma ordem.
    pub fn vetorizar(&self, textos: &[String]) -> io::Result<Vec<Vec<f32>>> {
        let corpo = serde_json::to_vec(&json!({ "textos": textos })).map_err(io::Error::other)?;
        let (status, resposta) = self.cliente.chamar(
            &self.endereco,
            "POST",
            "/vetores",
            "",
            Some(&corpo),
            PRAZO_DO_SERVIDOR,
        )?;
        if status != 200 {
            return Err(io::Error::other(format!(
                "o servidor de vetores respondeu {status}: {resposta}"
            )));
        }
        serde_json::from_value(resposta["vetores"].clone()).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("resposta do servidor de vetores sem vetores: {e}"),
            )
        })
    }
}

pub struct LeitorDeVetores {
    malha: Malha,
    vetores: Vetores,
    servidor: Servidor,
}

impl LeitorDeVetores {
    /// Abre o índice na posição gravada. Só lê arquivos daqui: o servidor de vetores é chamado na primeira volta.
    pub fn abrir(malha: Malha, servidor: Servidor) -> io::Result<LeitorDeVetores> {
        Ok(LeitorDeVetores {
            vetores: Vetores::abrir(&malha)?,
            malha,
            servidor,
        })
    }

    /// Atende as consultas e anda. Com o fluxo atrasado, anda volta após volta; dentro de uma volta, as consultas são
    /// atendidas entre um pedaço de textos e outro. Com o servidor fora do ar, tenta de novo depois de uma espera,
    /// sem confirmar posição.
    pub fn rodar(mut self, pedidos: Receiver<PedidoDeVetores>) {
        let mut proxima_volta = Instant::now();
        loop {
            let espera = proxima_volta.saturating_duration_since(Instant::now());
            let mut chegadas = Vec::new();
            match pedidos.recv_timeout(espera) {
                Ok(pedido) => chegadas.push(pedido),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            chegadas.extend(pedidos.try_iter());
            if self.atender(chegadas) {
                break;
            }
            if Instant::now() < proxima_volta {
                continue;
            }
            proxima_volta = match self.volta(&pedidos) {
                Ok(None) => break,
                // Leu muito: há mais, e a próxima volta é já.
                Ok(Some(lidas)) if lidas as usize >= ENTRADAS_POR_VOLTA => Instant::now(),
                Ok(Some(_)) => Instant::now() + INTERVALO_DOS_LEITORES,
                Err(e) => {
                    eprintln!("vetores: {e}");
                    Instant::now() + ESPERA_DEPOIS_DE_FALHA
                }
            };
        }
    }

    /// Uma volta: lê o fluxo, vetoriza os textos novos em pedaços e grava. `None`: pediram para parar no meio.
    fn volta(&mut self, pedidos: &Receiver<PedidoDeVetores>) -> io::Result<Option<u64>> {
        let lote = match self.vetores.preparar(&self.malha, ENTRADAS_POR_VOLTA) {
            Ok(lote) => lote,
            Err(e) => {
                self.vetores.desfazer();
                return Err(e);
            }
        };
        let mut vetores = Vec::with_capacity(lote.textos.len());
        for pedaco in lote.textos.chunks(TEXTOS_POR_PEDIDO) {
            if self.atender(pedidos.try_iter().collect()) {
                self.vetores.desfazer();
                return Ok(None);
            }
            match self.servidor.vetorizar(pedaco) {
                Ok(recebidos) => vetores.extend(recebidos),
                Err(e) => {
                    self.vetores.desfazer();
                    return Err(e);
                }
            }
        }
        match self.vetores.concluir(lote, vetores) {
            Ok(lidas) => Ok(Some(lidas)),
            Err(e) => {
                self.vetores.desfazer();
                Err(e)
            }
        }
    }

    /// Responde os pedidos; devolve se um deles pediu para parar.
    fn atender(&mut self, chegadas: Vec<PedidoDeVetores>) -> bool {
        let mut parar = false;
        for pedido in chegadas {
            match pedido {
                PedidoDeVetores::Semelhantes(c, r) => {
                    let _ = r.send(
                        self.vetores
                            .semelhantes(&c.vetor, &c.proposito, c.especie.as_deref(), c.maximo)
                            .map_err(|e| e.to_string()),
                    );
                }
                PedidoDeVetores::Atraso(r) => {
                    let _ = r.send(Ok(self.vetores.atraso(&self.malha)));
                }
                PedidoDeVetores::Parar => parar = true,
            }
        }
        parar
    }
}
