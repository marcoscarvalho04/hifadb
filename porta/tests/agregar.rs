//! Spec 46-agregar-pela-porta, critérios C1, C2, C9, C12 e C13.

mod comum;

use std::fs;
use std::time::{Duration, Instant};

use comum::*;
use porta::Participante;
use serde_json::{Value, json};

fn dominio() -> Value {
    json!({"relacoes": [
            {"nome": "gasto", "significado": "gasto", "tipo": {"quantia": "BRL"}, "dona": "banco",
             "perfil_de_uso": "quente_pontual"},
            {"nome": "nome", "significado": "nome", "tipo": "texto", "dona": "banco"}],
           "tipos": [
            {"nome": "gastar", "fonte": "banco", "papeis": ["cliente"], "ancora": "cliente",
             "permissao": {"texto": "Teste.", "autores": ["sistema:banco"], "proposito": "registrar"},
             "efeitos": [{"papel": "cliente", "relacao": "gasto", "operacao": "+=", "campo": "v"}]}],
           "propositos": {"consultar": ["comum"], "outro": ["comum"]}})
}

/// Uma fonte de duas partições, para as entidades caírem nas duas.
fn ambiente() -> Ambiente {
    Ambiente::com(|c| {
        let arquivo = c.dominio.with_file_name("dominio-agregar.json");
        fs::write(&arquivo, dominio().to_string()).unwrap();
        c.dominio = arquivo;
        c.particoes = [("banco".to_string(), 2)].into();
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

fn gastar(c: &mut Cliente, cliente: &str, reais: i64) {
    let corpo = json!({"tipo": "gastar", "papeis": {"cliente": cliente},
        "dados": {"v": {"t": "quantia", "q": reais, "u": "BRL"}}, "autor": "sistema:banco", "proposito": "registrar"});
    let (status, r) = c.pedir("POST", "/escrever", Some("t-banco"), Some(&corpo));
    assert_eq!(status, 200, "{r}");
}

fn agregar(c: &mut Cliente, consulta: &str) -> (u16, Value) {
    c.pedir(
        "GET",
        &format!("/agregar?proposito=consultar&{consulta}"),
        Some("t-banco"),
        None,
    )
}

fn em_dia(c: &mut Cliente) {
    let prazo = Instant::now() + Duration::from_secs(10);
    loop {
        let (_, saude) = c.pedir("GET", "/saude", Some("t-banco"), None);
        if saude["atraso"]["colunar"].as_u64().expect("atraso.colunar") == 0 {
            return;
        }
        assert!(
            Instant::now() < prazo,
            "a colunar não alcançou o fluxo: {saude}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn povoar(n: i64) -> (Ambiente, Cliente) {
    let a = ambiente();
    let mut c = a.cliente();
    for i in 0..n {
        gastar(&mut c, &format!("cliente:{i}"), 10 * (i + 1));
    }
    em_dia(&mut c);
    (a, c)
}

#[test]
fn c1_c2_as_duas_particoes_e_o_atraso() {
    let (a, mut c) = povoar(20);
    let (status, r) = agregar(&mut c, "relacao=gasto&maximo=100");
    assert_eq!(status, 200, "{r}");
    assert_eq!(r["total"]["entidades"], json!(20));
    let partes: std::collections::BTreeSet<u32> = (0..20)
        .map(|i| nucleo::indice_da_particao(&format!("cliente:{i}"), 2))
        .collect();
    assert_eq!(
        partes.len(),
        2,
        "o teste precisa de entidades nas duas partições"
    );
    drop(a);
}

#[test]
fn c9_maximo_e_cortado() {
    let (_a, mut c) = povoar(5);
    let (_, r) = agregar(&mut c, "relacao=gasto&ordem=valor&maximo=2");
    assert_eq!(r["entidades"].as_array().unwrap().len(), 2);
    assert_eq!(r["entidades"][0]["entidade"], json!("cliente:4"));
    assert_eq!(
        r["entidades"][0]["ultimo"],
        json!({"t": "quantia", "q": 50, "u": "BRL"})
    );
    assert_eq!(r["cortado"], json!(true));
    assert_eq!(r["total"]["soma"]["BRL"], json!(150));
    let (_, r) = agregar(&mut c, "relacao=gasto");
    assert_eq!(r["entidades"].as_array().unwrap().len(), 5);
    assert_eq!(r["cortado"], json!(false));
}

#[test]
fn c12_relacao_fora_da_colunar() {
    let (_a, mut c) = povoar(1);
    let (status, r) = agregar(&mut c, "relacao=nome");
    assert_eq!(status, 400);
    let erro = r["erro"].as_str().unwrap();
    assert!(
        erro.contains("quente_pontual") && erro.contains("historico_analitico"),
        "{r}"
    );
}

#[test]
fn c13_sem_token_ou_sem_proposito() {
    let (_a, mut c) = povoar(1);
    let (status, _) = c.pedir(
        "GET",
        "/agregar?proposito=consultar&relacao=gasto",
        None,
        None,
    );
    assert_eq!(status, 401);
    let (status, _) = c.pedir(
        "GET",
        "/agregar?proposito=outro&relacao=gasto",
        Some("t-banco"),
        None,
    );
    assert_eq!(status, 403);
}
