//! Spec 41-varias-regioes: a região do nó e a residência das fontes.

mod comum;
mod varios_nos;

use std::collections::BTreeMap;

use comum::*;
use porta::{Configuracao, Origem, Porta};
use serde_json::json;
use varios_nos::*;

fn residente(fonte: &str, regiao: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(fonte.to_string(), regiao.to_string())])
}

/// A configuração de um ambiente que subiu, num diretório novo, ajustada: para tentar subir outra porta com ela.
fn outra(base: &Ambiente, ajustar: impl FnOnce(&mut Configuracao)) -> Configuracao {
    let mut c = base.configuracao.clone();
    c.endereco = "127.0.0.1:0".into();
    c.diretorio = base.diretorio.join("outra");
    ajustar(&mut c);
    c
}

fn recusa(configuracao: Configuracao) -> String {
    match Porta::iniciar(configuracao) {
        Ok(porta) => {
            porta.parar();
            panic!("a porta subiu");
        }
        Err(e) => e.to_string(),
    }
}

#[test]
fn c1_saude_traz_a_regiao() {
    let a = Ambiente::com(|c| c.regiao = Some("us-central1".into()));
    assert_eq!(saude(&a)["regiao"], "us-central1");
}

#[test]
fn c2_particao_de_fonte_residente_em_outra_regiao_nao_sobe() {
    let base = Ambiente::novo();
    let erro = recusa(outra(&base, |c| {
        c.regiao = Some("us-central1".into());
        c.residencia = residente("banco", "southamerica-east1");
    }));
    for parte in ["banco", "southamerica-east1", "us-central1"] {
        assert!(erro.contains(parte), "{erro}");
    }
}

#[test]
fn c3_replica_de_no_com_fonte_residente_em_outra_regiao_nao_sobe() {
    let base = Ambiente::novo();
    let erro = recusa(outra(&base, |c| {
        c.regiao = Some("us-east1".into());
        c.residencia = residente("banco", "us-central1");
        c.replica_de = Some(Origem {
            endereco: base.endereco().to_string(),
            token: "t-replica".into(),
        });
    }));
    assert!(erro.contains("banco"), "{erro}");
}

#[test]
fn c4_no_sem_regiao_com_fonte_residente_nao_sobe() {
    let base = Ambiente::novo();
    let erro = recusa(outra(&base, |c| {
        c.residencia = residente("banco", "us-central1")
    }));
    assert!(erro.contains("banco"), "{erro}");
}

#[test]
fn c5_no_na_regiao_da_residencia_aceita_escritas() {
    let a = Ambiente::com(|c| {
        c.regiao = Some("southamerica-east1".into());
        c.residencia = residente("banco", "southamerica-east1");
    });
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, 100)),
    );
    assert_eq!(status, 200, "{corpo}");
}

#[test]
fn c6_fonte_sem_residencia_sobe_em_qualquer_regiao() {
    let em_outra = Ambiente::com(|c| {
        c.regiao = Some("europe-west1".into());
        c.residencia = residente("cofre", "southamerica-east1");
    });
    let sem_regiao = Ambiente::com(|c| c.residencia = residente("cofre", "us-central1"));
    for a in [&em_outra, &sem_regiao] {
        let (status, corpo) = a.cliente().pedir(
            "POST",
            "/escrever",
            Some("t-emissor"),
            Some(&emissao(CARTAO, 100)),
        );
        assert_eq!(status, 200, "{corpo}");
    }
}

#[test]
fn c7_receber_particao_de_fonte_residente_em_outra_regiao_e_400() {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    let mapa: [(&str, &str, &[&str]); 2] = [("a", &ea, &["loja/p0", "loja/p1"]), ("b", &eb, &[])];
    let _a = no("a", &dominio_da_loja(), &[("loja", 2)], &mapa);
    let b = no_com("b", &dominio_da_loja(), &[("loja", 2)], &mapa, &[], |c| {
        c.regiao = Some("us-east1".into());
        c.residencia = residente("loja", "us-central1");
    });
    let (status, corpo) = b.cliente().pedir(
        "POST",
        "/receber",
        Some(TOKEN_DOS_NOS),
        Some(&json!({"particao": "loja/p0", "de": "a"})),
    );
    assert_eq!(status, 400, "{corpo}");
    let particoes = saude(&b)["particoes"].clone();
    assert!(
        particoes
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["fonte"] != "loja"),
        "{particoes}"
    );
}
