//! Spec 25-nos-e-roteamento, critérios C14 e C15 (o núcleo): ecossistema aberto com parte das partições.

mod comum;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::rc::Rc;

use comum::*;
use nucleo::{Acontecimento, Decisao, Dominio, Ecossistema, Opcoes, indice_da_particao};
use serde_json::json;

struct Parte {
    diretorio: std::path::PathBuf,
    eco: Ecossistema,
}

impl Drop for Parte {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.diretorio);
    }
}

/// O banco com duas partições, das quais só a p0 fica neste nó.
fn so_a_p0() -> Parte {
    let diretorio =
        std::env::temp_dir().join(format!("nucleo-spec25-{}-{}", std::process::id(), rand()));
    let _ = fs::remove_dir_all(&diretorio);
    let dominio = Dominio::de_json(&dominio_da_compra().to_string()).unwrap();
    let totais = BTreeMap::from([("banco".to_string(), 2), ("marketplace".to_string(), 1)]);
    let locais = BTreeSet::from([("banco".to_string(), 0), ("marketplace".to_string(), 0)]);
    let agora = Rc::new(Cell::new(0));
    let relogio = Box::new(move || {
        agora.set(agora.get() + 1);
        agora.get()
    });
    let eco = Ecossistema::abrir_parte(
        &diretorio,
        dominio,
        totais,
        &locais,
        relogio,
        Opcoes::default(),
    )
    .unwrap();
    Parte { diretorio, eco }
}

fn rand() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    N.fetch_add(1, Ordering::SeqCst)
}

/// Um cartão cuja partição no banco de duas partições é `indice`.
fn cartao_na(indice: u32) -> String {
    (0..)
        .map(|n| format!("cartao:{n}"))
        .find(|c| indice_da_particao(c, 2) == indice)
        .unwrap()
}

fn acontecimento(valor: serde_json::Value) -> Acontecimento {
    serde_json::from_value(valor).unwrap()
}

fn regra(decisao: &Decisao) -> &str {
    match decisao {
        Decisao::Recusada(r) => &r.regra,
        Decisao::Aceita { .. } => panic!("aceita: {decisao:?}"),
    }
}

#[test]
fn so_cria_as_particoes_locais() {
    let mut parte = so_a_p0();
    let emitida = parte
        .eco
        .escrever(&acontecimento(emissao(&cartao_na(0), 10)))
        .unwrap();
    assert!(emitida.aceita());
    let nomes: Vec<String> = fs::read_dir(parte.diretorio.join("banco"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(nomes.iter().any(|n| n.starts_with("p0")), "{nomes:?}");
    assert!(!nomes.iter().any(|n| n.starts_with("p1")), "{nomes:?}");
    assert!(parte.eco.tem_particao("banco", 0));
    assert!(!parte.eco.tem_particao("banco", 1));
}

#[test]
fn c14_tipo_desconhecido_e_ancora_ausente_sao_recusas() {
    let mut parte = so_a_p0();
    let desconhecido = acontecimento(
        json!({"tipo": "nao_existe", "papeis": {}, "autor": "sistema:emissor",
                                            "proposito": "emitir_cartao"}),
    );
    let mut sem_ancora = acontecimento(emissao(&cartao_na(0), 10));
    sem_ancora.papeis.clear();
    let decisoes = parte
        .eco
        .escrever_lote(&[desconhecido, sem_ancora])
        .unwrap();
    assert_eq!(regra(&decisoes[0]), "tipo_desconhecido");
    assert_eq!(regra(&decisoes[1]), "dados");
    assert_eq!(parte.eco.particao("banco", 0).total(), 0);
}

#[test]
fn c15_particao_ausente_e_erro_e_o_lote_nao_grava() {
    let mut parte = so_a_p0();
    let lote = [
        acontecimento(emissao(&cartao_na(0), 10)),
        acontecimento(emissao(&cartao_na(1), 20)),
    ];
    let erro = parte.eco.escrever_lote(&lote).unwrap_err();
    assert!(erro.to_string().contains("banco/p1"), "{erro}");
    assert_eq!(parte.eco.particao("banco", 0).total(), 0);
    assert_eq!(parte.eco.ler(&cartao_na(0), "limite_disponivel"), None);
}
