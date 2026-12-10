//! Spec 53-titulares-opacos, critérios C1 a C14: o identificador de uma pessoa só o cofre emite, e não diz quem ela é.

mod comum;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use comum::*;
use nucleo::Dominio;
use porta::nos::{No, Nos};
use porta::{Origem, Porta};
use serde_json::{Value, json};

fn emitir(a: &Ambiente, chave: &str) -> String {
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/titular",
        Some("t-loja"),
        Some(&json!({"tipo": "pessoa", "chave": chave, "proposito": "atendimento"})),
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["entidade"].as_str().unwrap().to_string()
}

fn esquecer(a: &Ambiente, titular: &str, finalidades: &[&str]) -> Value {
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/esquecer",
        Some("t-loja"),
        Some(
            &json!({"titular": titular, "finalidades": finalidades, "base": "pedido_do_titular",
                     "proposito": "esquecer"}),
        ),
    );
    assert_eq!(status, 200, "{corpo}");
    corpo
}

fn escrever(a: &Ambiente, acontecimento: &Value) -> (u16, Value) {
    a.cliente()
        .pedir("POST", "/escrever", Some("t-loja"), Some(acontecimento))
}

#[test]
fn c1_prefixo_de_titular_fora_da_regra_recusa_o_dominio() {
    let mut dominio = dominio_com_titulares();
    assert!(Dominio::de_json(&dominio.to_string()).is_ok());
    for ruim in ["Pessoa", "", "pessoa:"] {
        dominio["titulares"] = json!([ruim]);
        let erro = Dominio::de_json(&dominio.to_string()).unwrap_err();
        assert!(erro.contains(&format!("{ruim:?}")), "{ruim}: {erro}");
    }
}

#[test]
fn c2_emissao_devolve_entidade_opaca_do_tipo() {
    let a = ambiente_com_titulares(|_| {});
    let entidade = emitir(&a, "111.222.333-44");
    let hex = entidade.strip_prefix("pessoa:").expect("o prefixo do tipo");
    assert_eq!(hex.len(), 32, "{entidade}");
    assert!(
        hex.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "{entidade}"
    );
}

#[test]
fn c3_mesma_chave_mesma_entidade() {
    let a = ambiente_com_titulares(|_| {});
    assert_eq!(emitir(&a, "ana@exemplo"), emitir(&a, "ana@exemplo"));
}

#[test]
fn c4_chaves_diferentes_entidades_diferentes() {
    let a = ambiente_com_titulares(|_| {});
    assert_ne!(emitir(&a, "ana@exemplo"), emitir(&a, "bia@exemplo"));
}

#[test]
fn c5_a_emissao_sobrevive_a_reabertura() {
    let mut a = ambiente_com_titulares(|_| {});
    let antes = emitir(&a, "ana@exemplo");
    a.reabrir();
    assert_eq!(emitir(&a, "ana@exemplo"), antes);
}

#[test]
fn c6_tipo_que_nao_e_titular_e_400() {
    let a = ambiente_com_titulares(|_| {});
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/titular",
        Some("t-loja"),
        Some(&json!({"tipo": "loja", "chave": "x", "proposito": "atendimento"})),
    );
    assert_eq!(status, 400, "{corpo}");
    assert!(corpo["erro"].as_str().unwrap().contains("loja"), "{corpo}");
}

#[test]
fn c7_proposito_nao_concedido_e_403() {
    let a = ambiente_com_titulares(|_| {});
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/titular",
        Some("t-leitor"),
        Some(&json!({"tipo": "pessoa", "chave": "x", "proposito": "cobranca"})),
    );
    assert_eq!(status, 403, "{corpo}");
}

#[test]
fn c8_a_chave_natural_nao_vai_ao_disco() {
    let a = ambiente_com_titulares(|_| {});
    let chave = "cpf-secreto-913775";
    let pessoa = emitir(&a, chave);
    let (status, corpo) = escrever(&a, &pedido_de("pedido:1", &pessoa));
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(
        algum_arquivo_contem(&a.diretorio, chave.as_bytes()),
        None,
        "a chave natural apareceu no disco"
    );
}

#[test]
fn c9_entidade_de_titular_nao_emitida_e_recusada() {
    let a = ambiente_com_titulares(|_| {});
    let (status, corpo) = escrever(&a, &pedido_de("pedido:1", "pessoa:ANA SILVA"));
    assert_eq!(status, 422, "{corpo}");
    assert_eq!(corpo["regra"], json!("titular_nao_emitido"), "{corpo}");
    // O mesmo num dado do tipo referência.
    let indicado = json!({"tipo": "pedido_indicado", "papeis": {"pedido": "pedido:2"},
                          "dados": {"cliente": {"t": "referencia", "v": "pessoa:ANA SILVA"}},
                          "autor": "sistema:loja", "proposito": "vender"});
    let (status, corpo) = escrever(&a, &indicado);
    assert_eq!(status, 422, "{corpo}");
    assert_eq!(corpo["regra"], json!("titular_nao_emitido"), "{corpo}");
    // Num lote, só o acontecimento alheio é recusado.
    let pessoa = emitir(&a, "ana@exemplo");
    let lote = json!([
        pedido_de("pedido:3", "pessoa:ANA SILVA"),
        pedido_de("pedido:4", &pessoa)
    ]);
    let (status, corpo) = a
        .cliente()
        .pedir("POST", "/lote", Some("t-loja"), Some(&lote));
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo[0]["regra"], json!("titular_nao_emitido"), "{corpo}");
    assert_eq!(corpo[1]["aceita"], json!(true), "{corpo}");
}

#[test]
fn c10_entidade_emitida_e_aceita() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let (status, corpo) = escrever(&a, &pedido_de("pedido:1", &pessoa));
    assert_eq!(status, 200, "{corpo}");
    let indicado = json!({"tipo": "pedido_indicado", "papeis": {"pedido": "pedido:2"},
                          "dados": {"cliente": {"t": "referencia", "v": pessoa}},
                          "autor": "sistema:loja", "proposito": "vender"});
    let (status, corpo) = escrever(&a, &indicado);
    assert_eq!(status, 200, "{corpo}");
}

#[test]
fn c11_esquecimento_fica_registrado_pelo_cofre() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let resposta = esquecer(&a, &pessoa, &["cobranca"]);
    assert!(resposta["id"].is_string(), "{resposta}");
    // A vizinhança é lida em outra thread: espera o índice alcançar o registro.
    let prazo = Instant::now() + Duration::from_secs(5);
    loop {
        let (status, corpo) = a.cliente().pedir(
            "POST",
            "/atravessar",
            Some("t-loja"),
            Some(
                &json!({"origem": pessoa, "proposito": "atendimento", "saltos": 1,
                         "detalhe": true, "acontecimentos": 10}),
            ),
        );
        assert_eq!(status, 200, "{corpo}");
        let registro = corpo["detalhe"].as_array().and_then(|d| {
            d.iter()
                .find(|e| e["tipo"] == json!("titular_esquecido"))
                .cloned()
        });
        if let Some(registro) = registro {
            assert_eq!(registro["autor"], json!("sistema:cofre"), "{registro}");
            assert_eq!(registro["papeis"]["titular"], json!(pessoa), "{registro}");
            break;
        }
        assert!(Instant::now() < prazo, "{corpo}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn c12_esquecido_por_inteiro_a_chave_recebe_outra_entidade() {
    let a = ambiente_com_titulares(|_| {});
    let antes = emitir(&a, "ana@exemplo");
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/cofre",
        Some("t-loja"),
        Some(
            &json!({"titular": antes, "finalidade": "cobranca", "texto": "Ana Silva",
                     "proposito": "cobranca"}),
        ),
    );
    assert_eq!(status, 200, "{corpo}");
    let resposta = esquecer(&a, &antes, &["cobranca"]);
    assert_eq!(resposta["destruidas"], json!(["cobranca"]), "{resposta}");
    let depois = emitir(&a, "ana@exemplo");
    assert_ne!(depois, antes);
}

#[test]
fn c13_com_uma_finalidade_de_pe_a_entidade_continua() {
    let a = ambiente_com_titulares(|_| {});
    let antes = emitir(&a, "ana@exemplo");
    for finalidade in ["cobranca", "entrega"] {
        let (status, corpo) = a.cliente().pedir(
            "POST",
            "/cofre",
            Some("t-loja"),
            Some(
                &json!({"titular": antes, "finalidade": finalidade, "texto": "Ana Silva",
                         "proposito": finalidade}),
            ),
        );
        assert_eq!(status, 200, "{corpo}");
    }
    let resposta = esquecer(&a, &antes, &["cobranca"]);
    assert_eq!(resposta["destruidas"], json!(["cobranca"]), "{resposta}");
    assert_eq!(emitir(&a, "ana@exemplo"), antes);
}

#[test]
fn c14_titulares_so_em_porta_unica() {
    let a = ambiente_com_titulares(|_| {});
    let mut replica = a.configuracao.clone();
    replica.diretorio = a.diretorio.join("replica");
    replica.replica_de = Some(Origem {
        endereco: "127.0.0.1:9".into(),
        token: "t".into(),
    });
    let erro = Porta::iniciar(replica).err().expect("a réplica não sobe");
    assert!(erro.to_string().contains("porta única"), "{erro}");

    let mut com_nos = a.configuracao.clone();
    com_nos.diretorio = a.diretorio.join("nos");
    com_nos.nos = Some(Nos {
        este: "a".into(),
        token: "t-nos".into(),
        mapa: BTreeMap::from([(
            "a".into(),
            No {
                endereco: "127.0.0.1:9".into(),
                particoes: vec!["loja/p0".into()],
                replicas: Vec::new(),
            },
        )]),
    });
    let erro = Porta::iniciar(com_nos)
        .err()
        .expect("a porta com nós não sobe");
    assert!(erro.to_string().contains("porta única"), "{erro}");
}
