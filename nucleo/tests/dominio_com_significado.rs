//! Spec 52-significado-sem-manual, critérios C1 a C3: o tipo de acontecimento diz o que é, o que cada papel é e o que
//! cada dado guarda.

mod comum;

use comum::*;
use nucleo::Dominio;
use serde_json::{Value, json};

fn com_significado(ajuste: impl FnOnce(&mut Value)) -> Result<Dominio, String> {
    let mut d = dominio_da_compra();
    let tipo = &mut d["tipos"][0];
    tipo["significado"] = json!("Uma compra aprovada no cartão");
    let papel = tipo["papeis"][0].as_str().unwrap().to_string();
    tipo["significado_dos_papeis"] = json!({ papel: "Quem compra" });
    tipo["significado_dos_dados"] = json!({"valor": "Quanto custou, em centavos"});
    ajuste(&mut d["tipos"][0]);
    Dominio::de_json(&d.to_string())
}

#[test]
fn c1_o_dominio_guarda_os_tres_significados() {
    let d = com_significado(|_| {}).unwrap();
    let nome = dominio_da_compra()["tipos"][0]["nome"]
        .as_str()
        .unwrap()
        .to_string();
    let papel = dominio_da_compra()["tipos"][0]["papeis"][0]
        .as_str()
        .unwrap()
        .to_string();
    let tipo = &d.tipos[&nome];
    assert_eq!(tipo.significado, "Uma compra aprovada no cartão");
    assert_eq!(tipo.significado_dos_papeis[&papel], "Quem compra");
    assert_eq!(
        tipo.significado_dos_dados["valor"],
        "Quanto custou, em centavos"
    );
}

#[test]
fn c2_papel_que_o_tipo_nao_tem_e_recusado() {
    let erro = com_significado(|t| {
        t["significado_dos_papeis"]["fantasma"] = json!("Ninguém");
    })
    .unwrap_err();
    assert!(erro.contains("fantasma"), "{erro}");
}

#[test]
fn c3_campo_fora_dos_dados_permitidos_e_recusado() {
    let erro = com_significado(|t| {
        t["dados_permitidos"] = json!(["valor"]);
        t["significado_dos_dados"]["segredo"] = json!("Fora da lista");
    })
    .unwrap_err();
    assert!(erro.contains("segredo"), "{erro}");
    assert!(com_significado(|t| t["dados_permitidos"] = json!(["valor"])).is_ok());
}
