//! Spec 28-leitores-entre-nos: vizinhança, avisos e consulta enxergando as partições de outro nó.
//!
//! O nó A tem `marketplace/p0`; o nó B, `banco/p0`. Na ordem das partições, a de B vem primeiro: um leitor que parasse
//! na partição de um nó fora do ar não chegaria às de A.

mod comum;
mod varios_nos;

use std::thread;
use std::time::{Duration, Instant};

use comum::*;
use serde_json::{Value, json};
use varios_nos::*;

const TOTAIS: [(&str, u32); 2] = [("banco", 1), ("marketplace", 1)];

fn no_da_compra(este: &str, ea: &str, eb: &str) -> Ambiente {
    no(
        este,
        &dominio_da_compra(),
        &TOTAIS,
        &[("a", ea, &["marketplace/p0"]), ("b", eb, &["banco/p0"])],
    )
}

struct Par {
    a: Ambiente,
    b: Ambiente,
}

fn par() -> Par {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    Par {
        a: no_da_compra("a", &ea, &eb),
        b: no_da_compra("b", &ea, &eb),
    }
}

/// O cartão emitido e a reserva, no banco (nó B); o pedido que cita a reserva, no marketplace (nó A).
fn compra(par: &Par) {
    let emissao = json!({"tipo": "emissao", "papeis": {"cartao": CARTAO}, "dados": {"limite": brl(5000)},
                         "autor": "sistema:emissor", "proposito": "emitir_cartao"});
    assert_eq!(escrever(&par.b, "t-emissor", &emissao).0, 200);
    assert_eq!(
        escrever(&par.b, "t-autorizador", &reserva_da_compra(600_000)).0,
        200
    );
    assert_eq!(escrever(&par.a, "t-checkout", &pedido_da_compra()).0, 200);
}

fn atravessar(no: &Ambiente, detalhe: bool) -> (u16, Value) {
    let pedido = json!({"origem": PEDIDO_DA_COMPRA, "proposito": "atendimento", "saltos": 3,
                        "detalhe": detalhe});
    no.cliente()
        .pedir("POST", "/atravessar", Some("t-risco"), Some(&pedido))
}

/// Espera a travessia, mandada ao nó A, chegar ao cartão, que só os acontecimentos do nó B citam.
fn travessia_ate_o_cartao(par: &Par, detalhe: bool) -> Value {
    esperar("a travessia chegar ao cartão", || {
        atravessar(&par.a, detalhe).1["entidades"]
            .get(CARTAO)
            .is_some()
    });
    let (status, corpo) = atravessar(&par.a, detalhe);
    assert_eq!(status, 200, "{corpo}");
    corpo
}

fn inscrever(no: &Ambiente, relacao: &str) {
    let inscricao = json!({"relacao": relacao, "proposito": "atendimento"});
    let (status, corpo) =
        no.cliente()
            .pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao));
    assert_eq!(status, 200, "{corpo}");
}

fn avisos(no: &Ambiente, esperar_ms: u64) -> Vec<Value> {
    let (status, corpo) = no.cliente().pedir(
        "GET",
        &format!("/avisos?desde=0&esperar={esperar_ms}"),
        Some("t-risco"),
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["avisos"].as_array().unwrap().clone()
}

fn tem_aviso(avisos: &[Value], entidade: &str, relacao: &str) -> bool {
    avisos
        .iter()
        .any(|a| a["entidade"] == entidade && a["relacao"] == relacao)
}

#[test]
fn c1_travessia_em_a_chega_ao_que_so_b_cita() {
    let par = par();
    compra(&par);
    let corpo = travessia_ate_o_cartao(&par, false);
    assert!(corpo["entidades"].get(RESERVA).is_some(), "{corpo}");
}

#[test]
fn c2_detalhe_traz_a_entrada_de_b() {
    let par = par();
    compra(&par);
    let corpo = travessia_ate_o_cartao(&par, true);
    let ids: Vec<&str> = corpo["detalhe"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"banco/p0/2"), "{ids:?}");
}

#[test]
fn c3_frescor_tem_as_particoes_dos_dois_nos() {
    let par = par();
    compra(&par);
    let corpo = travessia_ate_o_cartao(&par, false);
    let marcas: Vec<(String, u64)> = corpo["frescor"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                format!("{}/p{}", m["fonte"].as_str().unwrap(), m["indice"]),
                m["posicao"].as_u64().unwrap(),
            )
        })
        .collect();
    assert!(marcas.contains(&("banco/p0".into(), 2)), "{marcas:?}");
    assert!(marcas.contains(&("marketplace/p0".into(), 1)), "{marcas:?}");
}

#[test]
fn c4_inscrito_em_a_recebe_mudanca_de_b() {
    let par = par();
    inscrever(&par.a, "limite_disponivel");
    compra(&par);
    esperar("o aviso do limite gravado em B", || {
        tem_aviso(&avisos(&par.a, 0), CARTAO, "limite_disponivel")
    });
}

#[test]
fn c5_espera_aberta_volta_com_o_aviso_de_b() {
    let par = par();
    inscrever(&par.a, "limite_disponivel");
    let alvo = par.a.endereco();
    let inicio = Instant::now();
    let espera = thread::spawn(move || {
        Cliente::novo(alvo).pedir(
            "GET",
            "/avisos?desde=0&esperar=10000",
            Some("t-risco"),
            None,
        )
    });
    thread::sleep(Duration::from_millis(200));
    compra(&par);
    let (status, corpo) = espera.join().unwrap();
    assert_eq!(status, 200, "{corpo}");
    assert!(
        tem_aviso(
            corpo["avisos"].as_array().unwrap(),
            CARTAO,
            "limite_disponivel"
        ),
        "{corpo}"
    );
    assert!(
        inicio.elapsed() < Duration::from_secs(10),
        "{:?}",
        inicio.elapsed()
    );
}

#[test]
fn c6_mudanca_em_b_com_a_parado_chega_depois() {
    let mut par = par();
    inscrever(&par.a, "limite_disponivel");
    par.a.porta.take().unwrap().parar();
    let emissao = json!({"tipo": "emissao", "papeis": {"cartao": CARTAO}, "dados": {"limite": brl(70)},
                         "autor": "sistema:emissor", "proposito": "emitir_cartao"});
    assert_eq!(escrever(&par.b, "t-emissor", &emissao).0, 200);
    par.a.porta = Some(porta::Porta::iniciar(par.a.configuracao.clone()).unwrap());
    esperar("o aviso gravado em B com A parado", || {
        tem_aviso(&avisos(&par.a, 0), CARTAO, "limite_disponivel")
    });
}

#[test]
fn c7_com_b_parado_os_avisos_de_a_continuam() {
    let mut par = par();
    inscrever(&par.a, "pedido_vigente");
    par.b.porta.take().unwrap().parar();
    assert_eq!(escrever(&par.a, "t-checkout", &pedido_da_compra()).0, 200);
    esperar("o aviso do pedido gravado em A", || {
        tem_aviso(&avisos(&par.a, 0), PEDIDO_DA_COMPRA, "pedido_vigente")
    });
}

/// O nó A com o nó B mudo, e o pedido gravado em A.
fn a_com_b_mudo(mudo: &Mudo) -> Ambiente {
    let a = no_da_compra("a", &endereco_livre(), &mudo.endereco);
    assert_eq!(escrever(&a, "t-checkout", &pedido_da_compra()).0, 200);
    // Deixa os leitores de A tentarem o nó B pelo menos uma vez.
    thread::sleep(Duration::from_millis(300));
    a
}

#[test]
fn c8_com_b_mudo_a_atravessa_em_menos_de_2_s() {
    let mudo = Mudo::novo();
    let a = a_com_b_mudo(&mudo);
    // Mais de uma janela de recuo (5 s): o nó A volta a perguntar ao nó B no meio delas.
    let fim = Instant::now() + Duration::from_secs(12);
    while Instant::now() < fim {
        thread::sleep(Duration::from_millis(400));
        let inicio = Instant::now();
        let (status, corpo) = atravessar(&a, false);
        assert_eq!(status, 200, "{corpo}");
        assert!(
            inicio.elapsed() < Duration::from_secs(2),
            "{:?}",
            inicio.elapsed()
        );
    }
    drop(mudo);
    drop(a);
}

#[test]
fn c9_com_b_mudo_a_escreve_em_menos_de_1_s() {
    let mudo = Mudo::novo();
    let a = a_com_b_mudo(&mudo);
    let outro = json!({"tipo": "pedido_criado",
                       "papeis": {"pedido": "pedido:2", "comprador": "pessoa:Ana", "loja": "loja:1", "reserva": RESERVA},
                       "dados": {"vigente": {"t": "booleano", "v": true}},
                       "autor": "sistema:checkout", "proposito": "concluir_compra"});
    let inicio = Instant::now();
    let (status, corpo) = escrever(&a, "t-checkout", &outro);
    assert_eq!(status, 200, "{corpo}");
    assert!(
        inicio.elapsed() < Duration::from_secs(1),
        "{:?}",
        inicio.elapsed()
    );
    drop(mudo);
    drop(a);
}
