//! A thread dona do ecossistema: o único decisor (ARQUITETURA 3). As conexões mandam ordens por canal; a cada volta,
//! todas as escritas que chegaram viram um só `escrever_lote`, e cada chamador recebe a própria decisão depois do
//! sync. Entre as voltas, os prazos vencem. Os leitores do fluxo rodam fora daqui, porque podem esperar a rede: os que
//! escrevem (encaminhador e cartório) no expedidor (spec 26), os que só leem (vizinhança e avisos) nos leitores
//! (spec 28).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nucleo::{Acontecimento, Decisao, Dominio, Ecossistema, Entrada, Opcoes, Valor};

use crate::leitores::Leitura;

/// De quanto em quanto tempo os leitores andam, mesmo com escritas chegando sem parar.
pub const INTERVALO_DOS_LEITORES: Duration = Duration::from_millis(50);
/// O mais que a resposta de uma escrita espera a réplica (spec 23).
const ESPERA_DA_REPLICACAO: Duration = Duration::from_secs(5);
/// Começo dos erros que a porta devolve como 503: o decisor não pode decidir ou responder agora.
pub const INDISPONIVEL: &str = "indisponivel: ";

pub type Resposta<T> = Sender<Result<T, String>>;
/// As entradas do fluxo e o total da partição.
pub type RespostaDeFluxo = Resposta<(Vec<Entrada>, u64)>;

pub enum Ordem {
    Escrever(Vec<Acontecimento>, Resposta<Vec<Decisao>>),
    Ler(String, String, Resposta<Option<Valor>>),
    PorQue(String, String, Resposta<Option<Entrada>>),
    Saude(Resposta<serde_json::Value>),
    /// O fluxo de uma partição e o total dela. Para a réplica, `desde` é o que ela já tem, e conta como cópia; para
    /// outro leitor, não conta.
    Fluxo(PedidoDeFluxo, RespostaDeFluxo),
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

pub struct PedidoDeFluxo {
    pub fonte: String,
    pub indice: u32,
    pub desde: u64,
    pub maximo: usize,
    pub replica: bool,
    /// Sem entrada depois de `desde`, o pedido espera até este instante (spec 34).
    pub ate: Option<Instant>,
}

/// Se este processo decide agora, e até quando (ms): o arrendamento manda (spec 23).
#[derive(Clone)]
pub struct Papel {
    pub decidindo: Arc<AtomicBool>,
    pub pode_decidir_ate: Arc<AtomicI64>,
    pub replicas_exigidas: usize,
}

impl Papel {
    pub fn pode_decidir(&self) -> bool {
        self.decidindo.load(Ordering::SeqCst)
            && crate::arrendamento::agora_ms() < self.pode_decidir_ate.load(Ordering::SeqCst)
    }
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

pub struct Abertura {
    pub diretorio: PathBuf,
    pub dominio: Dominio,
    pub particoes: BTreeMap<String, u32>,
    /// As partições que este nó decide; as outras são de outros nós (spec 25).
    pub locais: BTreeSet<(String, u32)>,
    pub papel: Papel,
    /// A thread dos leitores, acordada a cada volta que muda o registro (spec 35).
    pub leitores: Sender<Leitura>,
}

struct Decisor {
    eco: Ecossistema,
    papel: Papel,
    /// Até onde a réplica já tem, por partição: o `desde` do último pedido de fluxo dela.
    replicado: BTreeMap<(String, u32), u64>,
    escritas_esperando: Vec<EscritaEsperando>,
    leituras_esperando: Vec<LeituraEsperando>,
    /// Pedidos de fluxo sem entrada nova ainda, que esperam até o prazo deles (spec 34).
    fluxos_esperando: Vec<(PedidoDeFluxo, RespostaDeFluxo)>,
    leitores: Sender<Leitura>,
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
        let papel = abertura.papel.clone();
        let eco = Ecossistema::abrir_parte(
            &abertura.diretorio,
            abertura.dominio,
            abertura.particoes,
            &abertura.locais,
            relogio(),
            Opcoes::default(),
        )?;
        Ok(Decisor {
            eco,
            papel,
            replicado: BTreeMap::new(),
            escritas_esperando: Vec::new(),
            leituras_esperando: Vec::new(),
            fluxos_esperando: Vec::new(),
            leitores: abertura.leitores,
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
            decisor.andar_prazos();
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
        // Escritas sincronizadas ou fluxo aplicado: os leitores leem já (spec 35).
        let mut registro_mudou = false;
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
                    registro_mudou = true;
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
                Ordem::Saude(r) => {
                    let _ = r.send(Ok(self.saude()));
                }
                Ordem::Fluxo(pedido, r) => match self.fluxo(&pedido) {
                    Ok((entradas, _))
                        if entradas.is_empty()
                            && pedido.ate.is_some_and(|ate| Instant::now() < ate) =>
                    {
                        self.fluxos_esperando.push((pedido, r));
                    }
                    resultado => {
                        let _ = r.send(resultado);
                    }
                },
                // Quem decide não aplica o fluxo de outro decisor: uma entrada que um puxador ainda traga depois da
                // troca tomaria uma posição que agora é deste processo (spec 34).
                Ordem::Replicar(_, r) if self.papel.decidindo.load(Ordering::SeqCst) => {
                    let _ = r.send(Err(
                        "este processo decide agora: não aplica o fluxo de outro decisor".into(),
                    ));
                }
                Ordem::Replicar(entradas, r) => {
                    let aplicado = self.eco.replicar(&entradas).map_err(texto);
                    registro_mudou |= aplicado.is_ok();
                    let _ = r.send(aplicado);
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
        if registro_mudou {
            // O canal não tem limite: o decisor nunca espera os leitores.
            let _ = self.leitores.send(Leitura::Acordar);
        }
        parar
    }

    /// Os prazos vencidos. Eles escrevem: numa réplica, só o decisor de origem os faz andar. Um erro não para a
    /// porta: o prazo vence de novo na volta seguinte.
    fn andar_prazos(&mut self) {
        if self.pode_decidir() {
            let _ = self.eco.processar_prazos();
        }
    }

    fn pode_decidir(&self) -> bool {
        self.papel.pode_decidir()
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

    fn fluxo(&mut self, pedido: &PedidoDeFluxo) -> Result<(Vec<Entrada>, u64), String> {
        let PedidoDeFluxo {
            fonte,
            indice,
            desde,
            maximo,
            replica,
            ..
        } = pedido;
        if !self.eco.tem_particao(fonte, *indice) {
            return Err(format!("partição desconhecida neste nó: {fonte}/p{indice}"));
        }
        if *replica {
            let marca = self.replicado.entry((fonte.clone(), *indice)).or_insert(0);
            *marca = (*marca).max(*desde);
        }
        let particao = self.eco.particao(fonte, *indice);
        let entradas = particao.trecho(*desde, *maximo).map_err(texto)?;
        Ok((entradas, particao.total()))
    }

    fn responder_esperas(&mut self, todas: bool) {
        let agora = Instant::now();
        // Os pedidos de fluxo voltam assim que a partição passa de `desde`, no prazo deles, ou ao parar.
        for (pedido, r) in std::mem::take(&mut self.fluxos_esperando) {
            let total = self.eco.particao(&pedido.fonte, pedido.indice).total();
            let vencido = pedido.ate.is_none_or(|ate| agora >= ate);
            if total > pedido.desde || vencido || todas {
                let _ = r.send(self.fluxo(&pedido));
            } else {
                self.fluxos_esperando.push((pedido, r));
            }
        }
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
        })
    }
}

#[cfg(test)]
mod testes {
    use std::sync::mpsc;

    use super::*;

    fn pedir<T>(
        ordens: &Sender<Ordem>,
        montar: impl FnOnce(Resposta<T>) -> Ordem,
    ) -> Result<T, String> {
        let (resposta, recebida) = mpsc::channel();
        ordens.send(montar(resposta)).unwrap();
        recebida.recv().unwrap()
    }

    /// Spec 34, C7: quem decide recusa o fluxo puxado de outro decisor.
    #[test]
    fn c7_quem_decide_nao_aplica_fluxo_de_outro_decisor() {
        let diretorio =
            std::env::temp_dir().join(format!("porta-decisor-c7-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&diretorio);
        let texto = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../conformidade/dominios/compra.json"),
        )
        .unwrap();
        let papel = Papel {
            decidindo: Arc::new(AtomicBool::new(true)),
            pode_decidir_ate: Arc::new(AtomicI64::new(i64::MAX)),
            replicas_exigidas: 0,
        };
        let abertura = Abertura {
            diretorio: diretorio.clone(),
            dominio: Dominio::de_json(&texto).unwrap(),
            particoes: BTreeMap::from([("banco".into(), 1), ("marketplace".into(), 1)]),
            locais: BTreeSet::from([("banco".into(), 0), ("marketplace".into(), 0)]),
            papel,
            leitores: mpsc::channel().0,
        };
        let (ordens, recebidas) = mpsc::channel();
        let (pronto, aberto) = mpsc::channel();
        let fio = std::thread::spawn(move || rodar(abertura, recebidas, pronto));
        aberto.recv().unwrap().unwrap();

        let emissao: Acontecimento = serde_json::from_value(serde_json::json!({
            "tipo": "emissao", "papeis": {"cartao": "cartao:1"},
            "dados": {"limite": {"t": "quantia", "q": 100, "u": "BRL"}},
            "autor": "sistema:emissor", "proposito": "emitir_cartao"
        }))
        .unwrap();
        pedir(&ordens, |r| Ordem::Escrever(vec![emissao], r)).unwrap();
        let pedido = PedidoDeFluxo {
            fonte: "banco".into(),
            indice: 0,
            desde: 0,
            maximo: 10,
            replica: false,
            ate: None,
        };
        let (entradas, _) = pedir(&ordens, |r| Ordem::Fluxo(pedido, r)).unwrap();
        assert_eq!(entradas.len(), 1);
        let recusa = pedir(&ordens, |r| Ordem::Replicar(entradas, r)).unwrap_err();
        assert!(recusa.contains("decide agora"), "{recusa}");

        let _ = ordens.send(Ordem::Parar);
        fio.join().unwrap();
        let _ = std::fs::remove_dir_all(&diretorio);
    }
}
