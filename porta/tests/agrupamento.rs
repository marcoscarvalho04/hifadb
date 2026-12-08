//! Spec 39-medir-agrupamento: a fração das escritas decididas numa partição só, no `/saude`.

mod comum;
mod varios_nos;

use comum::*;
use nucleo::indice_da_particao;
use serde_json::{Value, json};
use varios_nos::*;

const PEDIDO: &str = "pedido:1";

/// Um produto na partição da loja que não é a do pedido.
fn produto_longe() -> String {
    let do_pedido = indice_da_particao(PEDIDO, 2);
    (0..)
        .map(|i| format!("produto:{i}"))
        .find(|p| indice_da_particao(p, 2) != do_pedido)
        .unwrap()
}

/// Um produto agrupado com o pedido: a mesma partição.
const PRODUTO_PERTO: &str = "produto:9@pedido:1";

/// A loja, com um tipo que altera estado de uma entidade que não é a âncora: recusado quando ela está em outra
/// partição.
fn dominio() -> Value {
    let mut d = dominio_da_loja();
    d["tipos"].as_array_mut().unwrap().push(json!(
        {"nome": "transferencia", "fonte": "loja", "papeis": ["produto", "outro"], "ancora": "produto",
         "permissao": permissao("sistema:estoque", "abastecer"),
         "efeitos": [{"papel": "outro", "relacao": "estoque", "operacao": "+=", "campo": "quantidade"}]}
    ));
    d
}

/// Um nó com as duas partições da loja.
fn um_no() -> Ambiente {
    no(
        "a",
        &dominio(),
        &[("loja", 2)],
        &[("a", &endereco_livre(), &["loja/p0", "loja/p1"])],
    )
}

fn agrupamento(no: &Ambiente) -> Value {
    saude(no)["agrupamento"].clone()
}

fn abastecer(no: &Ambiente, produto: &str, q: i64) -> (u16, Value) {
    let a = json!({"tipo": "abastecimento", "papeis": {"produto": produto},
                   "dados": {"quantidade": un(q)}, "autor": "sistema:estoque", "proposito": "abastecer"});
    escrever(no, "t-estoque", &a)
}

fn pedir(no: &Ambiente, produto: &str) -> (u16, Value) {
    let a = json!({"tipo": "pedido_feito", "papeis": {"pedido": PEDIDO, "produto": produto},
                   "dados": {"quantidade": un(1)}, "autor": "sistema:checkout", "proposito": "vender"});
    escrever(no, "t-checkout", &a)
}

fn aceita(saida: (u16, Value)) {
    assert_eq!(saida.0, 200, "{}", saida.1);
}

#[test]
fn c1_sem_escritas_a_fracao_e_nula() {
    let a = um_no();
    let g = agrupamento(&a);
    assert_eq!(g["aceitas"], 0, "{g}");
    assert_eq!(g["numa_particao"], 0, "{g}");
    assert_eq!(g["fracao"], Value::Null, "{g}");
    assert_eq!(g["meta"], 0.9, "{g}");
}

#[test]
fn c2_tipo_sem_pedidos_e_numa_particao() {
    let a = um_no();
    aceita(abastecer(&a, &produto_longe(), 5));
    let g = agrupamento(&a);
    assert_eq!(
        (g["aceitas"].clone(), g["numa_particao"].clone()),
        (json!(1), json!(1)),
        "{g}"
    );
}

#[test]
fn c3_pedido_a_outra_particao_nao_e_numa_particao() {
    let a = um_no();
    aceita(pedir(&a, &produto_longe()));
    let g = agrupamento(&a);
    assert_eq!(
        (g["aceitas"].clone(), g["numa_particao"].clone()),
        (json!(1), json!(0)),
        "{g}"
    );
}

#[test]
fn c4_pedido_a_mesma_particao_e_numa_particao() {
    assert_eq!(
        indice_da_particao(PRODUTO_PERTO, 2),
        indice_da_particao(PEDIDO, 2)
    );
    let a = um_no();
    aceita(pedir(&a, PRODUTO_PERTO));
    let g = agrupamento(&a);
    assert_eq!(
        (g["aceitas"].clone(), g["numa_particao"].clone()),
        (json!(1), json!(1)),
        "{g}"
    );
}

#[test]
fn c5_recusada_nao_conta() {
    let a = um_no();
    // Sem estoque, abastecer -1 deixaria o estoque negativo: o invariante recusa.
    let (status, corpo) = abastecer(&a, &produto_longe(), -1);
    assert_eq!(status, 422, "{corpo}");
    assert_eq!(agrupamento(&a)["aceitas"], 0);
}

#[test]
fn c6_recusa_por_particao_unica_e_contada() {
    let a = um_no();
    let produto = produto_longe();
    let outro = (0..)
        .map(|i| format!("produto:{i}"))
        .find(|p| indice_da_particao(p, 2) != indice_da_particao(&produto, 2))
        .unwrap();
    let t = json!({"tipo": "transferencia", "papeis": {"produto": produto, "outro": outro},
                   "dados": {"quantidade": un(1)}, "autor": "sistema:estoque", "proposito": "abastecer"});
    let (status, corpo) = escrever(&a, "t-estoque", &t);
    assert_eq!(status, 422, "{corpo}");
    assert_eq!(corpo["regra"], "particao_unica", "{corpo}");
    let g = agrupamento(&a);
    assert_eq!(g["recusadas_por_particao_unica"], 1, "{g}");
    assert_eq!(g["aceitas"], 0, "{g}");
}

#[test]
fn c7_escritas_do_encaminhador_nao_contam() {
    let a = um_no();
    let produto = produto_longe();
    aceita(abastecer(&a, &produto, 5));
    aceita(pedir(&a, &produto));
    esperar("o pedido confirmado", || {
        valor(&a, PEDIDO, "confirmado_por") != Value::Null
    });
    assert_eq!(valor(&a, &produto, "estoque"), un(4));
    assert_eq!(agrupamento(&a)["aceitas"], 2);
}

#[test]
fn c8_escrita_levada_conta_so_onde_foi_escrita() {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    let produto = produto_longe();
    let (do_pedido, do_produto) = (
        format!("loja/p{}", indice_da_particao(PEDIDO, 2)),
        format!("loja/p{}", indice_da_particao(&produto, 2)),
    );
    let mapa: [(&str, &str, &[&str]); 2] = [
        ("a", &ea, &[do_pedido.as_str()]),
        ("b", &eb, &[do_produto.as_str()]),
    ];
    let a = no("a", &dominio(), &[("loja", 2)], &mapa);
    let b = no("b", &dominio(), &[("loja", 2)], &mapa);
    aceita(abastecer(&a, &produto, 5));
    assert_eq!(valor(&b, &produto, "estoque"), un(5));
    assert_eq!(agrupamento(&a)["aceitas"], 1);
    assert_eq!(agrupamento(&b)["aceitas"], 0);
}

#[test]
fn c9_fracao_e_abaixo_da_meta() {
    let a = um_no();
    let produto = produto_longe();
    aceita(abastecer(&a, &produto, 5));
    aceita(pedir(&a, &produto));
    let g = agrupamento(&a);
    assert_eq!(g["fracao"], 0.5, "{g}");
    assert_eq!(g["abaixo_da_meta"], true, "{g}");

    let b = um_no();
    aceita(abastecer(&b, &produto, 5));
    aceita(abastecer(&b, PRODUTO_PERTO, 5));
    let g = agrupamento(&b);
    assert_eq!(g["fracao"], 1.0, "{g}");
    assert_eq!(g["abaixo_da_meta"], false, "{g}");
}

/// A loja e um depósito, outra fonte: o envio pede entrada no depósito.
fn dominio_com_deposito() -> Value {
    let mut d = dominio();
    d["relacoes"].as_array_mut().unwrap().push(json!(
        {"nome": "no_deposito", "significado": "Unidades no depósito", "tipo": {"quantia": "un"}, "dona": "deposito"}
    ));
    let tipos = d["tipos"].as_array_mut().unwrap();
    tipos.push(json!(
        {"nome": "entrada_no_deposito", "fonte": "deposito", "papeis": ["produto"], "ancora": "produto",
         "permissao": permissao("fonte:loja", "guardar"),
         "efeitos": [{"papel": "produto", "relacao": "no_deposito", "operacao": "+=", "campo": "quantidade"}]}
    ));
    tipos.push(json!(
        {"nome": "envio", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
         "permissao": permissao("sistema:estoque", "abastecer"),
         "pedidos": [{"tipo": "entrada_no_deposito", "papeis": {"produto": "produto"},
                      "dados": {"quantidade": "quantidade"}, "proposito": "guardar"}]}
    ));
    d
}

#[test]
fn c3_pedido_a_outra_fonte_nao_e_numa_particao() {
    let a = no(
        "a",
        &dominio_com_deposito(),
        &[("loja", 1), ("deposito", 1)],
        &[("a", &endereco_livre(), &["loja/p0", "deposito/p0"])],
    );
    let envio = json!({"tipo": "envio", "papeis": {"produto": "produto:1"},
                       "dados": {"quantidade": un(1)}, "autor": "sistema:estoque", "proposito": "abastecer"});
    aceita(escrever(&a, "t-estoque", &envio));
    let g = agrupamento(&a);
    assert_eq!(
        (g["aceitas"].clone(), g["numa_particao"].clone()),
        (json!(1), json!(0)),
        "{g}"
    );
}

#[test]
fn c9_lote_conta_cada_escrita() {
    let a = um_no();
    let produto = produto_longe();
    let lote = json!([
        {"tipo": "abastecimento", "papeis": {"produto": produto}, "dados": {"quantidade": un(5)},
         "autor": "sistema:estoque", "proposito": "abastecer"},
        {"tipo": "abastecimento", "papeis": {"produto": PRODUTO_PERTO}, "dados": {"quantidade": un(5)},
         "autor": "sistema:estoque", "proposito": "abastecer"}
    ]);
    let (status, corpo) = a
        .cliente()
        .pedir("POST", "/lote", Some("t-estoque"), Some(&lote));
    assert_eq!(status, 200, "{corpo}");
    let g = agrupamento(&a);
    assert_eq!(
        (g["aceitas"].clone(), g["fracao"].clone()),
        (json!(2), json!(1.0)),
        "{g}"
    );
}
