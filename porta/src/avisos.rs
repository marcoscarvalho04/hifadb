//! O leitor de avisos numa thread só dele (spec 50). Ele é acordado a cada escrita e responde a quem espera avisos;
//! os outros leitores gravam a posição no disco, e uma gravação lenta deles não atrasa o aviso.

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use nucleo::{Aviso, Avisos, Inscricao};

use crate::decisor::{INTERVALO_DOS_LEITORES, Resposta};
use crate::malha::Malha;

pub enum PedidoDeAvisos {
    Inscrever(String, Inscricao, Resposta<()>),
    /// Nome, desde, máximo, prazo: responde quando houver aviso ou quando o prazo vencer.
    Esperar(String, u64, usize, Instant, Resposta<Vec<Aviso>>),
    /// O que o leitor ainda não leu.
    Atraso(Resposta<u64>),
    /// O decisor sincronizou escritas ou aplicou fluxo: o leitor anda já (spec 35).
    Acordar,
    Parar,
}

/// Um pedido de avisos com a conexão aberta: nome, desde, máximo, prazo.
type Espera = (String, u64, usize, Instant, Resposta<Vec<Aviso>>);

pub struct LeitorDeAvisos {
    malha: Malha,
    avisos: Avisos,
    esperando: Vec<Espera>,
}

impl LeitorDeAvisos {
    /// Abre os avisos na posição gravada. Só lê arquivos daqui: nenhuma chamada à rede.
    pub fn abrir(malha: Malha) -> io::Result<LeitorDeAvisos> {
        Ok(LeitorDeAvisos {
            avisos: Avisos::abrir(&malha)?,
            malha,
            esperando: Vec::new(),
        })
    }

    /// Atende os pedidos e anda: a cada intervalo, para as partições de outros nós, e já, quando uma escrita daqui
    /// acorda e há inscritos. Um erro (um nó que não responde) não para a thread.
    pub fn rodar(mut self, pedidos: Receiver<PedidoDeAvisos>) {
        let mut ultima_volta: Option<Instant> = None;
        loop {
            let mut chegadas = Vec::new();
            match pedidos.recv_timeout(Duration::from_millis(5)) {
                Ok(pedido) => chegadas.push(pedido),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            chegadas.extend(pedidos.try_iter());
            let (mut acordar, mut parar) = (false, false);
            for pedido in chegadas {
                match pedido {
                    PedidoDeAvisos::Inscrever(nome, inscricao, r) => {
                        let _ = r.send(
                            self.avisos
                                .inscrever(&self.malha, &nome, inscricao)
                                .map_err(|e| e.to_string()),
                        );
                    }
                    PedidoDeAvisos::Esperar(nome, desde, maximo, prazo, r) => {
                        self.esperando.push((nome, desde, maximo, prazo, r));
                    }
                    PedidoDeAvisos::Atraso(r) => {
                        let _ = r.send(Ok(self.avisos.atraso(&self.malha)));
                    }
                    PedidoDeAvisos::Acordar => acordar = true,
                    PedidoDeAvisos::Parar => parar = true,
                }
            }
            // Na volta, a posição vai ao disco; acordado por uma escrita, só os avisos: a posição fica para a volta,
            // e o aviso não espera mais uma sincronização (spec 50).
            if parar || ultima_volta.is_none_or(|u| u.elapsed() >= INTERVALO_DOS_LEITORES) {
                let _ = self.avisos.processar_pendentes(&self.malha, 10_000);
                ultima_volta = Some(Instant::now());
            } else if acordar && self.avisos.tem_inscritos() {
                let _ = self.avisos.andar(&self.malha, 10_000);
            }
            self.responder_esperas(parar);
            if parar {
                break;
            }
        }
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
