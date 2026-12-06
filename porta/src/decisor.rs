//! A thread dona do ecossistema: o único decisor (ARQUITETURA 3). As conexões mandam ordens por canal; a cada volta,
//! todas as escritas que chegaram viram um só `escrever_lote`, e cada chamador recebe a própria decisão depois do
//! sync. Entre as voltas, os leitores do fluxo andam sozinhos.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nucleo::{
    Acontecimento, Aviso, Avisos, Cartorio, Decisao, Dominio, Ecossistema, Encaminhador, Entrada,
    Inscricao, Opcoes, Resultado, Travessia, Valor, Vizinhanca, atravessar,
};

/// Partes da vizinhança: fixo, como as partições de uma fonte (ARQUITETURA 6).
const PARTES_DA_VIZINHANCA: u32 = 4;
/// De quanto em quanto tempo os leitores andam, mesmo com escritas chegando sem parar.
const INTERVALO_DOS_LEITORES: Duration = Duration::from_millis(50);

pub type Resposta<T> = Sender<Result<T, String>>;

pub enum Ordem {
    Escrever(Vec<Acontecimento>, Resposta<Vec<Decisao>>),
    Ler(String, String, Resposta<Option<Valor>>),
    PorQue(String, String, Resposta<Option<Entrada>>),
    Atravessar(Travessia, Resposta<Resultado>),
    Inscrever(String, Inscricao, Resposta<()>),
    /// Nome, desde, máximo, prazo: responde quando houver aviso ou quando o prazo vencer.
    Avisos(String, u64, usize, Instant, Resposta<Vec<Aviso>>),
    Saude(Resposta<serde_json::Value>),
    Parar,
}

/// Um pedido de avisos com a conexão aberta: nome, desde, máximo, prazo.
type Espera = (String, u64, usize, Instant, Resposta<Vec<Aviso>>);

pub struct Abertura {
    pub diretorio: PathBuf,
    pub dominio: Dominio,
    pub particoes: BTreeMap<String, u32>,
}

struct Decisor {
    eco: Ecossistema,
    vizinhanca: Vizinhanca,
    avisos: Avisos,
    encaminhador: Encaminhador,
    cartorio: Option<Cartorio>,
    esperando: Vec<Espera>,
}

fn texto(e: io::Error) -> String {
    e.to_string()
}

fn relogio() -> Box<dyn FnMut() -> i64> {
    Box::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    })
}

/// Abre o ecossistema e os leitores dentro da thread que será a dona deles, e responde em `pronto` se abriu.
pub fn rodar(abertura: Abertura, ordens: Receiver<Ordem>, pronto: Sender<Result<(), String>>) {
    let decisor = (|| -> io::Result<Decisor> {
        let tem_acordos = !abertura.dominio.acordos.is_empty();
        let eco = Ecossistema::abrir(
            &abertura.diretorio,
            abertura.dominio,
            abertura.particoes,
            relogio(),
            Opcoes::default(),
        )?;
        let cartorio =
            if tem_acordos && eco.particoes_da_fonte(nucleo::dominio::FONTE_DO_CARTORIO) > 0 {
                Some(Cartorio::abrir(&eco)?)
            } else {
                None
            };
        Ok(Decisor {
            vizinhanca: Vizinhanca::abrir(&eco, PARTES_DA_VIZINHANCA)?,
            avisos: Avisos::abrir(&eco)?,
            encaminhador: Encaminhador::abrir(&eco)?,
            cartorio,
            eco,
            esperando: Vec::new(),
        })
    })();
    let mut decisor = match decisor {
        Ok(d) => {
            let _ = pronto.send(Ok(()));
            d
        }
        Err(e) => {
            let _ = pronto.send(Err(texto(e)));
            return;
        }
    };
    let mut ultima_volta = Instant::now();
    loop {
        let mut chegadas = Vec::new();
        match ordens.recv_timeout(Duration::from_millis(5)) {
            Ok(ordem) => chegadas.push(ordem),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        chegadas.extend(ordens.try_iter());
        let parar = decisor.atender(chegadas);
        if parar || ultima_volta.elapsed() >= INTERVALO_DOS_LEITORES {
            decisor.andar_leitores();
            ultima_volta = Instant::now();
        }
        decisor.responder_esperas(parar);
        if parar {
            break;
        }
    }
}

impl Decisor {
    /// Escritas primeiro, todas num lote; depois o resto, na ordem de chegada. Devolve se pediram para parar.
    fn atender(&mut self, chegadas: Vec<Ordem>) -> bool {
        let mut escritas = Vec::new();
        let mut outras = Vec::new();
        for ordem in chegadas {
            match ordem {
                Ordem::Escrever(lote, resposta) => escritas.push((lote, resposta)),
                outra => outras.push(outra),
            }
        }
        if !escritas.is_empty() {
            let lote: Vec<Acontecimento> = escritas
                .iter()
                .flat_map(|(l, _)| l.iter().cloned())
                .collect();
            match self.eco.escrever_lote(&lote) {
                Ok(decisoes) => {
                    let mut decisoes = decisoes.into_iter();
                    for (l, resposta) in escritas {
                        let _ = resposta.send(Ok(decisoes.by_ref().take(l.len()).collect()));
                    }
                }
                Err(e) => {
                    let e = texto(e);
                    for (_, resposta) in escritas {
                        let _ = resposta.send(Err(e.clone()));
                    }
                }
            }
        }
        let mut parar = false;
        for ordem in outras {
            match ordem {
                Ordem::Escrever(..) => unreachable!(),
                Ordem::Ler(entidade, relacao, r) => {
                    let _ = r.send(Ok(self.eco.ler(&entidade, &relacao)));
                }
                Ordem::PorQue(entidade, relacao, r) => {
                    let _ = r.send(self.eco.por_que(&entidade, &relacao).map_err(texto));
                }
                Ordem::Atravessar(travessia, r) => {
                    let _ =
                        r.send(atravessar(&self.eco, &self.vizinhanca, &travessia).map_err(texto));
                }
                Ordem::Inscrever(nome, inscricao, r) => {
                    let _ = r.send(
                        self.avisos
                            .inscrever(&self.eco, &nome, inscricao)
                            .map_err(texto),
                    );
                }
                Ordem::Avisos(nome, desde, maximo, prazo, r) => {
                    self.esperando.push((nome, desde, maximo, prazo, r))
                }
                Ordem::Saude(r) => {
                    let _ = r.send(Ok(self.saude()));
                }
                Ordem::Parar => parar = true,
            }
        }
        parar
    }

    /// Prazos, compromissos, acordos, vizinhança e avisos. Um erro num leitor não para a porta: ele tenta na volta
    /// seguinte, da posição confirmada.
    fn andar_leitores(&mut self) {
        let _ = self.eco.processar_prazos();
        let _ = self.encaminhador.processar_pendentes(&mut self.eco, 10_000);
        if let Some(cartorio) = &mut self.cartorio {
            let _ = cartorio.processar_pendentes(&mut self.eco, 10_000);
        }
        let _ = self.vizinhanca.processar_pendentes(&self.eco, 10_000);
        let _ = self.avisos.processar_pendentes(&self.eco, 10_000);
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

    fn saude(&self) -> serde_json::Value {
        let particoes: Vec<serde_json::Value> = self
            .eco
            .particoes()
            .map(|p| {
                serde_json::json!({"fonte": p.fonte, "indice": p.indice, "entradas": p.total(),
                                        "sincronizacoes": p.sincronizacoes()})
            })
            .collect();
        serde_json::json!({
            "particoes": particoes,
            "atraso": {
                "vizinhanca": self.vizinhanca.atraso(&self.eco),
                "avisos": self.avisos.atraso(&self.eco),
                "encaminhador": self.encaminhador.atraso(&self.eco),
            }
        })
    }
}
