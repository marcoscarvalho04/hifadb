//! Spec 25-nos-e-roteamento: dois nós, A e B, com o banco dividido entre eles.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;

use comum::*;
use nucleo::indice_da_particao;
use porta::nos::{No, Nos};
use porta::{Configuracao, Porta};
use serde_json::{Value, json};

const TOKEN_DOS_NOS: &str = "t-nos";

/// Um endereço livre agora, para o mapa conhecer os dois nós antes de eles subirem.
fn endereco_livre() -> String {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string()
}

/// A tem banco/p0 e marketplace/p0; B tem banco/p1.
fn mapa(a: &str, b: &str) -> BTreeMap<String, No> {
    BTreeMap::from([
        (
            "a".to_string(),
            No {
                endereco: a.into(),
                particoes: vec!["banco/p0".into(), "marketplace/p0".into()],
                replicas: Vec::new(),
            },
        ),
        (
            "b".to_string(),
            No {
                endereco: b.into(),
                particoes: vec!["banco/p1".into()],
                replicas: Vec::new(),
            },
        ),
    ])
}

fn como_no(c: &mut Configuracao, este: &str, endereco: &str, mapa: BTreeMap<String, No>) {
    c.endereco = endereco.into();
    c.particoes.insert("banco".into(), 2);
    c.nos = Some(Nos {
        este: este.into(),
        token: TOKEN_DOS_NOS.into(),
        mapa,
    });
}

struct Par {
    a: Ambiente,
    b: Ambiente,
}

fn par() -> Par {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    let a = Ambiente::com(|c| como_no(c, "a", &ea, mapa(&ea, &eb)));
    let b = Ambiente::com(|c| como_no(c, "b", &eb, mapa(&ea, &eb)));
    Par { a, b }
}

/// Um cartão cuja partição no banco de duas partições é `indice`.
fn cartao_na(indice: u32) -> String {
    (0..)
        .map(|n| format!("cartao:{n}"))
        .find(|c| indice_da_particao(c, 2) == indice)
        .unwrap()
}

fn emitir(no: &Ambiente, cartao: &str, reais: i64) -> (u16, Value) {
    no.cliente().pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(cartao, reais)),
    )
}

fn saude(no: &Ambiente) -> Value {
    let (status, corpo) = no.cliente().pedir("GET", "/saude", Some("t-risco"), None);
    assert_eq!(status, 200, "{corpo}");
    corpo
}

/// As entradas da partição no `/saude` do nó, ou `None` se o nó não a lista.
fn entradas(no: &Ambiente, fonte: &str, indice: u32) -> Option<u64> {
    saude(no)["particoes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["fonte"] == fonte && p["indice"] == indice)
        .map(|p| p["entradas"].as_u64().unwrap())
}

/// A configuração de A com o mapa ajustado, para ver se a porta sobe.
fn iniciar_com_mapa(ajustar: impl FnOnce(&mut BTreeMap<String, No>)) -> String {
    let base = Ambiente::novo();
    let mut configuracao = base.configuracao.clone();
    configuracao.diretorio = base.diretorio.join("outro");
    let mut m = mapa("127.0.0.1:1", "127.0.0.1:2");
    ajustar(&mut m);
    como_no(&mut configuracao, "a", "127.0.0.1:0", m);
    match Porta::iniciar(configuracao) {
        Ok(_) => panic!("a porta subiu com um mapa inválido"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn c1_particao_sem_no_nao_sobe() {
    let erro = iniciar_com_mapa(|m| m.get_mut("b").unwrap().particoes.clear());
    assert!(erro.contains("banco/p1"), "{erro}");
}

#[test]
fn c2_particao_em_dois_nos_nao_sobe() {
    let erro = iniciar_com_mapa(|m| {
        m.get_mut("b")
            .unwrap()
            .particoes
            .push("marketplace/p0".into())
    });
    assert!(erro.contains("marketplace/p0"), "{erro}");
}

#[test]
fn c3_no_so_cria_as_suas_particoes() {
    let par = par();
    assert_eq!(emitir(&par.a, &cartao_na(0), 10).0, 200);
    assert_eq!(emitir(&par.a, &cartao_na(1), 10).0, 200);
    let banco_de = |no: &Ambiente| -> Vec<String> {
        fs::read_dir(no.configuracao.diretorio.join("banco"))
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let (a, b) = (banco_de(&par.a), banco_de(&par.b));
    assert!(a.iter().any(|n| n.starts_with("p0")), "{a:?}");
    assert!(!a.iter().any(|n| n.starts_with("p1")), "{a:?}");
    assert!(b.iter().any(|n| n.starts_with("p1")), "{b:?}");
    assert!(!b.iter().any(|n| n.starts_with("p0")), "{b:?}");
}

#[test]
fn c4_escrita_em_a_vai_para_a_particao_de_b() {
    let par = par();
    let (status, corpo) = emitir(&par.a, &cartao_na(1), 30);
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo["id"], json!("banco/p1/1"));
}

#[test]
fn c5_saude_de_cada_no_lista_so_as_suas() {
    let par = par();
    assert_eq!(emitir(&par.a, &cartao_na(1), 30).0, 200);
    assert_eq!(entradas(&par.b, "banco", 1), Some(1));
    assert_eq!(entradas(&par.a, "banco", 1), None);
    assert_eq!(saude(&par.b)["no"], json!("b"));
}

#[test]
fn c6_lote_misturado_volta_na_ordem() {
    let par = par();
    let lote = json!([
        emissao(&cartao_na(1), 1),
        emissao(&cartao_na(0), 2),
        emissao(&cartao_na(1), 3),
        {"tipo": "nao_existe", "papeis": {}, "autor": "sistema:emissor", "proposito": "x"},
        emissao(&cartao_na(0), 5),
    ]);
    let (status, corpo) = par
        .a
        .cliente()
        .pedir("POST", "/lote", Some("t-emissor"), Some(&lote));
    assert_eq!(status, 200, "{corpo}");
    let ids: Vec<Value> = corpo
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].clone())
        .collect();
    assert_eq!(
        ids,
        vec![
            json!("banco/p1/1"),
            json!("banco/p0/1"),
            json!("banco/p1/2"),
            Value::Null,
            json!("banco/p0/2"),
        ]
    );
    assert_eq!(corpo[3]["regra"], json!("tipo_desconhecido"));
}

#[test]
fn c7_ler_em_a_o_que_b_tem() {
    let par = par();
    let cartao = cartao_na(1);
    assert_eq!(emitir(&par.b, &cartao, 77).0, 200);
    assert_eq!(
        ler(&mut par.a.cliente(), &cartao, "limite_disponivel"),
        brl(77)
    );
}

#[test]
fn c8_por_que_em_a_o_que_b_tem() {
    let par = par();
    let cartao = cartao_na(1);
    assert_eq!(emitir(&par.b, &cartao, 77).0, 200);
    let (status, corpo) = par.a.cliente().pedir(
        "GET",
        &format!("/por-que?entidade={cartao}&relacao=limite_disponivel&proposito=atendimento"),
        Some("t-risco"),
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo["entrada"]["id"], json!("banco/p1/1"));
}

#[test]
fn c9_autor_alheio_e_403_e_b_nao_cresce() {
    let par = par();
    let (status, _) = par.a.cliente().pedir(
        "POST",
        "/escrever",
        Some("t-risco"),
        Some(&emissao(&cartao_na(1), 10)),
    );
    assert_eq!(status, 403);
    assert_eq!(entradas(&par.b, "banco", 1), Some(0));
}

#[test]
fn c10_proposito_nao_concedido_e_403() {
    let par = par();
    let (status, _) = par.a.cliente().pedir(
        "GET",
        &format!(
            "/ler?entidade={}&relacao=limite_disponivel&proposito=medico",
            cartao_na(1)
        ),
        Some("t-risco"),
        None,
    );
    assert_eq!(status, 403);
}

#[test]
fn c11_token_dos_nos_fora_do_dono_e_421() {
    let par = par();
    let (status, corpo) = par.a.cliente().pedir(
        "POST",
        "/lote",
        Some(TOKEN_DOS_NOS),
        Some(&json!([emissao(&cartao_na(1), 10)])),
    );
    assert_eq!(status, 421, "{corpo}");
    assert_eq!(corpo["no"], json!("b"));
    assert_eq!(entradas(&par.b, "banco", 1), Some(0));
    let (status, corpo) = par.b.cliente().pedir(
        "GET",
        &format!(
            "/ler?entidade={}&relacao=limite_disponivel&proposito=atendimento",
            cartao_na(0)
        ),
        Some(TOKEN_DOS_NOS),
        None,
    );
    assert_eq!(status, 421, "{corpo}");
    assert_eq!(corpo["no"], json!("a"));
}

#[test]
fn c12_dono_parado_e_503_com_o_no() {
    let mut par = par();
    par.b.porta.take().unwrap().parar();
    let (status, corpo) = emitir(&par.a, &cartao_na(1), 10);
    assert_eq!(status, 503, "{corpo}");
    assert_eq!(corpo["no"], json!("b"));
}

#[test]
fn c13_com_b_parado_a_aceita_as_suas() {
    let mut par = par();
    par.b.porta.take().unwrap().parar();
    let (status, corpo) = emitir(&par.a, &cartao_na(0), 10);
    assert_eq!(status, 200, "{corpo}");
}

#[test]
fn c14_tipo_desconhecido_e_ancora_ausente_sao_422() {
    let par = par();
    let desconhecido =
        json!({"tipo": "nao_existe", "papeis": {}, "autor": "sistema:emissor", "proposito": "x"});
    let mut sem_ancora = emissao(&cartao_na(1), 10);
    sem_ancora["papeis"] = json!({});
    for (acontecimento, regra) in [(desconhecido, "tipo_desconhecido"), (sem_ancora, "dados")] {
        let (status, corpo) =
            par.a
                .cliente()
                .pedir("POST", "/escrever", Some("t-emissor"), Some(&acontecimento));
        assert_eq!(status, 422, "{corpo}");
        assert_eq!(corpo["regra"], json!(regra));
    }
    assert_eq!(emitir(&par.a, &cartao_na(0), 10).0, 200);
}

#[test]
fn relacao_desconhecida_e_400_e_a_porta_segue() {
    let par = par();
    let (status, _) = par.a.cliente().pedir(
        "GET",
        "/ler?entidade=cartao:1&relacao=nao_existe&proposito=atendimento",
        Some("t-risco"),
        None,
    );
    assert_eq!(status, 400);
    assert_eq!(emitir(&par.a, &cartao_na(0), 10).0, 200);
}
