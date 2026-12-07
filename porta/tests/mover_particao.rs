//! Spec 38-mover-particao: uma partição passa de um nó para outro sem parar nenhum nó.

mod comum;
mod varios_nos;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use comum::*;
use nucleo::indice_da_particao;
use serde_json::{Value, json};
use varios_nos::*;

const BANCO: u32 = 2;

/// Um cartão na partição `indice` do banco.
fn cartao_em(indice: u32, n: usize) -> String {
    (0..)
        .map(|i| format!("cartao:{i}"))
        .filter(|c| indice_da_particao(c, BANCO) == indice)
        .nth(n)
        .unwrap()
}

/// A partição que muda (a de `cartao:0`) e a outra do banco.
fn particoes() -> (u32, u32) {
    let movida = indice_da_particao("cartao:0", BANCO);
    (movida, 1 - movida)
}

fn movida() -> String {
    format!("banco/p{}", particoes().0)
}

type Mapa<'a> = Vec<(&'a str, &'a str, Vec<String>)>;

/// O nó `este` de um mapa em que A tem o banco, o marketplace e o cartório.
fn subir(este: &str, mapa: &Mapa, replicas: &[(&str, &str)]) -> Ambiente {
    let partes: Vec<Vec<&str>> = mapa
        .iter()
        .map(|(_, _, ps)| ps.iter().map(String::as_str).collect())
        .collect();
    let linhas: Vec<(&str, &str, &[&str])> = mapa
        .iter()
        .zip(&partes)
        .map(|((nome, endereco, _), ps)| (*nome, *endereco, ps.as_slice()))
        .collect();
    no_com(
        este,
        &dominio_da_compra(),
        &[("banco", BANCO), ("marketplace", 1), ("cartorio", 1)],
        &linhas,
        replicas,
        |_| {},
    )
}

fn tudo_em_a() -> Vec<String> {
    vec![
        "banco/p0".into(),
        "banco/p1".into(),
        "marketplace/p0".into(),
        "cartorio/p0".into(),
    ]
}

struct Trio {
    ea: String,
    eb: String,
    ec: String,
}

impl Trio {
    fn novo() -> Trio {
        Trio {
            ea: endereco_livre(),
            eb: endereco_livre(),
            ec: endereco_livre(),
        }
    }

    fn mapa(&self) -> Mapa<'_> {
        vec![
            ("a", self.ea.as_str(), tudo_em_a()),
            ("b", self.eb.as_str(), vec![]),
            ("c", self.ec.as_str(), vec![]),
        ]
    }

    fn subir(&self, este: &str) -> Ambiente {
        subir(este, &self.mapa(), &[])
    }
}

fn emitir(no: &Ambiente, cartao: &str) -> (u16, Value) {
    escrever(no, "t-emissor", &emissao(cartao, 100))
}

fn mover(no: &Ambiente, token: &str, particao: &str, para: &str) -> (u16, Value) {
    no.cliente().pedir(
        "POST",
        "/mover",
        Some(token),
        Some(&json!({"particao": particao, "para": para})),
    )
}

fn mapa_de(no: &Ambiente) -> Value {
    let (status, corpo) = no
        .cliente()
        .pedir("GET", "/mapa", Some(TOKEN_DOS_NOS), None);
    assert_eq!(status, 200, "{corpo}");
    corpo
}

/// As entradas da partição no nó, pelo fluxo.
fn fluxo(no: &Ambiente, particao: &str) -> Vec<Value> {
    let (fonte, indice) = particao.split_once("/p").unwrap();
    let (status, corpo) = no.cliente().pedir(
        "GET",
        &format!("/fluxo?fonte={fonte}&indice={indice}&desde=0&maximo=10000"),
        Some(TOKEN_DOS_NOS),
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["entradas"].as_array().unwrap().clone()
}

fn posicao(id: &str) -> u64 {
    id.rsplit('/').next().unwrap().parse().unwrap()
}

/// A e B, com `n` cartões emitidos em A na partição que muda, e a partição movida para B.
fn movida_para_b(trio: &Trio, n: usize) -> (Ambiente, Ambiente, Vec<Value>) {
    let a = trio.subir("a");
    let b = trio.subir("b");
    for i in 0..n {
        let (status, corpo) = emitir(&a, &cartao_em(particoes().0, i));
        assert_eq!(status, 200, "{corpo}");
    }
    let antes = fluxo(&a, &movida());
    let (status, corpo) = mover(&a, TOKEN_DOS_NOS, &movida(), "b");
    assert_eq!(status, 200, "{corpo}");
    (a, b, antes)
}

#[test]
fn c1_mover_so_com_o_token_dos_nos() {
    let trio = Trio::novo();
    let a = trio.subir("a");
    let _b = trio.subir("b");
    let (status, corpo) = mover(&a, "t-emissor", &movida(), "b");
    assert_eq!(status, 403, "{corpo}");
    assert_eq!(mapa_de(&a)["versao"], 0);
}

#[test]
fn c2_b_tem_as_entradas_de_a_nas_mesmas_posicoes() {
    let trio = Trio::novo();
    let (_a, b, antes) = movida_para_b(&trio, 20);
    assert_eq!(antes.len(), 20);
    assert_eq!(fluxo(&b, &movida()), antes);
}

#[test]
fn c3_a_primeira_escrita_depois_de_mover_e_de_b_na_posicao_seguinte() {
    let trio = Trio::novo();
    let (_a, b, antes) = movida_para_b(&trio, 5);
    let ultima = posicao(antes.last().unwrap()["id"].as_str().unwrap());
    let (status, corpo) = emitir(&b, &cartao_em(particoes().0, 5));
    assert_eq!(status, 200, "{corpo}");
    let id = corpo["id"].as_str().unwrap();
    assert!(id.starts_with(&format!("{}/", movida())), "{id}");
    assert_eq!(posicao(id), ultima + 1);
    assert_eq!(fluxo(&b, &movida()).len(), 6);
}

/// (instante, status, corpo) de cada escrita.
type Respostas = Vec<(Instant, u16, Value)>;

/// Escreve sem parar até `parar`, guardando (instante, status, corpo) de cada escrita.
fn escritor(no: &Ambiente, indice: u32, parar: &AtomicBool) -> Respostas {
    let mut respostas = Vec::new();
    let mut cliente = no.cliente();
    let mut n = 1_000;
    while !parar.load(Ordering::SeqCst) {
        let a = emissao(&cartao_em(indice, n), 100);
        let (status, corpo) = cliente.pedir("POST", "/escrever", Some("t-emissor"), Some(&a));
        respostas.push((Instant::now(), status, corpo));
        n += 1;
    }
    respostas
}

/// C4 e C5: dois escritores em A durante a mudança, um na partição que muda e outro na outra.
fn mudanca_com_escritores() -> (Ambiente, Ambiente, Respostas, Respostas) {
    let trio = Trio::novo();
    let a = trio.subir("a");
    let b = trio.subir("b");
    for i in 0..200 {
        assert_eq!(emitir(&a, &cartao_em(particoes().0, i)).0, 200);
    }
    let parar = Arc::new(AtomicBool::new(false));
    let (na_movida, na_outra) = thread::scope(|escopo| {
        let na_movida = escopo.spawn(|| escritor(&a, particoes().0, &parar));
        let outra = escopo.spawn(|| escritor(&a, particoes().1, &parar));
        thread::sleep(Duration::from_millis(200));
        let (status, corpo) = mover(&a, TOKEN_DOS_NOS, &movida(), "b");
        assert_eq!(status, 200, "{corpo}");
        thread::sleep(Duration::from_millis(300));
        parar.store(true, Ordering::SeqCst);
        (na_movida.join().unwrap(), outra.join().unwrap())
    });
    (a, b, na_movida, na_outra)
}

#[test]
fn c4_as_outras_particoes_seguem_aceitas_durante_a_mudanca() {
    let (_a, _b, _, na_outra) = mudanca_com_escritores();
    assert!(!na_outra.is_empty());
    for (_, status, corpo) in &na_outra {
        assert_eq!(*status, 200, "{corpo}");
    }
}

#[test]
fn c5_a_particao_que_muda_responde_200_ou_503_numa_janela_curta() {
    let (_a, b, na_movida, _) = mudanca_com_escritores();
    for (_, status, corpo) in &na_movida {
        assert!(*status == 200 || *status == 503, "{status} {corpo}");
    }
    let indisponiveis: Vec<Instant> = na_movida
        .iter()
        .filter(|(_, s, _)| *s == 503)
        .map(|(t, _, _)| *t)
        .collect();
    if let (Some(primeira), Some(ultima)) = (indisponiveis.first(), indisponiveis.last()) {
        let janela = *ultima - *primeira;
        assert!(janela < Duration::from_secs(1), "{janela:?}");
    }
    let em_b: std::collections::BTreeSet<String> = fluxo(&b, &movida())
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect();
    let aceitas: Vec<&str> = na_movida
        .iter()
        .filter(|(_, s, _)| *s == 200)
        .map(|(_, _, c)| c["id"].as_str().unwrap())
        .collect();
    assert!(!aceitas.is_empty());
    for id in aceitas {
        assert!(em_b.contains(id), "{id} aceita e ausente em B");
    }
}

#[test]
fn c6_escrita_mandada_a_a_depois_de_mover_vai_a_b() {
    let trio = Trio::novo();
    let (a, b, antes) = movida_para_b(&trio, 3);
    let (status, corpo) = emitir(&a, &cartao_em(particoes().0, 3));
    assert_eq!(status, 200, "{corpo}");
    let em_b = fluxo(&b, &movida());
    assert_eq!(em_b.len(), antes.len() + 1);
    assert_eq!(em_b.last().unwrap()["id"], corpo["id"]);
}

#[test]
fn c7_um_no_com_o_mapa_velho_leva_a_escrita_a_b_e_adota_o_mapa_novo() {
    let trio = Trio::novo();
    let (_a, b, antes) = movida_para_b(&trio, 3);
    // C sobe depois da mudança, com o mapa da configuração: a versão 0.
    let c = trio.subir("c");
    assert_eq!(mapa_de(&c)["versao"], 0);
    let (status, corpo) = emitir(&c, &cartao_em(particoes().0, 3));
    assert_eq!(status, 200, "{corpo}");
    let em_b = fluxo(&b, &movida());
    assert_eq!(em_b.len(), antes.len() + 1);
    assert_eq!(em_b.last().unwrap()["id"], corpo["id"]);
    assert_eq!(mapa_de(&c)["versao"], 1);
}

#[test]
fn c8_a_e_b_reiniciados_sobem_com_o_mapa_novo() {
    let trio = Trio::novo();
    let (mut a, mut b, antes) = movida_para_b(&trio, 3);
    a.reabrir();
    b.reabrir();
    for no in [&a, &b] {
        let mapa = mapa_de(no);
        assert_eq!(mapa["versao"], 1);
        let de_b: Vec<&str> = mapa["mapa"]["b"]["particoes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        assert_eq!(de_b, vec![movida().as_str()]);
    }
    assert_eq!(fluxo(&b, &movida()), antes);
    // A, reiniciado, leva a escrita da partição a B.
    let (status, corpo) = emitir(&a, &cartao_em(particoes().0, 3));
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(fluxo(&b, &movida()).len(), antes.len() + 1);
}

#[test]
fn c9_mapa_de_versao_que_nao_e_maior_e_recusado() {
    let trio = Trio::novo();
    let (a, _b, _) = movida_para_b(&trio, 1);
    let antes = mapa_de(&a);
    assert_eq!(antes["versao"], 1);
    for versao in [0, 1] {
        let mut velho = antes.clone();
        velho["versao"] = json!(versao);
        velho["mapa"]["a"]["particoes"] = json!(tudo_em_a());
        velho["mapa"]["b"]["particoes"] = json!([]);
        let (status, corpo) = a
            .cliente()
            .pedir("POST", "/mapa", Some(TOKEN_DOS_NOS), Some(&velho));
        assert_eq!(status, 409, "{corpo}");
        assert_eq!(mapa_de(&a), antes);
    }
}

/// O mapa não muda e a partição segue aceitando escritas em A.
fn nada_mudou(a: &Ambiente, n: usize) {
    assert_eq!(mapa_de(a)["versao"], 0);
    let (status, corpo) = emitir(a, &cartao_em(particoes().0, n));
    assert_eq!(status, 200, "{corpo}");
    assert!(
        corpo["id"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{}/", movida()))
    );
}

#[test]
fn c10_mover_recusa_sem_mudar_nada() {
    let (ea, eb, ec) = (endereco_livre(), endereco_livre(), endereco_livre());
    // B tem o marketplace e uma réplica; C não tem réplica.
    let mapa: Mapa = vec![
        (
            "a",
            ea.as_str(),
            vec!["banco/p0".into(), "banco/p1".into(), "cartorio/p0".into()],
        ),
        ("b", eb.as_str(), vec!["marketplace/p0".into()]),
        ("c", ec.as_str(), vec![]),
    ];
    let replica_de_b = endereco_livre();
    let a = subir("a", &mapa, &[("b", replica_de_b.as_str())]);
    let m = movida();
    let casos = [
        ("marketplace/p0", "c", 409),
        (m.as_str(), "z", 400),
        ("cartorio/p0", "c", 400),
        (m.as_str(), "b", 400),
    ];
    for (i, (particao, para, esperado)) in casos.into_iter().enumerate() {
        let (status, corpo) = mover(&a, TOKEN_DOS_NOS, particao, para);
        assert_eq!(status, esperado, "{particao} -> {para}: {corpo}");
        nada_mudou(&a, i);
    }
    drop(a);

    // A origem com réplica.
    let (ea, ec) = (endereco_livre(), endereco_livre());
    let replica_de_a = endereco_livre();
    let mapa: Mapa = vec![("a", ea.as_str(), tudo_em_a()), ("c", ec.as_str(), vec![])];
    let a = subir("a", &mapa, &[("a", replica_de_a.as_str())]);
    let (status, corpo) = mover(&a, TOKEN_DOS_NOS, &movida(), "c");
    assert_eq!(status, 400, "{corpo}");
    nada_mudou(&a, 10);
}

#[test]
fn c11_destino_parado_responde_503_e_a_segue_aceitando() {
    let trio = Trio::novo();
    let a = trio.subir("a");
    // B está no mapa e não sobe.
    let (status, corpo) = mover(&a, TOKEN_DOS_NOS, &movida(), "b");
    assert_eq!(status, 503, "{corpo}");
    nada_mudou(&a, 0);
}
