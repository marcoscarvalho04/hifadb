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

use nucleo::{
    Acontecimento, Decisao, Dominio, Ecossistema, Entrada, Opcoes, Valor, cotas,
    indice_da_particao, particao_do_acontecimento,
};

use crate::avisos::PedidoDeAvisos;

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
    /// Abre a partição que chega de outro nó, sem decidi-la ainda (spec 38).
    Receber(ParticaoId, Resposta<()>),
    /// Desiste da partição que chegava: fecha-a.
    DesistirDeReceber(ParticaoId, Resposta<()>),
    /// Congela (ou descongela) as escritas da partição que sai daqui; devolve o total e a cópia do destino.
    Congelar(ParticaoId, bool, Resposta<(u64, u64)>),
    /// O total da partição e até onde o destino dela já copiou.
    Copia(ParticaoId, Resposta<(u64, u64)>),
    /// O mapa mudou: passa a decidir as partições recebidas que são daqui e fecha as que saíram (spec 38).
    Adotar(BTreeSet<ParticaoId>, Resposta<()>),
    /// Entidade, relação, id, prazo: lê quando a partição tiver aquela posição; no prazo, devolve a posição atual.
    LerAte(
        String,
        String,
        String,
        Instant,
        Resposta<Result<Option<Valor>, u64>>,
    ),
    /// Entidade, relação: o valor de cada cota e o total (spec 40).
    LerCotas(String, String, Resposta<Cotas>),
    /// Divide, junta ou repõe as cotas da entidade: as decisões dos repasses (spec 40).
    MexerCotas(AcaoDeCotas, String, String, Resposta<Vec<Decisao>>),
    Parar,
}

/// O valor de cada cota, na ordem, e o total.
pub type Cotas = (Vec<(String, Option<Valor>)>, Option<Valor>);

pub enum AcaoDeCotas {
    Dividir,
    Juntar,
    /// O mínimo de cada cota, em unidades da quantia.
    Repor(i64),
}

pub type ParticaoId = (String, u32);

/// A partição foi para outro nó entre a conferência do mapa e o decisor (spec 38).
const SAIU: &str = "a partição não é mais deste nó; repita";

pub struct PedidoDeFluxo {
    pub fonte: String,
    pub indice: u32,
    pub desde: u64,
    pub maximo: usize,
    pub replica: bool,
    /// O pedido é do nó para onde a partição vai: `desde` conta como a cópia dele (spec 38).
    pub mudanca: bool,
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
    /// A thread dos avisos, acordada a cada volta que muda o registro (specs 35 e 50).
    pub avisos: Sender<PedidoDeAvisos>,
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
    avisos: Sender<PedidoDeAvisos>,
    /// O total de partições de cada fonte, para saber a partição de cada escrita.
    totais: BTreeMap<String, u32>,
    /// As partições abertas aqui que chegam de outro nó e este ainda não decide (spec 38).
    recebendo: BTreeSet<ParticaoId>,
    /// As partições que estão saindo daqui: as escritas delas esperam o destino (spec 38).
    congeladas: BTreeSet<ParticaoId>,
    /// Até onde o destino de cada partição que sai já tem: o `desde` do último pedido de fluxo dele.
    copias: BTreeMap<ParticaoId, u64>,
    /// Se alguma relação do domínio declara cotas: sem nenhuma, a escrita nem procura cotas (spec 40).
    ha_cotas: bool,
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
        let totais = abertura.particoes.clone();
        let ha_cotas = abertura
            .dominio
            .relacoes
            .values()
            .any(|r| r.cotas.is_some());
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
            avisos: abertura.avisos,
            totais,
            recebendo: BTreeSet::new(),
            congeladas: BTreeSet::new(),
            copias: BTreeMap::new(),
            ha_cotas,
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
        // Uma escrita de partição que muda de nó, ou que já saiu daqui, espera: quem escreveu repete, e na repetição
        // ela vai ao dono novo (spec 38). Ela não entra no lote, que as outras escritas seguem sem ela.
        escritas.retain(|(lote, resposta)| match self.mudando(lote) {
            Some(motivo) => {
                let _ = resposta.send(Err(format!("{INDISPONIVEL}{motivo}")));
                false
            }
            None => true,
        });
        if !escritas.is_empty() {
            // A escrita numa entidade dividida em cotas vai por `cotas::escrever`, fora do lote (spec 40).
            let nas_cotas: Vec<Vec<Option<(String, String)>>> = escritas
                .iter()
                .map(|(l, _)| l.iter().map(|a| self.nas_cotas(a)).collect())
                .collect();
            let lote: Vec<Acontecimento> = escritas
                .iter()
                .zip(&nas_cotas)
                .flat_map(|((l, _), c)| {
                    l.iter()
                        .zip(c)
                        .filter(|(_, c)| c.is_none())
                        .map(|(a, _)| a.clone())
                })
                .collect();
            match self.eco.escrever_lote(&lote) {
                Ok(decisoes) => {
                    registro_mudou = true;
                    let mut decisoes = decisoes.into_iter();
                    for ((l, resposta), cotas_do_lote) in escritas.into_iter().zip(nas_cotas) {
                        let mut suas = Vec::with_capacity(l.len());
                        let mut falha = None;
                        for (a, c) in l.iter().zip(cotas_do_lote) {
                            match c {
                                None => suas.push(
                                    decisoes.next().expect("uma decisão por escrita do lote"),
                                ),
                                Some((papel, relacao)) => {
                                    match cotas::escrever(&mut self.eco, a, &papel, &relacao) {
                                        Ok(decisao) => suas.push(decisao),
                                        Err(e) => falha = Some(texto(e)),
                                    }
                                }
                            }
                        }
                        match falha {
                            Some(e) => {
                                let _ = resposta.send(Err(e));
                            }
                            None => self.responder_escrita(suas, resposta),
                        }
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
                // A leitura conferiu o mapa antes de chegar aqui; a partição pode ter saído no meio (spec 38).
                Ordem::Ler(entidade, relacao, r) => {
                    let _ = r.send(match self.aberta(&entidade, &relacao) {
                        true => Ok(self.eco.ler(&entidade, &relacao)),
                        false => Err(format!("{INDISPONIVEL}{SAIU}")),
                    });
                }
                Ordem::PorQue(entidade, relacao, r) => {
                    let _ = r.send(match self.aberta(&entidade, &relacao) {
                        true => self.eco.por_que(&entidade, &relacao).map_err(texto),
                        false => Err(format!("{INDISPONIVEL}{SAIU}")),
                    });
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
                // Quem decide não aplica o fluxo de outro decisor numa partição que decide: uma entrada que um
                // puxador ainda traga depois da troca tomaria uma posição que agora é deste processo (spec 34). A
                // partição que chega de outro nó (spec 38) é a exceção: aqui ela ainda não é decidida.
                Ordem::Replicar(entradas, r)
                    if self.papel.decidindo.load(Ordering::SeqCst)
                        && !entradas.iter().all(|e| {
                            posicao(&e.id).is_some_and(|(f, i, _)| self.recebendo.contains(&(f, i)))
                        }) =>
                {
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
                        let _ = r.send(match self.aberta(&entidade, &relacao) {
                            true => Ok(Ok(self.eco.ler(&entidade, &relacao))),
                            false => Err(format!("{INDISPONIVEL}{SAIU}")),
                        });
                    }
                    _ => {
                        let _ = r.send(Err(format!("id sem partição conhecida: {id}")));
                    }
                },
                Ordem::Receber(particao, r) => {
                    // Uma partição já aberta aqui é decidida aqui: ela não passa a chegar de outro nó.
                    let ja_aberta = self.eco.tem_particao(&particao.0, particao.1);
                    let aberta = self.eco.abrir_particao(&particao.0, particao.1);
                    if aberta.is_ok() && !ja_aberta {
                        self.recebendo.insert(particao);
                    }
                    let _ = r.send(aberta.map_err(texto));
                }
                Ordem::DesistirDeReceber(particao, r) => {
                    if self.recebendo.remove(&particao) {
                        self.eco.fechar_particao(&particao.0, particao.1);
                    }
                    let _ = r.send(Ok(()));
                }
                Ordem::Congelar(particao, congelar, r) => {
                    if congelar {
                        self.congeladas.insert(particao.clone());
                    } else {
                        self.congeladas.remove(&particao);
                    }
                    let _ = r.send(self.copia(&particao));
                }
                Ordem::Copia(particao, r) => {
                    let _ = r.send(self.copia(&particao));
                }
                Ordem::Adotar(locais, r) => {
                    self.adotar(&locais);
                    let _ = r.send(Ok(()));
                }
                Ordem::LerCotas(entidade, relacao, r) => {
                    let _ = r.send(self.ler_cotas(&entidade, &relacao));
                }
                Ordem::MexerCotas(acao, entidade, relacao, r) => {
                    match self.mexer_cotas(&acao, &entidade, &relacao) {
                        Ok(decisoes) => {
                            registro_mudou = true;
                            self.responder_escrita(decisoes, r);
                        }
                        Err(e) => {
                            let _ = r.send(Err(e));
                        }
                    }
                }
                Ordem::Parar => parar = true,
            }
        }
        if registro_mudou {
            // O canal não tem limite: o decisor nunca espera os leitores.
            let _ = self.avisos.send(PedidoDeAvisos::Acordar);
        }
        parar
    }

    /// Os prazos vencidos. Eles escrevem: numa réplica, só o decisor de origem os faz andar. Um erro não para a
    /// porta: o prazo vence de novo na volta seguinte.
    fn andar_prazos(&mut self) {
        if self.pode_decidir() {
            // Os prazos de uma partição andam só onde ela é decidida: nem na que chega, nem na que sai (spec 38).
            let fora: BTreeSet<ParticaoId> =
                self.recebendo.union(&self.congeladas).cloned().collect();
            let _ = self.eco.processar_prazos_exceto(&fora);
        }
    }

    /// Por que o lote espera: uma partição dele está mudando de nó.
    fn mudando(&self, lote: &[Acontecimento]) -> Option<&'static str> {
        lote.iter().find_map(|a| {
            let particao = particao_do_acontecimento(&self.eco.dominio, &self.totais, a).ok()?;
            if !self.eco.tem_particao(&particao.0, particao.1) {
                Some(SAIU)
            } else if self.congeladas.contains(&particao) {
                Some("a partição está mudando de nó; repita")
            } else if self.recebendo.contains(&particao) {
                Some("a partição ainda chega de outro nó; repita")
            } else {
                None
            }
        })
    }

    /// Se a partição da entidade, na fonte dona da relação, está aberta aqui.
    /// As cotas da entidade, se todas são decididas aqui.
    fn cotas_daqui(&self, entidade: &str, relacao: &str) -> Result<Vec<String>, String> {
        let nomes = cotas::nomes(&self.eco, entidade, relacao).map_err(texto)?;
        let dona = &self.eco.dominio.relacoes[relacao].dona;
        let total = self.eco.particoes_da_fonte(dona);
        for nome in &nomes {
            let particao = (dona.clone(), indice_da_particao(nome, total));
            if !self.eco.tem_particao(&particao.0, particao.1)
                || self.recebendo.contains(&particao)
                || self.congeladas.contains(&particao)
            {
                return Err(format!(
                    "{INDISPONIVEL}a cota {nome} não é decidida neste nó agora; repita"
                ));
            }
        }
        Ok(nomes)
    }

    /// O papel e a relação com que a escrita vai às cotas: a entidade do papel âncora está dividida, e todas as
    /// cotas são decididas aqui. Dividida é ter outra cota com saldo.
    fn nas_cotas(&self, acontecimento: &Acontecimento) -> Option<(String, String)> {
        if !self.ha_cotas {
            return None;
        }
        let (papel, relacao) = cotas::da_ancora(&self.eco.dominio, acontecimento)?;
        let entidade = acontecimento.papeis.get(papel)?;
        let nomes = self.cotas_daqui(entidade, relacao).ok()?;
        let dividida = nomes[1..].iter().any(|c| {
            !matches!(
                self.eco.ler(c, relacao),
                None | Some(Valor::Quantia { q: 0, .. })
            )
        });
        dividida.then(|| (papel.to_string(), relacao.to_string()))
    }

    fn ler_cotas(&self, entidade: &str, relacao: &str) -> Result<Cotas, String> {
        let nomes = self.cotas_daqui(entidade, relacao)?;
        let total = cotas::total(&self.eco, entidade, relacao).map_err(texto)?;
        let valores = nomes
            .into_iter()
            .map(|c| {
                let valor = self.eco.ler(&c, relacao);
                (c, valor)
            })
            .collect();
        Ok((valores, total))
    }

    fn mexer_cotas(
        &mut self,
        acao: &AcaoDeCotas,
        entidade: &str,
        relacao: &str,
    ) -> Result<Vec<Decisao>, String> {
        if !self.pode_decidir() {
            return Err(format!(
                "{INDISPONIVEL}este processo não tem o arrendamento de decisor"
            ));
        }
        self.cotas_daqui(entidade, relacao)?;
        match acao {
            AcaoDeCotas::Dividir => cotas::dividir(&mut self.eco, entidade, relacao),
            AcaoDeCotas::Juntar => cotas::juntar(&mut self.eco, entidade, relacao),
            AcaoDeCotas::Repor(minimo) => cotas::repor(&mut self.eco, entidade, relacao, *minimo),
        }
        .map_err(texto)
    }

    fn aberta(&self, entidade: &str, relacao: &str) -> bool {
        let Some(dona) = self.eco.dominio.relacoes.get(relacao).map(|r| &r.dona) else {
            return false;
        };
        let total = self.eco.particoes_da_fonte(dona);
        total > 0
            && self
                .eco
                .tem_particao(dona, indice_da_particao(entidade, total))
    }

    /// O total da partição e a cópia do destino dela.
    fn copia(&self, particao: &ParticaoId) -> Result<(u64, u64), String> {
        if !self.eco.tem_particao(&particao.0, particao.1) {
            return Err(format!(
                "partição desconhecida neste nó: {}/p{}",
                particao.0, particao.1
            ));
        }
        let total = self.eco.particao(&particao.0, particao.1).total();
        Ok((total, self.copias.get(particao).copied().unwrap_or(0)))
    }

    /// As recebidas que o mapa dá a este nó passam a ser decididas; as abertas que ele não dá mais são fechadas.
    fn adotar(&mut self, locais: &BTreeSet<ParticaoId>) {
        self.recebendo.retain(|p| !locais.contains(p));
        let saem: Vec<ParticaoId> = self
            .eco
            .particoes()
            .map(|p| (p.fonte.clone(), p.indice))
            .filter(|p| !locais.contains(p) && !self.recebendo.contains(p))
            .collect();
        for particao in saem {
            self.eco.fechar_particao(&particao.0, particao.1);
            self.congeladas.remove(&particao);
            self.copias.remove(&particao);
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
            mudanca,
            ..
        } = pedido;
        if !self.eco.tem_particao(fonte, *indice) {
            return Err(format!("partição desconhecida neste nó: {fonte}/p{indice}"));
        }
        if *mudanca {
            let copia = self.copias.entry((fonte.clone(), *indice)).or_insert(0);
            *copia = (*copia).max(*desde);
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
            // A partição saiu deste nó enquanto o pedido esperava: ele volta com o erro dela (spec 38).
            if !self.eco.tem_particao(&pedido.fonte, pedido.indice) {
                let _ = r.send(self.fluxo(&pedido));
                continue;
            }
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
                if !eco.tem_particao(fonte, *indice) {
                    let _ = r.send(Err(format!("{INDISPONIVEL}{SAIU}")));
                    return false;
                }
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
            avisos: mpsc::channel().0,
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
            mudanca: false,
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

    /// Um decisor de banco/p0 e marketplace/p0 que decide só as partições `locais`.
    fn abrir_decisor(
        nome: &str,
        locais: &[(&str, u32)],
    ) -> (
        Sender<Ordem>,
        std::thread::JoinHandle<()>,
        std::path::PathBuf,
    ) {
        let diretorio =
            std::env::temp_dir().join(format!("porta-decisor-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&diretorio);
        let texto = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../conformidade/dominios/compra.json"),
        )
        .unwrap();
        let abertura = Abertura {
            diretorio: diretorio.clone(),
            dominio: Dominio::de_json(&texto).unwrap(),
            particoes: BTreeMap::from([("banco".into(), 1), ("marketplace".into(), 1)]),
            locais: locais.iter().map(|(f, i)| (f.to_string(), *i)).collect(),
            papel: Papel {
                decidindo: Arc::new(AtomicBool::new(true)),
                pode_decidir_ate: Arc::new(AtomicI64::new(i64::MAX)),
                replicas_exigidas: 0,
            },
            avisos: mpsc::channel().0,
        };
        let (ordens, recebidas) = mpsc::channel();
        let (pronto, aberto) = mpsc::channel();
        let fio = std::thread::spawn(move || rodar(abertura, recebidas, pronto));
        aberto.recv().unwrap().unwrap();
        (ordens, fio, diretorio)
    }

    fn fechar(
        ordens: Sender<Ordem>,
        fio: std::thread::JoinHandle<()>,
        diretorio: std::path::PathBuf,
    ) {
        let _ = ordens.send(Ordem::Parar);
        fio.join().unwrap();
        let _ = std::fs::remove_dir_all(&diretorio);
    }

    fn acontecimento(valor: serde_json::Value) -> Acontecimento {
        serde_json::from_value(valor).unwrap()
    }

    /// A emissão do cartão e uma reserva nele que vence em `prazo_ms`.
    fn cartao_com_reserva(prazo_ms: i64) -> Vec<Acontecimento> {
        let brl = |q: i64| serde_json::json!({"t": "quantia", "q": q, "u": "BRL"});
        vec![
            acontecimento(serde_json::json!({
                "tipo": "emissao", "papeis": {"cartao": "cartao:1"}, "dados": {"limite": brl(10_000)},
                "autor": "sistema:emissor", "proposito": "emitir_cartao"
            })),
            acontecimento(serde_json::json!({
                "tipo": "reserva",
                "papeis": {"cartao": "cartao:1", "reserva": "reserva:1@cartao:1", "a_favor_de": "fonte:marketplace"},
                "dados": {"valor": brl(100), "prazo": {"t": "quantia", "q": prazo_ms, "u": "ms"}},
                "autor": "sistema:autorizador", "proposito": "autorizar_pagamento"
            })),
        ]
    }

    fn todo_o_fluxo(ordens: &Sender<Ordem>, fonte: &str) -> Vec<Entrada> {
        let pedido = PedidoDeFluxo {
            fonte: fonte.into(),
            indice: 0,
            desde: 0,
            maximo: 1_000,
            replica: false,
            mudanca: false,
            ate: None,
        };
        pedir(ordens, |r| Ordem::Fluxo(pedido, r)).unwrap().0
    }

    fn total(ordens: &Sender<Ordem>, fonte: &str) -> u64 {
        pedir(ordens, |r| Ordem::Copia((fonte.into(), 0), r))
            .unwrap()
            .0
    }

    /// Spec 38, C12: quem decide recusa o fluxo de uma partição que decide e aplica o de uma que está recebendo.
    #[test]
    fn spec38_c12_aplica_so_o_fluxo_da_particao_que_recebe() {
        let (origem, fio_o, dir_o) =
            abrir_decisor("c12-origem", &[("banco", 0), ("marketplace", 0)]);
        let (destino, fio_d, dir_d) = abrir_decisor("c12-destino", &[("marketplace", 0)]);
        let decisoes = pedir(&origem, |r| {
            Ordem::Escrever(cartao_com_reserva(604_800_000), r)
        })
        .unwrap();
        assert!(decisoes.iter().all(|d| matches!(d, Decisao::Aceita { .. })));
        let do_banco = todo_o_fluxo(&origem, "banco");
        assert_eq!(do_banco.len(), 2);

        pedir(&destino, |r| Ordem::Receber(("banco".into(), 0), r)).unwrap();
        assert_eq!(
            pedir(&destino, |r| Ordem::Replicar(do_banco.clone(), r)).unwrap(),
            2
        );
        assert_eq!(todo_o_fluxo(&destino, "banco"), do_banco);

        // Adotada, banco/p0 é decidida pelo destino: o mesmo fluxo, vindo de outro nó, é recusado.
        pedir(&destino, |r| {
            Ordem::Adotar(
                BTreeSet::from([("banco".into(), 0), ("marketplace".into(), 0)]),
                r,
            )
        })
        .unwrap();
        let recusa = pedir(&destino, |r| Ordem::Replicar(do_banco, r)).unwrap_err();
        assert!(recusa.contains("decide agora"), "{recusa}");

        fechar(origem, fio_o, dir_o);
        fechar(destino, fio_d, dir_d);
    }

    /// Spec 38, C13: o prazo vencido não anda na partição que chega, nem na congelada, nem na que saiu; anda no nó
    /// que passa a decidi-la.
    #[test]
    fn spec38_c13_prazos_so_onde_a_particao_e_decidida() {
        let (origem, fio_o, dir_o) =
            abrir_decisor("c13-origem", &[("banco", 0), ("marketplace", 0)]);
        let (destino, fio_d, dir_d) = abrir_decisor("c13-destino", &[("marketplace", 0)]);
        // A reserva vence em 300 ms; a partição congela antes.
        let decisoes = pedir(&origem, |r| Ordem::Escrever(cartao_com_reserva(300), r)).unwrap();
        assert!(decisoes.iter().all(|d| matches!(d, Decisao::Aceita { .. })));
        pedir(&origem, |r| Ordem::Congelar(("banco".into(), 0), true, r)).unwrap();
        pedir(&destino, |r| Ordem::Receber(("banco".into(), 0), r)).unwrap();
        pedir(&destino, |r| {
            Ordem::Replicar(todo_o_fluxo(&origem, "banco"), r)
        })
        .unwrap();

        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(
            total(&origem, "banco"),
            2,
            "a origem congelada expirou a reserva"
        );
        assert_eq!(
            total(&destino, "banco"),
            2,
            "o destino expirou a reserva que ainda chegava"
        );

        // O mapa novo: a origem fecha a partição, o destino passa a decidi-la e expira a reserva.
        pedir(&origem, |r| {
            Ordem::Adotar(BTreeSet::from([("marketplace".into(), 0)]), r)
        })
        .unwrap();
        pedir(&destino, |r| {
            Ordem::Adotar(
                BTreeSet::from([("banco".into(), 0), ("marketplace".into(), 0)]),
                r,
            )
        })
        .unwrap();
        let fim = Instant::now() + Duration::from_secs(5);
        while total(&destino, "banco") < 3 {
            assert!(Instant::now() < fim, "o destino não expirou a reserva");
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(total(&destino, "banco"), 3, "uma expiração só");
        // A origem fechou a partição: os prazos dela não andam mais lá.
        assert!(pedir(&origem, |r| Ordem::Copia(("banco".into(), 0), r)).is_err());
        fechar(origem, fio_o, dir_o);
        fechar(destino, fio_d, dir_d);
    }
}
