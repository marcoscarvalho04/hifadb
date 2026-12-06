//! Spec 22-camadas, critérios C1 a C15.

mod comum;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use comum::{CARTAO, dominio_da_compra, emissao};
use nucleo::{Acontecimento, Dominio, Ecossistema, Entrada, Leitor, Opcoes, Valor};

const LIMITE: usize = 5;

struct Mundo {
    morno: PathBuf,
    frio: PathBuf,
    agora: Rc<Cell<i64>>,
    eco: Ecossistema,
}

impl Mundo {
    fn novo(com_frio: bool) -> Mundo {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let raiz = std::env::temp_dir().join(format!("nucleo-spec22-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let (morno, frio) = (raiz.join("morno"), raiz.join("frio"));
        let agora = Rc::new(Cell::new(0));
        let eco = abrir(&morno, com_frio.then(|| frio.clone()), &agora);
        Mundo {
            morno,
            frio,
            agora,
            eco,
        }
    }

    fn reabrir(&mut self) {
        let eco = abrir(&self.morno, Some(self.frio.clone()), &self.agora);
        self.eco = eco;
    }

    /// `n` emissões no mesmo cartão: a de número `i` deixa o limite em `i` reais.
    fn emitir(&mut self, n: i64) {
        for i in 1..=n {
            let a: Acontecimento = serde_json::from_value(emissao(CARTAO, i)).unwrap();
            assert!(self.eco.escrever(&a).unwrap().aceita());
        }
    }

    fn banco(&self) -> &nucleo::Particao {
        self.eco.particao("banco", 0)
    }

    fn todas(&self) -> Vec<Entrada> {
        self.banco().trecho(0, usize::MAX).unwrap()
    }

    fn pasta_morna(&self) -> PathBuf {
        self.morno.join("banco/p0")
    }

    fn pasta_fria(&self) -> PathBuf {
        self.frio.join("banco/p0")
    }
}

impl Drop for Mundo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.morno.parent().unwrap());
    }
}

fn abrir(morno: &std::path::Path, frio: Option<PathBuf>, agora: &Rc<Cell<i64>>) -> Ecossistema {
    let dominio = Dominio::de_json(&dominio_da_compra().to_string()).unwrap();
    let particoes = BTreeMap::from([("banco".to_string(), 1), ("marketplace".to_string(), 1)]);
    let agora = Rc::clone(agora);
    let relogio = Box::new(move || {
        agora.set(agora.get() + 1);
        agora.get()
    });
    let opcoes = Opcoes {
        limite_de_segmento: LIMITE,
        frio,
        ..Opcoes::default()
    };
    Ecossistema::abrir(morno, dominio, particoes, relogio, opcoes).unwrap()
}

fn segmentos(pasta: &std::path::Path) -> Vec<String> {
    if !pasta.exists() {
        return Vec::new();
    }
    let mut nomes: Vec<String> = fs::read_dir(pasta)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".jsonl"))
        .collect();
    nomes.sort();
    nomes
}

fn id(posicao: u64) -> String {
    format!("banco/p0/{posicao}")
}

fn limite(reais: i64) -> Option<Valor> {
    Some(Valor::quantia(reais * 100, "BRL"))
}

#[test]
fn c1_sem_frio_nada_desce() {
    let mut m = Mundo::novo(false);
    m.emitir(23);
    assert_eq!(m.eco.descer(0).unwrap(), 0);
    assert_eq!(segmentos(&m.pasta_morna()).len(), 4);
}

#[test]
fn c2_ficam_no_morno_so_os_mais_recentes() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    assert_eq!(m.eco.descer(1).unwrap(), 3);
    assert_eq!(
        segmentos(&m.pasta_morna()),
        vec![format!("{:020}.jsonl", 16)]
    );
    assert_eq!(segmentos(&m.pasta_fria()).len(), 3);
}

#[test]
fn c3_o_aberto_nunca_desce() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    m.eco.descer(0).unwrap();
    assert!(segmentos(&m.pasta_morna()).is_empty());
    assert!(m.morno.join("banco/p0.jsonl").exists());
    assert_eq!(m.banco().total(), 23);
}

#[test]
fn c4_o_frio_tem_os_mesmos_bytes() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    let nome = format!("{:020}.jsonl", 1);
    let antes = fs::read(m.pasta_morna().join(&nome)).unwrap();
    m.eco.descer(0).unwrap();
    assert_eq!(fs::read(m.pasta_fria().join(&nome)).unwrap(), antes);
}

#[test]
fn c5_entrada_antiga_igual_depois_de_descer() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    let antes = m.banco().entrada(&id(3)).unwrap();
    m.eco.descer(0).unwrap();
    assert!(antes.is_some());
    assert_eq!(m.banco().entrada(&id(3)).unwrap(), antes);
}

#[test]
fn c6_trecho_atravessa_frio_e_morno() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    let antes = m.todas();
    m.eco.descer(2).unwrap();
    assert_eq!(m.todas(), antes);
    assert_eq!(antes.len(), 23);
}

#[test]
fn c7_valor_antigo_igual_depois_de_descer() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    let instante = m.todas()[2].instante;
    let antes = m
        .banco()
        .ler_em(CARTAO, "limite_disponivel", instante)
        .unwrap();
    m.eco.descer(0).unwrap();
    assert_eq!(antes, limite(3));
    assert_eq!(
        m.banco()
            .ler_em(CARTAO, "limite_disponivel", instante)
            .unwrap(),
        antes
    );
}

#[test]
fn c8_leitor_entrega_tudo_em_ordem() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    let antes: Vec<String> = m.todas().into_iter().map(|e| e.id).collect();
    m.eco.descer(0).unwrap();
    let mut leitor = Leitor::abrir(&m.eco, "spec22").unwrap();
    let mut entregues = Vec::new();
    leitor
        .entregar(&m.eco, usize::MAX, |e| {
            if e.id.starts_with("banco/") {
                entregues.push(e.id.clone());
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(entregues, antes);
}

#[test]
fn c9_ler_do_morno_nao_abre_frio() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    m.eco.descer(1).unwrap();
    let antes = m.banco().frios_lidos();
    assert!(m.banco().entrada(&id(17)).unwrap().is_some());
    assert!(m.banco().entrada(&id(22)).unwrap().is_some());
    assert_eq!(m.banco().frios_lidos(), antes);
    assert!(m.banco().entrada(&id(2)).unwrap().is_some());
    assert!(m.banco().frios_lidos() > antes);
}

fn frio_fora_do_ar(m: &mut Mundo) {
    m.emitir(23);
    m.eco.descer(0).unwrap();
    fs::rename(&m.frio, m.frio.with_extension("fora")).unwrap();
}

#[test]
fn c10_sem_frio_a_escrita_continua() {
    let mut m = Mundo::novo(true);
    frio_fora_do_ar(&mut m);
    let a: Acontecimento = serde_json::from_value(emissao(CARTAO, 99)).unwrap();
    assert!(m.eco.escrever(&a).unwrap().aceita());
    let _ = fs::remove_dir_all(m.frio.with_extension("fora"));
}

#[test]
fn c11_sem_frio_a_superficie_continua() {
    let mut m = Mundo::novo(true);
    frio_fora_do_ar(&mut m);
    assert_eq!(m.eco.ler(CARTAO, "limite_disponivel"), limite(23));
    let _ = fs::remove_dir_all(m.frio.with_extension("fora"));
}

#[test]
fn c12_sem_frio_posicao_fria_e_erro() {
    let mut m = Mundo::novo(true);
    frio_fora_do_ar(&mut m);
    assert!(m.banco().entrada(&id(2)).is_err());
    let _ = fs::remove_dir_all(m.frio.with_extension("fora"));
}

#[test]
fn c13_reabrir_acha_o_frio() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    let antes = m.todas();
    m.eco.descer(1).unwrap();
    m.reabrir();
    assert_eq!(m.banco().total(), 23);
    assert_eq!(m.todas(), antes);
    assert_eq!(m.banco().entrada(&id(1)).unwrap().as_ref(), antes.first());
}

#[test]
fn c14_segmento_nos_dois_lugares_conta_uma_vez() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    let antes = m.todas();
    m.eco.descer(0).unwrap();
    // A queda entre copiar e apagar: o morno volta a existir ao lado do frio.
    let nome = format!("{:020}.jsonl", 6);
    fs::copy(m.pasta_fria().join(&nome), m.pasta_morna().join(&nome)).unwrap();
    m.reabrir();
    assert_eq!(m.todas(), antes);
    assert!(!m.pasta_morna().join(&nome).exists());
}

#[test]
fn c15_descer_de_novo_nao_move_nada() {
    let mut m = Mundo::novo(true);
    m.emitir(23);
    assert_eq!(m.eco.descer(1).unwrap(), 3);
    assert_eq!(m.eco.descer(1).unwrap(), 0);
}

#[test]
fn reabrir_com_o_frio_fora_do_ar_falha_em_vez_de_perder_entradas() {
    let mut m = Mundo::novo(true);
    frio_fora_do_ar(&mut m);
    let dominio = Dominio::de_json(&dominio_da_compra().to_string()).unwrap();
    let particoes = BTreeMap::from([("banco".to_string(), 1), ("marketplace".to_string(), 1)]);
    let opcoes = Opcoes {
        limite_de_segmento: LIMITE,
        frio: Some(m.frio.clone()),
        ..Opcoes::default()
    };
    let reaberto = Ecossistema::abrir(&m.morno, dominio, particoes, Box::new(|| 0), opcoes);
    assert!(reaberto.is_err());
    let _ = fs::remove_dir_all(m.frio.with_extension("fora"));
}
