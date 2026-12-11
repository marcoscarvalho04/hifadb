//! Spec 56-especies-e-entidades, critérios C1 a C10: as espécies de entidade e a lista de uma espécie, pela porta.

mod comum;

use std::time::{Duration, Instant};

use comum::*;
use nucleo::Dominio;
use serde_json::{Value, json};

/// O domínio da loja com espécies declaradas e um tipo sigiloso, que só o propósito `medico` alcança.
fn dominio() -> Value {
    let mut d = dominio_com_titulares();
    d["especies"] = json!({
        "pedido": {"significado": "Um pedido da loja", "rotulo": "situacao_do_pedido"},
        "pessoa": {"significado": "Quem compra"}
    });
    d["propositos"]["medico"] = json!(["comum", "saude"]);
    d["tipos"].as_array_mut().unwrap().push(json!(
        {"nome": "exame_feito", "fonte": "loja", "papeis": ["exame"], "ancora": "exame", "sensibilidade": "saude",
         "permissao": {"texto": "Só a loja.", "autores": ["sistema:loja"], "proposito": "vender"},
         "efeitos": []}));
    d
}

fn ambiente() -> Ambiente {
    let a = ambiente_com_titulares(|c| {
        std::fs::write(&c.dominio, dominio().to_string()).unwrap();
        for p in c.participantes.values_mut() {
            p.propositos.insert("medico".into());
        }
        c.participantes
            .get_mut("t-leitor")
            .unwrap()
            .propositos
            .remove("medico");
    });
    let mut c = a.cliente();
    let (_, pessoa) = c.pedir(
        "POST",
        "/titular",
        Some("t-loja"),
        Some(&json!({"tipo": "pessoa", "chave": "ana", "proposito": "atendimento"})),
    );
    let pessoa = pessoa["entidade"].as_str().unwrap().to_string();
    let mut lote: Vec<Value> = (1..=7)
        .map(|i| pedido_de(&format!("pedido:{i:02}"), &pessoa))
        .collect();
    lote.push(
        json!({"tipo": "exame_feito", "papeis": {"exame": "exame:1"},
                     "autor": "sistema:loja", "proposito": "vender"}),
    );
    let (status, corpo) = c.pedir("POST", "/lote", Some("t-loja"), Some(&json!(lote)));
    assert_eq!(status, 200, "{corpo}");
    assert!(
        corpo
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["aceita"] == json!(true)),
        "{corpo}"
    );
    // A vizinhança lê em outra thread: espera ela alcançar as oito escritas.
    let prazo = Instant::now() + Duration::from_secs(5);
    while especies(&a, "t-loja", "medico").1["especies"]
        .to_string()
        .matches("\"exame\"")
        .count()
        == 0
    {
        assert!(Instant::now() < prazo);
        std::thread::sleep(Duration::from_millis(20));
    }
    a
}

fn especies(a: &Ambiente, token: &str, proposito: &str) -> (u16, Value) {
    a.cliente().pedir(
        "GET",
        &format!("/especies?proposito={proposito}"),
        Some(token),
        None,
    )
}

fn entidades(a: &Ambiente, consulta: &str) -> (u16, Value) {
    a.cliente().pedir(
        "GET",
        &format!("/entidades?{consulta}"),
        Some("t-loja"),
        None,
    )
}

fn da(especies: &Value, especie: &str) -> Option<Value> {
    especies["especies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["especie"] == json!(especie))
        .cloned()
}

#[test]
fn c1_rotulo_de_relacao_desconhecida_recusa_o_dominio() {
    let mut d = dominio();
    assert!(Dominio::de_json(&d.to_string()).is_ok());
    d["especies"]["pedido"]["rotulo"] = json!("cor_do_pedido");
    let erro = Dominio::de_json(&d.to_string()).unwrap_err();
    assert!(erro.contains("cor_do_pedido"), "{erro}");
}

#[test]
fn c2_especies_com_contagem_significado_e_rotulo() {
    let a = ambiente();
    let (status, corpo) = especies(&a, "t-loja", "atendimento");
    assert_eq!(status, 200, "{corpo}");
    let pedido = da(&corpo, "pedido").expect("pedido");
    assert_eq!(pedido["entidades"], json!(7), "{pedido}");
    assert_eq!(pedido["significado"], json!("Um pedido da loja"));
    assert_eq!(pedido["rotulo"], json!("situacao_do_pedido"));
    assert_eq!(
        da(&corpo, "pessoa").unwrap()["entidades"],
        json!(1),
        "{corpo}"
    );
}

#[test]
fn c3_especie_nao_declarada_vem_sem_significado() {
    let a = ambiente();
    let (_, corpo) = especies(&a, "t-loja", "medico");
    let exame = da(&corpo, "exame").expect("exame");
    assert_eq!(exame["entidades"], json!(1));
    assert_eq!(exame["significado"], Value::Null);
    assert_eq!(exame["rotulo"], Value::Null);
}

#[test]
fn c4_o_que_o_proposito_nao_alcanca_nao_aparece() {
    let a = ambiente();
    let (_, corpo) = especies(&a, "t-loja", "atendimento");
    assert!(
        da(&corpo, "exame").is_none_or(|e| e["entidades"] == json!(0)),
        "{corpo}"
    );
    let (status, corpo) = entidades(&a, "especie=exame&proposito=atendimento");
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo["entidades"], json!([]));
    let (_, corpo) = entidades(&a, "especie=exame&proposito=medico");
    assert_eq!(
        corpo["entidades"][0]["entidade"],
        json!("exame:1"),
        "{corpo}"
    );
}

#[test]
fn c5_entidades_em_ordem_com_ligacoes() {
    let a = ambiente();
    let (status, corpo) = entidades(&a, "especie=pedido&proposito=atendimento");
    assert_eq!(status, 200, "{corpo}");
    let lista = corpo["entidades"].as_array().unwrap();
    let nomes: Vec<&str> = lista
        .iter()
        .map(|e| e["entidade"].as_str().unwrap())
        .collect();
    let mut ordenados = nomes.clone();
    ordenados.sort();
    assert_eq!(nomes, ordenados);
    assert_eq!(nomes.len(), 7);
    assert!(lista.iter().all(|e| e["ligacoes"] == json!(1)), "{corpo}");
    // A pessoa está nos sete pedidos.
    let (_, corpo) = entidades(&a, "especie=pessoa&proposito=atendimento");
    assert_eq!(corpo["entidades"][0]["ligacoes"], json!(7), "{corpo}");
}

#[test]
fn c6_paginas_sem_repetir_nem_pular() {
    let a = ambiente();
    let mut vistas = Vec::new();
    let mut depois: Option<String> = None;
    loop {
        let consulta = match &depois {
            Some(d) => format!("especie=pedido&proposito=atendimento&maximo=3&depois={d}"),
            None => "especie=pedido&proposito=atendimento&maximo=3".into(),
        };
        let (status, corpo) = entidades(&a, &consulta);
        assert_eq!(status, 200, "{corpo}");
        let pagina = corpo["entidades"].as_array().unwrap();
        assert!(pagina.len() <= 3);
        vistas.extend(
            pagina
                .iter()
                .map(|e| e["entidade"].as_str().unwrap().to_string()),
        );
        match corpo["proximo"].as_str() {
            Some(p) => depois = Some(p.to_string()),
            None => break,
        }
    }
    let esperadas: Vec<String> = (1..=7).map(|i| format!("pedido:{i:02}")).collect();
    assert_eq!(vistas, esperadas);
    // Por omissão, 50; acima de 500 vale 500: as sete vêm numa página só.
    let (_, corpo) = entidades(&a, "especie=pedido&proposito=atendimento&maximo=100000");
    assert_eq!(corpo["entidades"].as_array().unwrap().len(), 7);
    assert_eq!(corpo["proximo"], Value::Null);
}

/// A pessoa da loja, a única da espécie.
fn pessoa_da_loja(a: &Ambiente) -> String {
    let (_, corpo) = entidades(a, "especie=pessoa&proposito=atendimento");
    corpo["entidades"][0]["entidade"]
        .as_str()
        .unwrap()
        .to_string()
}

/// Espera a vizinhança contar `quantos` pedidos.
fn esperar_pedidos(a: &Ambiente, quantos: u64) {
    let prazo = Instant::now() + Duration::from_secs(10);
    while da(&especies(a, "t-loja", "atendimento").1, "pedido").map(|e| e["entidades"].clone())
        != Some(json!(quantos))
    {
        assert!(
            Instant::now() < prazo,
            "a vizinhança não chegou a {quantos} pedidos"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn c6_maximo_acima_de_500_vale_500() {
    let a = ambiente();
    let pessoa = pessoa_da_loja(&a);
    let mut c = a.cliente();
    let novos: Vec<Value> = (8..=501)
        .map(|i| pedido_de(&format!("pedido:{i:03}"), &pessoa))
        .collect();
    for parte in novos.chunks(100) {
        let (status, corpo) = c.pedir("POST", "/lote", Some("t-loja"), Some(&json!(parte)));
        assert_eq!(status, 200, "{corpo}");
    }
    esperar_pedidos(&a, 501);
    let (_, corpo) = entidades(&a, "especie=pedido&proposito=atendimento&maximo=100000");
    let pagina = corpo["entidades"].as_array().unwrap();
    assert_eq!(pagina.len(), 500);
    assert_eq!(corpo["proximo"], pagina[499]["entidade"]);
    let (_, corpo) = entidades(&a, "especie=pedido&proposito=atendimento");
    assert_eq!(corpo["entidades"].as_array().unwrap().len(), 50);
}

#[test]
fn c7_rotulo_declarado_sem_valor_e_nulo() {
    let a = ambiente();
    let pessoa = pessoa_da_loja(&a);
    // Um pedido indicado: ligado à pessoa, sem situação ainda.
    let indicado = json!({"tipo": "pedido_indicado", "papeis": {"pedido": "pedido:00"},
        "dados": {"cliente": {"t": "referencia", "v": pessoa}},
        "autor": "sistema:loja", "proposito": "vender"});
    let (status, corpo) = a
        .cliente()
        .pedir("POST", "/escrever", Some("t-loja"), Some(&indicado));
    assert_eq!(status, 200, "{corpo}");
    esperar_pedidos(&a, 8);
    let (_, corpo) = entidades(&a, "especie=pedido&proposito=atendimento&maximo=1");
    assert_eq!(
        corpo["entidades"][0]["entidade"],
        json!("pedido:00"),
        "{corpo}"
    );
    assert_eq!(corpo["entidades"][0]["rotulo"], Value::Null, "{corpo}");
}

#[test]
fn c7_rotulo_e_o_valor_vigente_ou_nulo() {
    let a = ambiente();
    let (_, corpo) = entidades(&a, "especie=pedido&proposito=atendimento&maximo=1");
    assert_eq!(
        corpo["entidades"][0]["rotulo"],
        json!({"t": "texto", "v": "aberto"}),
        "{corpo}"
    );
    // Pessoa não tem rótulo declarado.
    let (_, corpo) = entidades(&a, "especie=pessoa&proposito=atendimento");
    assert_eq!(corpo["entidades"][0]["rotulo"], Value::Null, "{corpo}");
}

#[test]
fn c8_proposito_nao_concedido_e_403() {
    let a = ambiente();
    assert_eq!(especies(&a, "t-leitor", "medico").0, 403);
    let (status, _) = a.cliente().pedir(
        "GET",
        "/entidades?especie=pedido&proposito=medico",
        Some("t-leitor"),
        None,
    );
    assert_eq!(status, 403);
}

#[test]
fn c9_sem_token_e_401() {
    let a = ambiente();
    let mut c = a.cliente();
    assert_eq!(
        c.pedir("GET", "/especies?proposito=atendimento", None, None)
            .0,
        401
    );
    assert_eq!(
        c.pedir(
            "GET",
            "/entidades?especie=pedido&proposito=atendimento",
            None,
            None
        )
        .0,
        401
    );
}

#[test]
fn c10_especie_sem_entidades_vem_vazia() {
    let a = ambiente();
    let (status, corpo) = entidades(&a, "especie=nave&proposito=atendimento");
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo, json!({"entidades": [], "proximo": null}));
}
