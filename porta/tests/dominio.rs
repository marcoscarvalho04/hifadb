//! Spec 52-significado-sem-manual, critérios C4 e C5: a porta descreve o domínio a quem tem token.

mod comum;

use comum::*;
use serde_json::json;

#[test]
fn c4_dominio_traz_relacoes_e_tipos_com_significado() {
    let a = Ambiente::novo();
    let (status, d) = a.cliente().pedir("GET", "/dominio", Some("t-risco"), None);
    assert_eq!(status, 200, "{d}");
    let relacoes = d["relacoes"].as_array().unwrap();
    let limite = relacoes
        .iter()
        .find(|r| r["nome"] == json!("limite_disponivel"))
        .expect("a relação do domínio da compra");
    assert!(!limite["significado"].as_str().unwrap().is_empty());
    for campo in ["nome", "significado", "tipo", "dona"] {
        assert!(limite.get(campo).is_some(), "{campo}");
    }
    let tipos = d["tipos"].as_array().unwrap();
    assert!(!tipos.is_empty());
    for campo in [
        "nome",
        "significado",
        "fonte",
        "papeis",
        "dados",
        "efeitos",
        "permissao",
    ] {
        assert!(tipos[0].get(campo).is_some(), "{campo}: {}", tipos[0]);
    }
    assert!(tipos[0]["papeis"][0].get("papel").is_some());
    assert!(tipos[0]["permissao"].is_string());
}

#[test]
fn c5_sem_token_e_401() {
    let a = Ambiente::novo();
    let (status, _) = a.cliente().pedir("GET", "/dominio", None, None);
    assert_eq!(status, 401);
}
