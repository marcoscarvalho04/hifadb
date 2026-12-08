//! Spec 44-achar-pelo-nome, critérios C7 a C11, pela porta.

mod comum;

use std::fs;
use std::time::{Duration, Instant};

use comum::*;
use porta::Participante;
use serde_json::{Value, json};

fn dominio() -> Value {
    let rel =
        |nome: &str| json!({"nome": nome, "significado": nome, "tipo": "texto", "dona": "banco"});
    let tipo = |nome: &str, relacao: &str| {
        json!({"nome": nome, "fonte": "banco", "papeis": ["cliente"], "ancora": "cliente",
               "permissao": {"texto": "Teste.", "autores": ["sistema:banco"], "proposito": "registrar"},
               "efeitos": [{"papel": "cliente", "relacao": relacao, "operacao": "=", "campo": "v"}]})
    };
    json!({"relacoes": [rel("nome"), rel("apelido")],
           "tipos": [tipo("nomear", "nome"), tipo("apelidar", "apelido")],
           "propositos": {"consultar": ["comum"], "outro": ["comum"]}})
}

fn ambiente() -> Ambiente {
    Ambiente::com(|c| {
        let arquivo = c.dominio.with_file_name("dominio-busca.json");
        fs::write(&arquivo, dominio().to_string()).unwrap();
        c.dominio = arquivo;
        c.participantes.insert(
            "t-banco".into(),
            Participante {
                nome: "sistema:banco".into(),
                propositos: ["consultar".to_string()].into(),
                replica: false,
            },
        );
    })
}

fn escrever(c: &mut Cliente, tipo: &str, cliente: &str, texto: &str) {
    let corpo = json!({"tipo": tipo, "papeis": {"cliente": cliente},
        "dados": {"v": {"t": "texto", "v": texto}}, "autor": "sistema:banco", "proposito": "registrar"});
    let (status, r) = c.pedir("POST", "/escrever", Some("t-banco"), Some(&corpo));
    assert_eq!(status, 200, "{r}");
}

fn atraso_da_busca(c: &mut Cliente) -> u64 {
    let (_, saude) = c.pedir("GET", "/saude", Some("t-banco"), None);
    saude["atraso"]["busca"].as_u64().expect("atraso.busca")
}

/// Espera a busca ler tudo: C10.
fn em_dia(c: &mut Cliente) {
    let prazo = Instant::now() + Duration::from_secs(10);
    while atraso_da_busca(c) > 0 {
        assert!(Instant::now() < prazo, "a busca não alcançou o fluxo");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn buscar(c: &mut Cliente, consulta: &str) -> (u16, Value) {
    c.pedir(
        "GET",
        &format!("/buscar?proposito=consultar&{consulta}"),
        Some("t-banco"),
        None,
    )
}

fn povoar() -> (Ambiente, Cliente) {
    let a = ambiente();
    let mut c = a.cliente();
    escrever(&mut c, "nomear", "cliente:1", "Acácio Favacho");
    escrever(&mut c, "nomear", "cliente:2", "Acácio Lima");
    escrever(&mut c, "apelidar", "cliente:3", "Acácio");
    em_dia(&mut c);
    (a, c)
}

#[test]
fn c7_achados_maximo_e_cortado() {
    let (_a, mut c) = povoar();
    let (status, r) = buscar(&mut c, "texto=acacio+favacho");
    assert_eq!(status, 200, "{r}");
    assert_eq!(
        r,
        json!({"achados": [{"entidade": "cliente:1", "relacao": "nome", "valor": "Acácio Favacho"}], "cortado": false})
    );
    let (_, r) = buscar(&mut c, "texto=ac%C3%A1cio&maximo=2");
    assert_eq!(r["achados"].as_array().unwrap().len(), 2);
    assert_eq!(r["cortado"], json!(true));
    let (_, r) = buscar(&mut c, "texto=acacio");
    assert_eq!(r["achados"].as_array().unwrap().len(), 3);
    assert_eq!(r["cortado"], json!(false));
}

#[test]
fn c8_so_pela_relacao_pedida() {
    let (_a, mut c) = povoar();
    let (_, r) = buscar(&mut c, "texto=acacio&relacao=apelido");
    assert_eq!(
        r["achados"],
        json!([{"entidade": "cliente:3", "relacao": "apelido", "valor": "Acácio"}])
    );
}

#[test]
fn c9_sem_token_ou_sem_proposito_e_recusado() {
    let (_a, mut c) = povoar();
    let (status, _) = c.pedir(
        "GET",
        "/buscar?proposito=consultar&texto=acacio",
        None,
        None,
    );
    assert_eq!(status, 401);
    let (status, _) = c.pedir(
        "GET",
        "/buscar?proposito=outro&texto=acacio",
        Some("t-banco"),
        None,
    );
    assert_eq!(status, 403);
}

#[test]
fn c10_atraso_da_busca_chega_a_zero() {
    let a = ambiente();
    let mut c = a.cliente();
    for i in 0..50 {
        escrever(
            &mut c,
            "nomear",
            &format!("cliente:{i}"),
            &format!("Nome {i}"),
        );
    }
    em_dia(&mut c);
    assert_eq!(atraso_da_busca(&mut c), 0);
    let (_, r) = buscar(&mut c, "texto=nome+49");
    assert_eq!(r["achados"][0]["entidade"], json!("cliente:49"));
}

#[test]
fn c11_travessia_diz_quando_a_origem_nao_tem_ligacoes() {
    let (_a, mut c) = povoar();
    let prazo = Instant::now() + Duration::from_secs(10);
    let travessia = |c: &mut Cliente, origem: &str| {
        let corpo = json!({"origem": origem, "proposito": "consultar", "saltos": 1});
        let (status, r) = c.pedir("POST", "/atravessar", Some("t-banco"), Some(&corpo));
        assert_eq!(status, 200, "{r}");
        r["origem_sem_ligacoes"].clone()
    };
    while travessia(&mut c, "cliente:1") != json!(false) {
        assert!(Instant::now() < prazo, "a vizinhança não alcançou o fluxo");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(travessia(&mut c, "cliente:Acácio Favacho"), json!(true));
}
