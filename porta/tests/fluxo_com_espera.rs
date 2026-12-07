//! Spec 34-replica-com-espera-longa, critérios C1 a C6: o pedido de fluxo que espera entrada nova, e a réplica que
//! puxa cada partição por conta própria.

mod comum;

use std::thread;
use std::time::{Duration, Instant};

use comum::*;
use porta::http::Cliente as Chamador;
use porta::{Configuracao, Origem, Participante};
use serde_json::{Value, json};

fn com_replica_autorizada(c: &mut Configuracao) {
    c.participantes.insert(
        "t-replica".into(),
        Participante {
            nome: "sistema:replica".into(),
            propositos: Default::default(),
            replica: true,
        },
    );
}

fn decisor() -> Ambiente {
    Ambiente::com(com_replica_autorizada)
}

/// Um pedido de fluxo de `banco/p0` a partir de `desde`, como a réplica faz. Devolve a resposta e quanto levou.
fn fluxo(a: &Ambiente, desde: u64, esperar: Option<u64>) -> (Value, Duration) {
    let esperar = esperar
        .map(|ms| format!("&esperar={ms}"))
        .unwrap_or_default();
    let alvo = format!("/fluxo?fonte=banco&indice=0&desde={desde}{esperar}");
    let inicio = Instant::now();
    let (status, corpo) = Chamador::novo()
        .chamar(
            &a.endereco().to_string(),
            "GET",
            &alvo,
            "t-replica",
            None,
            Duration::from_secs(10),
        )
        .unwrap();
    assert_eq!(status, 200, "{corpo}");
    (corpo, inicio.elapsed())
}

fn emitir(a: &Ambiente, reais: i64) -> (u16, Value) {
    a.cliente().pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, reais)),
    )
}

fn total(corpo: &Value) -> u64 {
    corpo["total"].as_u64().unwrap()
}

#[test]
fn c1_pedido_que_espera_volta_com_a_primeira_entrada_nova() {
    let a = decisor();
    assert_eq!(emitir(&a, 1).0, 200);
    let (antes, _) = fluxo(&a, 0, None);
    let desde = total(&antes);
    thread::scope(|escopo| {
        let esperando = escopo.spawn(|| fluxo(&a, desde, Some(3_000)));
        thread::sleep(Duration::from_millis(300));
        assert_eq!(emitir(&a, 2).0, 200);
        let (corpo, levou) = esperando.join().unwrap();
        assert_eq!(corpo["entradas"].as_array().unwrap().len(), 1, "{corpo}");
        assert_eq!(total(&corpo), desde + 1);
        assert!(
            levou >= Duration::from_millis(300),
            "voltou antes da escrita: {levou:?}"
        );
        assert!(
            levou < Duration::from_millis(1_500),
            "esperou o prazo: {levou:?}"
        );
    });
}

#[test]
fn c2_sem_entrada_nova_volta_vazio_no_prazo() {
    let a = decisor();
    assert_eq!(emitir(&a, 1).0, 200);
    let (corpo, levou) = fluxo(&a, 1, Some(400));
    assert_eq!(corpo["entradas"], json!([]));
    assert_eq!(total(&corpo), 1);
    assert!(levou >= Duration::from_millis(400), "{levou:?}");
    assert!(levou < Duration::from_millis(1_500), "{levou:?}");
}

#[test]
fn c3_esperar_acima_de_5_s_e_limitado() {
    let a = decisor();
    let (corpo, levou) = fluxo(&a, 0, Some(60_000));
    assert_eq!(corpo["entradas"], json!([]));
    assert!(levou >= Duration::from_secs(5), "{levou:?}");
    assert!(levou < Duration::from_secs(7), "{levou:?}");
}

#[test]
fn c4_sem_esperar_responde_na_hora() {
    let a = decisor();
    let (corpo, levou) = fluxo(&a, 0, None);
    assert_eq!(corpo["entradas"], json!([]));
    assert!(levou < Duration::from_millis(300), "{levou:?}");
}

#[test]
fn c5_parar_responde_os_pedidos_abertos() {
    let mut a = decisor();
    let endereco = a.endereco().to_string();
    let esperando = thread::spawn(move || {
        let inicio = Instant::now();
        let _ = Chamador::novo().chamar(
            &endereco,
            "GET",
            "/fluxo?fonte=banco&indice=0&desde=0&esperar=5000",
            "t-replica",
            None,
            Duration::from_secs(10),
        );
        inicio.elapsed()
    });
    thread::sleep(Duration::from_millis(300));
    a.porta.take().unwrap().parar();
    let levou = esperando.join().unwrap();
    assert!(
        levou < Duration::from_secs(3),
        "o pedido ficou preso: {levou:?}"
    );
}

#[test]
fn c6_particao_sem_escrita_nao_atrasa_a_copia_das_outras() {
    // O decisor tem banco/p0 e marketplace/p0; só o banco recebe escritas, e cada uma espera a réplica.
    let decisor = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replicas_exigidas = 1;
    });
    let endereco = decisor.endereco().to_string();
    let _replica = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replica_de = Some(Origem {
            endereco,
            token: "t-replica".into(),
        });
    });
    // A primeira espera a réplica subir.
    let limite = Instant::now() + Duration::from_secs(10);
    while emitir(&decisor, 1).0 != 200 {
        assert!(Instant::now() < limite, "a réplica não chegou");
    }
    for reais in 2..=6 {
        let inicio = Instant::now();
        let (status, corpo) = emitir(&decisor, reais);
        assert_eq!(status, 200, "{corpo}");
        let levou = inicio.elapsed();
        assert!(
            levou < Duration::from_millis(500),
            "a escrita esperou a outra partição: {levou:?}"
        );
    }
}
