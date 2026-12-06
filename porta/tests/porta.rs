//! Spec 18-porta, critérios C1 a C15 (C7 em `examples/medir.rs`).

mod comum;

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use comum::*;
use serde_json::{Value, json};

#[test]
fn c1_porta_e_crate_proprio_e_o_nucleo_mantem_tres_dependencias() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let workspace = fs::read_to_string(raiz.join("Cargo.toml")).unwrap();
    assert!(workspace.contains("\"nucleo\"") && workspace.contains("\"porta\""));
    let nucleo = fs::read_to_string(raiz.join("nucleo/Cargo.toml")).unwrap();
    let dependencias = nucleo.split("[dependencies]").nth(1).unwrap();
    let nomes: Vec<&str> = dependencias
        .lines()
        .filter(|l| l.contains('='))
        .map(|l| l.split('=').next().unwrap().trim())
        .collect();
    assert_eq!(nomes, vec!["crc32fast", "serde", "serde_json"]);
}

#[test]
fn c2_sem_token_valido_e_401() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    assert_eq!(c.pedir("GET", "/saude", None, None).0, 401);
    assert_eq!(c.pedir("GET", "/saude", Some("inventado"), None).0, 401);
    assert_eq!(
        c.pedir("POST", "/escrever", None, Some(&emissao(CARTAO, 10)))
            .0,
        401
    );
}

#[test]
fn c3_escrever_em_nome_de_outro_e_403_e_nada_e_gravado() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let (status, _) = c.pedir(
        "POST",
        "/escrever",
        Some("t-risco"),
        Some(&emissao(CARTAO, 10)),
    );
    assert_eq!(status, 403);
    assert_eq!(ler(&mut c, CARTAO, "limite_disponivel"), Value::Null);
}

#[test]
fn c4_escrita_aceita_e_lida_em_seguida() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let (status, corpo) = c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 5000)),
    );
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo["aceita"], true);
    assert!(corpo["id"].as_str().unwrap().starts_with("banco/"));
    assert_eq!(ler(&mut c, CARTAO, "limite_disponivel"), brl(5000));
}

#[test]
fn c5_recusa_e_422_com_regra_e_motivo() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 100)),
    );
    let (status, corpo) = c.pedir(
        "POST",
        "/escrever",
        Some("t-autorizador"),
        Some(&reserva("r1", 500)),
    );
    assert_eq!(status, 422, "{corpo}");
    assert_eq!(corpo["aceita"], false);
    assert!(corpo["regra"].as_str().is_some_and(|r| !r.is_empty()));
    assert!(corpo["motivo"].as_str().is_some_and(|m| !m.is_empty()));
}

fn sincronizacoes_do_banco(c: &mut Cliente) -> u64 {
    let (_, saude) = c.pedir("GET", "/saude", Some("t-risco"), None);
    saude["particoes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["fonte"] == "banco")
        .unwrap()["sincronizacoes"]
        .as_u64()
        .unwrap()
}

#[test]
fn c6_chamadores_concorrentes_dividem_as_sincronizacoes() {
    let a = Ambiente::novo();
    let antes = sincronizacoes_do_banco(&mut a.cliente());
    let endereco = a.endereco();
    let chamadores: Vec<_> = (0..64)
        .map(|t| {
            thread::spawn(move || {
                let mut c = Cliente::novo(endereco);
                (0..20)
                    .filter(|i| {
                        let e = emissao(&format!("cartao:{t}-{i}"), 10);
                        c.pedir("POST", "/escrever", Some("t-emissor"), Some(&e)).0 == 200
                    })
                    .count() as u64
            })
        })
        .collect();
    let aceitas: u64 = chamadores.into_iter().map(|h| h.join().unwrap()).sum();
    let depois = sincronizacoes_do_banco(&mut a.cliente());
    assert_eq!(aceitas, 64 * 20);
    assert!(
        depois - antes < aceitas,
        "{} sincronizações para {aceitas} escritas",
        depois - antes
    );
}

#[test]
fn c8_atravessar_com_proposito_nao_concedido_e_403() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let pedido = json!({"origem": CARTAO, "proposito": "medico"});
    assert_eq!(
        c.pedir("POST", "/atravessar", Some("t-risco"), Some(&pedido))
            .0,
        403
    );
}

/// Espera, sem nenhuma outra chamada, até a vizinhança alcançar a escrita; devolve a travessia.
fn travessia_quando_alcancar(c: &mut Cliente, limite: Duration) -> Value {
    let inicio = Instant::now();
    loop {
        let pedido = json!({"origem": CARTAO, "proposito": "atendimento", "saltos": 1});
        let (status, corpo) = c.pedir("POST", "/atravessar", Some("t-risco"), Some(&pedido));
        assert_eq!(status, 200, "{corpo}");
        if !corpo["acontecimentos"].as_array().unwrap().is_empty() || inicio.elapsed() > limite {
            return corpo;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn c9_atravessar_devolve_entidades_acontecimentos_interrupcao_e_frescor() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 100)),
    );
    let corpo = travessia_quando_alcancar(&mut c, Duration::from_secs(2));
    assert_eq!(corpo["entidades"][CARTAO], 0);
    assert_eq!(corpo["acontecimentos"].as_array().unwrap().len(), 1);
    assert!(corpo.get("interrompida").is_some());
    assert!(!corpo["frescor"].as_array().unwrap().is_empty());
}

#[test]
fn c10_vizinhanca_e_avisos_alcancam_a_escrita_em_ate_um_segundo() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let inscricao = json!({"relacao": "limite_disponivel", "proposito": "atendimento"});
    assert_eq!(
        c.pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao))
            .0,
        200
    );
    let inicio = Instant::now();
    c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 100)),
    );
    let corpo = travessia_quando_alcancar(&mut c, Duration::from_secs(1));
    assert_eq!(
        corpo["acontecimentos"].as_array().unwrap().len(),
        1,
        "vizinhança"
    );
    let (_, avisos) = c.pedir("GET", "/avisos?desde=0&esperar=1000", Some("t-risco"), None);
    assert_eq!(avisos["avisos"].as_array().unwrap().len(), 1, "avisos");
    assert!(
        inicio.elapsed() <= Duration::from_secs(1),
        "{:?}",
        inicio.elapsed()
    );
}

#[test]
fn c11_avisos_com_a_conexao_aberta() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let inscricao = json!({"relacao": "limite_disponivel", "proposito": "atendimento"});
    c.pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao));
    // Sem aviso: lista vazia quando o prazo vence.
    let inicio = Instant::now();
    let (_, vazio) = c.pedir("GET", "/avisos?desde=0&esperar=300", Some("t-risco"), None);
    assert!(vazio["avisos"].as_array().unwrap().is_empty());
    assert!(inicio.elapsed() >= Duration::from_millis(300));
    // Com aviso: responde assim que ele chega, muito antes do prazo.
    let endereco = a.endereco();
    let esperando = thread::spawn(move || {
        let mut c = Cliente::novo(endereco);
        let inicio = Instant::now();
        let (_, corpo) = c.pedir(
            "GET",
            "/avisos?desde=0&esperar=10000",
            Some("t-risco"),
            None,
        );
        (corpo, inicio.elapsed())
    });
    thread::sleep(Duration::from_millis(200));
    c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 100)),
    );
    let (corpo, levou) = esperando.join().unwrap();
    assert_eq!(corpo["avisos"][0]["posicao"], 0);
    assert!(levou < Duration::from_secs(2), "{levou:?}");
}

#[test]
fn c12_inscricao_com_proposito_concedido_e_avisos_so_do_proprio() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let medica = json!({"relacao": "limite_disponivel", "proposito": "medico"});
    assert_eq!(
        c.pedir("POST", "/inscrever", Some("t-risco"), Some(&medica))
            .0,
        403
    );
    let inscricao = json!({"relacao": "limite_disponivel", "proposito": "atendimento"});
    c.pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao));
    c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 100)),
    );
    let (_, do_risco) = c.pedir("GET", "/avisos?desde=0&esperar=2000", Some("t-risco"), None);
    assert_eq!(do_risco["avisos"].as_array().unwrap().len(), 1);
    let (_, do_emissor) = c.pedir("GET", "/avisos?desde=0", Some("t-emissor"), None);
    assert!(do_emissor["avisos"].as_array().unwrap().is_empty());
}

#[test]
fn c13_malformado_400_rota_404_corpo_grande_413() {
    let a = Ambiente::novo();
    let (status, _) = a.cliente().cru(
        b"POST /escrever HTTP/1.1\r\nAuthorization: Bearer t-emissor\r\nContent-Length: 5\r\n\r\n{nao}",
    );
    assert_eq!(status, 400);
    assert_eq!(
        a.cliente().pedir("GET", "/nada", Some("t-emissor"), None).0,
        404
    );
    let (status, _) = a.cliente().cru(
        b"POST /escrever HTTP/1.1\r\nAuthorization: Bearer t-emissor\r\nContent-Length: 2000000\r\n\r\n",
    );
    assert_eq!(status, 413);
}

#[test]
fn c14_duas_chamadas_na_mesma_conexao() {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let (primeira, _) = c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 100)),
    );
    assert_eq!(primeira, 200);
    assert_eq!(ler(&mut c, CARTAO, "limite_disponivel"), brl(100));
}

#[test]
fn c15_parar_e_reabrir_mantem_o_que_foi_aceito() {
    let mut a = Ambiente::novo();
    let mut c = a.cliente();
    for i in 0..50 {
        let (status, _) = c.pedir(
            "POST",
            "/escrever",
            Some("t-emissor"),
            Some(&emissao(&format!("cartao:{i}"), i)),
        );
        assert_eq!(status, 200);
    }
    drop(c);
    a.reabrir();
    let mut c = a.cliente();
    for i in 0..50 {
        assert_eq!(
            ler(&mut c, &format!("cartao:{i}"), "limite_disponivel"),
            brl(i)
        );
    }
}

#[test]
fn c12_inscritos_de_nomes_parecidos_nao_se_confundem() {
    let mut a = Ambiente::novo();
    a.configuracao.participantes.insert(
        "t-risco-hifen".into(),
        porta::Participante {
            nome: "agente-risco".into(),
            propositos: ["atendimento".to_string()].into(),
            replica: false,
        },
    );
    a.reabrir();
    let mut c = a.cliente();
    let inscricao = json!({"relacao": "limite_disponivel", "proposito": "atendimento"});
    let (_, um) = c.pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao));
    let (_, outro) = c.pedir(
        "POST",
        "/inscrever",
        Some("t-risco-hifen"),
        Some(&inscricao),
    );
    assert_ne!(um["inscrito"], outro["inscrito"]);
}
