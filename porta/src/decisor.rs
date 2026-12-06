//! A thread dona do ecossistema: o único decisor (ARQUITETURA 3). As conexões mandam ordens por canal; a cada volta,
//! todas as escritas que chegaram viram um só `escrever_lote`, e cada chamador recebe a própria decisão depois do
//! sync. Entre as voltas, os leitores do fluxo andam sozinhos.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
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
/// O mais que a resposta de uma escrita espera a réplica (spec 23).
const ESPERA_DA_REPLICACAO: Duration = Duration::from_secs(5);
/// Começo dos erros que a porta devolve como 503: o decisor não pode decidir ou responder agora.
pub const INDISPONIVEL: &str = "indisponivel: ";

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
    /// Fonte, índice, desde, máximo: o fluxo de uma partição para a réplica. `desde` é o que ela já tem.
    Fluxo(String, u32, u64, usize, Resposta<Vec<Entrada>>),
    /// Entradas puxadas do decisor de origem, para a réplica aplicar.
    Replicar(Vec<Entrada>, Resposta<u64>),
    /// (fonte, índice, total) de cada partição.
    Totais(Resposta<Vec<(String, u32, u64)>>),
    /// Entidade, relação, id, prazo: lê quando a partição tiver aquela posição; no prazo, devolve a posição atual.
    LerAte(
        String,
        String,
        String,
        Instant,
        Resposta<Result<Option<Valor>, u64>>,
    ),
    Parar,
}

/// Se este processo decide agora, e até quando (ms): o arrendamento manda (spec 23).
#[derive(Clone)]
pub struct Papel {
    pub decidindo: Arc<AtomicBool>,
    pub pode_decidir_ate: Arc<AtomicI64>,
    pub replicas_exigidas: usize,
}

/// (fonte, índice, posição) de um id `<fonte>/p<i>/<posição>`.
pub fn posicao(id: &str) -> Option<(String, u32, u64)> {
    let (fonte, resto) = id.split_once("/p")?;
    let (indice, posicao) = resto.split_once('/')?;
    Some((
        fonte.to_string(),
        indice.parse().ok()?,
        posicao.parse().ok()?,
    ))
}

/// Uma escrita decidida que espera a réplica: posições necessárias, prazo, resposta, decisões.
type EscritaEsperando = (
    Vec<(String, u32, u64)>,
    Instant,
    Resposta<Vec<Decisao>>,
    Vec<Decisao>,
);
type LeituraEsperando = (
    String,
    String,
    (String, u32, u64),
    Instant,
    Resposta<Result<Option<Valor>, u64>>,
);

/// Um pedido de avisos com a conexão aberta: nome, desde, máximo, prazo.
type Espera = (String, u64, usize, Instant, Resposta<Vec<Aviso>>);

pub struct Abertura {
    pub diretorio: PathBuf,
    pub dominio: Dominio,
    pub particoes: BTreeMap<String, u32>,
    /// As partições que este nó decide; as outras são de outros nós (spec 25).
    pub locais: BTreeSet<(String, u32)>,
    pub papel: Papel,
}

struct Decisor {
    eco: Ecossistema,
    vizinhanca: Vizinhanca,
    avisos: Avisos,
    encaminhador: Encaminhador,
    cartorio: Option<Cartorio>,
    esperando: Vec<Espera>,
    papel: Papel,
    /// Até onde a réplica já tem, por partição: o `desde` do último pedido de fluxo dela.
    replicado: BTreeMap<(String, u32), u64>,
    escritas_esperando: Vec<EscritaEsperando>,
    leituras_esperando: Vec<LeituraEsperando>,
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
        let papel = abertura.papel.clone();
        let eco = Ecossistema::abrir_parte(
            &abertura.diretorio,
            abertura.dominio,
            abertura.particoes,
            &abertura.locais,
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
            papel,
            replicado: BTreeMap::new(),
            escritas_esperando: Vec::new(),
            leituras_esperando: Vec::new(),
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
        let mut escritas: Vec<(Vec<Acontecimento>, Resposta<Vec<Decisao>>)> = Vec::new();
        let mut outras = Vec::new();
        for ordem in chegadas {
            match ordem {
                Ordem::Escrever(lote, resposta) => escritas.push((lote, resposta)),
                outra => outras.push(outra),
            }
        }
        if !escritas.is_empty() && !self.pode_decidir() {
            for (_, resposta) in escritas.drain(..) {
                let _ = resposta.send(Err(format!(
                    "{INDISPONIVEL}este processo não tem o arrendamento de decisor"
                )));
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
                        let suas: Vec<Decisao> = decisoes.by_ref().take(l.len()).collect();
                        self.responder_escrita(suas, resposta);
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
                Ordem::Fluxo(fonte, indice, desde, maximo, r) => {
                    let _ = r.send(self.fluxo(fonte, indice, desde, maximo));
                }
                Ordem::Replicar(entradas, r) => {
                    let _ = r.send(self.eco.replicar(&entradas).map_err(texto));
                }
                Ordem::Totais(r) => {
                    let totais = self
                        .eco
                        .particoes()
                        .map(|p| (p.fonte.clone(), p.indice, p.total()))
                        .collect();
                    let _ = r.send(Ok(totais));
                }
                Ordem::LerAte(entidade, relacao, id, prazo, r) => match posicao(&id) {
                    Some(alvo) if self.eco.tem_particao(&alvo.0, alvo.1) => {
                        self.leituras_esperando
                            .push((entidade, relacao, alvo, prazo, r));
                    }
                    // A escrita é de uma partição de outro nó: ela não mudou o estado desta entidade, que é daqui.
                    Some(alvo) if alvo.1 < self.eco.particoes_da_fonte(&alvo.0) => {
                        let _ = r.send(Ok(Ok(self.eco.ler(&entidade, &relacao))));
                    }
                    _ => {
                        let _ = r.send(Err(format!("id sem partição conhecida: {id}")));
                    }
                },
                Ordem::Parar => parar = true,
            }
        }
        parar
    }

    /// Prazos, compromissos, acordos, vizinhança e avisos. Um erro num leitor não para a porta: ele tenta na volta
    /// seguinte, da posição confirmada.
    fn andar_leitores(&mut self) {
        // Prazos, compromissos e acordos escrevem: numa réplica, só o decisor de origem os faz andar.
        if self.pode_decidir() {
            let _ = self.eco.processar_prazos();
            let _ = self.encaminhador.processar_pendentes(&mut self.eco, 10_000);
            if let Some(cartorio) = &mut self.cartorio {
                let _ = cartorio.processar_pendentes(&mut self.eco, 10_000);
            }
        }
        let _ = self.vizinhanca.processar_pendentes(&self.eco, 10_000);
        let _ = self.avisos.processar_pendentes(&self.eco, 10_000);
    }

    fn pode_decidir(&self) -> bool {
        self.papel.decidindo.load(Ordering::SeqCst)
            && crate::arrendamento::agora_ms() < self.papel.pode_decidir_ate.load(Ordering::SeqCst)
    }

    /// As posições aceitas que a réplica ainda não tem.
    fn faltando(&self, decisoes: &[Decisao]) -> Vec<(String, u32, u64)> {
        if self.papel.replicas_exigidas == 0 {
            return Vec::new();
        }
        decisoes
            .iter()
            .filter_map(|d| match d {
                Decisao::Aceita { id: Some(id), .. } => posicao(id),
                _ => None,
            })
            .filter(|(fonte, indice, pos)| {
                self.replicado
                    .get(&(fonte.clone(), *indice))
                    .is_none_or(|tem| tem < pos)
            })
            .collect()
    }

    /// Com réplica exigida, a resposta espera a réplica ter cada escrita aceita (spec 23).
    fn responder_escrita(&mut self, decisoes: Vec<Decisao>, resposta: Resposta<Vec<Decisao>>) {
        let faltando = self.faltando(&decisoes);
        if faltando.is_empty() {
            let _ = resposta.send(Ok(decisoes));
        } else {
            let prazo = Instant::now() + ESPERA_DA_REPLICACAO;
            self.escritas_esperando
                .push((faltando, prazo, resposta, decisoes));
        }
    }

    fn fluxo(
        &mut self,
        fonte: String,
        indice: u32,
        desde: u64,
        maximo: usize,
    ) -> Result<Vec<Entrada>, String> {
        if !self.eco.tem_particao(&fonte, indice) {
            return Err(format!("partição desconhecida neste nó: {fonte}/p{indice}"));
        }
        let marca = self.replicado.entry((fonte.clone(), indice)).or_insert(0);
        *marca = (*marca).max(desde);
        self.eco
            .particao(&fonte, indice)
            .trecho(desde, maximo)
            .map_err(texto)
    }

    fn responder_esperas(&mut self, todas: bool) {
        let agora = Instant::now();
        let replicado = &self.replicado;
        self.escritas_esperando
            .retain_mut(|(faltando, prazo, resposta, decisoes)| {
                faltando.retain(|(fonte, indice, pos)| {
                    replicado
                        .get(&(fonte.clone(), *indice))
                        .is_none_or(|tem| tem < pos)
                });
                if faltando.is_empty() {
                    let _ = resposta.send(Ok(std::mem::take(decisoes)));
                    false
                } else if agora >= *prazo || todas {
                    let _ = resposta.send(Err(format!(
                        "{INDISPONIVEL}decidida, mas a réplica não a recebeu a tempo; repita com a mesma chave"
                    )));
                    false
                } else {
                    true
                }
            });
        let eco = &self.eco;
        self.leituras_esperando
            .retain(|(entidade, relacao, (fonte, indice, pos), prazo, r)| {
                let total = eco.particao(fonte, *indice).total();
                if total >= *pos {
                    let _ = r.send(Ok(Ok(eco.ler(entidade, relacao))));
                    false
                } else if agora >= *prazo || todas {
                    let _ = r.send(Ok(Err(total)));
                    false
                } else {
                    true
                }
            });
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
            "decidindo": self.pode_decidir(),
            "particoes": particoes,
            "atraso": {
                "vizinhanca": self.vizinhanca.atraso(&self.eco),
                "avisos": self.avisos.atraso(&self.eco),
                "encaminhador": self.encaminhador.atraso(&self.eco),
            }
        })
    }
}
