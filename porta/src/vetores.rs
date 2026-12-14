//! A thread dos vetores (spec 58): faz o índice de `nucleo::Vetores` andar, chamando o vetorizador, e responde as
//! consultas por sentido. Vetorizar leva segundos; numa thread própria, como os avisos (spec 50), as outras leituras
//! não esperam por isso. O vetorizador é o servidor de vetores da spec 58 ou um que roda dentro do processo de quem
//! embute a porta (spec 65).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nucleo::vetores::TEXTOS_POR_PEDIDO;
use nucleo::{Indexacao, Semelhante, Vetores, Vista};
use serde_json::json;

use crate::decisor::{INTERVALO_DOS_LEITORES, Resposta};
use crate::http::Cliente;
use crate::malha::Malha;

/// Entradas lidas por volta, por partição. As consultas não esperam a volta: são atendidas entre um pedaço de textos e
/// outro.
const ENTRADAS_POR_VOLTA: usize = 2_000;
/// Depois de uma falha do vetorizador, quanto esperar antes de tentar de novo.
const ESPERA_DEPOIS_DE_FALHA: Duration = Duration::from_secs(2);
/// Quanto o servidor de vetores tem para responder um lote.
const PRAZO_DO_SERVIDOR: Duration = Duration::from_secs(120);

pub enum PedidoDeVetores {
    Semelhantes(Consulta, Resposta<Vec<Semelhante>>),
    Parar,
}

/// Até onde o índice gravou, por partição, publicado pela thread dos vetores a cada lote. O atraso é calculado por
/// quem pergunta, contra o total de agora: a thread passa segundos vetorizando um pedaço, e o `/saude` (que todo
/// cliente da memória chama para saber se o servidor está no ar) não pode esperar por ela.
#[derive(Clone, Default)]
pub struct Lidas(Arc<Mutex<BTreeMap<(String, u32), u64>>>);

impl Lidas {
    fn publicar(&self, vetores: &Vetores) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = vetores.lidas();
    }

    /// Quantas entradas do registro o índice ainda não gravou.
    pub fn atraso(&self, eco: &(impl Vista + ?Sized)) -> u64 {
        let lidas = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        eco.particoes_lidas()
            .into_iter()
            .map(|chave| {
                let gravadas = lidas.get(&chave).copied().unwrap_or(0);
                eco.total(&chave.0, chave.1)
                    .map_or(0, |total| total.saturating_sub(gravadas))
            })
            .sum()
    }
}

/// Uma consulta por sentido, com o texto já vetorizado.
pub struct Consulta {
    pub vetor: Vec<f32>,
    pub proposito: String,
    pub especie: Option<String>,
    pub maximo: usize,
}

/// Quem transforma textos em vetores. A consulta e os textos guardados são vetorizados à parte porque há modelos que
/// marcam cada um de um jeito (o e5 usa `query: ` e `passage: `).
pub trait Vetorizador: Send + Sync {
    /// O nome do modelo, gravado no índice: vetores de modelos diferentes não se comparam.
    fn modelo(&self) -> &str;

    /// Um vetor por texto guardado, na mesma ordem.
    fn passagens(&self, textos: &[String]) -> io::Result<Vec<Vec<f32>>>;

    /// O vetor de uma consulta.
    fn consulta(&self, texto: &str) -> io::Result<Vec<f32>>;

    /// Quantos textos vão juntos a `passagens`. Entre um pedaço e outro a thread atende as consultas.
    fn textos_por_pedido(&self) -> usize {
        TEXTOS_POR_PEDIDO
    }
}

/// Um vetorizador que roda dentro do processo de quem embute a porta (spec 65), e as relações que ganham vetor.
#[derive(Clone)]
pub struct VetorizadorEmbutido {
    pub vetorizador: Arc<dyn Vetorizador>,
    /// Só estas relações de texto ganham vetor. Sem elas, todas as não pessoais (spec 58).
    pub relacoes: Option<BTreeSet<String>>,
}

impl VetorizadorEmbutido {
    pub(crate) fn indexacao(&self) -> Indexacao {
        Indexacao {
            modelo: self.vetorizador.modelo().to_string(),
            relacoes: self.relacoes.clone(),
        }
    }
}

/// O servidor de vetores: transforma textos em vetores, e mais nada.
#[derive(Clone)]
pub struct Servidor {
    endereco: String,
    /// O índice não sabe o nome do modelo do servidor sem perguntar a ele, e abrir o índice não fala com a rede: o
    /// endereço faz as vezes do modelo.
    modelo: String,
    cliente: Arc<Cliente>,
}

impl Servidor {
    pub fn novo(endereco: String) -> Servidor {
        Servidor {
            modelo: format!("servidor de vetores em {endereco}"),
            endereco,
            cliente: Arc::new(Cliente::novo()),
        }
    }

    /// O servidor de vetores como o vetorizador da porta, para todas as relações de texto não pessoais.
    pub fn embutido(self) -> VetorizadorEmbutido {
        VetorizadorEmbutido {
            vetorizador: Arc::new(self),
            relacoes: None,
        }
    }

    /// Um vetor por texto, na mesma ordem.
    fn vetorizar(&self, textos: &[String]) -> io::Result<Vec<Vec<f32>>> {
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

/// O servidor da spec 58 não marca a consulta: ela e os textos guardados vão do mesmo jeito.
impl Vetorizador for Servidor {
    fn modelo(&self) -> &str {
        &self.modelo
    }

    fn passagens(&self, textos: &[String]) -> io::Result<Vec<Vec<f32>>> {
        self.vetorizar(textos)
    }

    fn consulta(&self, texto: &str) -> io::Result<Vec<f32>> {
        self.vetorizar(&[texto.to_string()])?
            .pop()
            .ok_or_else(|| io::Error::other("o servidor de vetores não devolveu o vetor"))
    }
}

pub struct LeitorDeVetores {
    malha: Malha,
    vetores: Vetores,
    vetorizador: Arc<dyn Vetorizador>,
    lidas: Lidas,
}

impl LeitorDeVetores {
    /// Abre o índice na posição gravada, ou o refaz se ele é de outro modelo. Só lê arquivos daqui: o vetorizador é
    /// chamado na primeira volta.
    pub fn abrir(
        malha: Malha,
        embutido: &VetorizadorEmbutido,
        lidas: Lidas,
    ) -> io::Result<LeitorDeVetores> {
        let vetores = Vetores::abrir(&malha, &embutido.indexacao())?;
        lidas.publicar(&vetores);
        Ok(LeitorDeVetores {
            vetores,
            malha,
            vetorizador: Arc::clone(&embutido.vetorizador),
            lidas,
        })
    }

    /// Atende as consultas e anda. Com o fluxo atrasado, anda volta após volta; dentro de uma volta, as consultas são
    /// atendidas entre um pedaço de textos e outro. Com o vetorizador falhando, tenta de novo depois de uma espera,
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
        for pedaco in lote
            .textos
            .chunks(self.vetorizador.textos_por_pedido().max(1))
        {
            if self.atender(pedidos.try_iter().collect()) {
                self.vetores.desfazer();
                return Ok(None);
            }
            match self.vetorizador.passagens(pedaco) {
                Ok(recebidos) => vetores.extend(recebidos),
                Err(e) => {
                    self.vetores.desfazer();
                    return Err(e);
                }
            }
        }
        match self.vetores.concluir(lote, vetores) {
            Ok(lidas) => {
                self.lidas.publicar(&self.vetores);
                Ok(Some(lidas))
            }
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
                PedidoDeVetores::Parar => parar = true,
            }
        }
        parar
    }
}
