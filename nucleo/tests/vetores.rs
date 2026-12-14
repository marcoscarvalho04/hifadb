//! Spec 65-memoria-sentido-no-binario, C10 (o índice de vetores grava a indexação e se refaz com outra) e C11 (só as
//! relações escolhidas ganham vetor).

mod comum;

use std::collections::BTreeSet;
use std::fs;

use comum::*;
use nucleo::{Indexacao, Vetores};
use serde_json::{Value, json};

/// O domínio da compra com duas relações de texto, escritas pelo mesmo acontecimento.
fn dominio() -> Value {
    let mut d = dominio_da_compra();
    let relacoes = d["relacoes"].as_array_mut().unwrap();
    for nome in ["apelido", "nota"] {
        relacoes.push(
            json!({"nome": nome, "significado": nome, "tipo": "texto", "dona": "marketplace"}),
        );
    }
    d["tipos"].as_array_mut().unwrap().push(json!({
        "nome": "anotacao", "fonte": "marketplace", "papeis": ["cartao"], "ancora": "cartao",
        "permissao": {"texto": "O sistema anota.", "autores": ["sistema:anotador"], "proposito": "anotar"},
        "efeitos": [
            {"papel": "cartao", "relacao": "apelido", "operacao": "=", "campo": "apelido"},
            {"papel": "cartao", "relacao": "nota", "operacao": "=", "campo": "nota"}
        ]
    }));
    d["propositos"] = json!({"atendimento": ["comum"]});
    d
}

fn anotacao(cartao: &str, apelido: &str, nota: &str) -> Value {
    json!({"tipo": "anotacao", "papeis": {"cartao": cartao},
           "dados": {"apelido": {"t": "texto", "v": apelido}, "nota": {"t": "texto", "v": nota}},
           "autor": "sistema:anotador", "proposito": "anotar"})
}

/// Um vetor de duas dimensões, normalizado, que distingue os textos pelo tamanho.
fn vetor(texto: &str) -> Vec<f32> {
    let angulo = texto.len() as f32 / 10.0;
    vec![angulo.cos(), angulo.sin()]
}

/// Lê o fluxo até o fim, vetoriza o que o índice pediu e devolve os textos pedidos.
fn andar(mundo: &Mundo, vetores: &mut Vetores) -> Vec<String> {
    let lote = vetores.preparar(&mundo.eco, usize::MAX).unwrap();
    let textos = lote.textos.clone();
    let calculados = textos.iter().map(|t| vetor(t)).collect();
    vetores.concluir(lote, calculados).unwrap();
    textos
}

fn modelo(nome: &str) -> Indexacao {
    Indexacao::de_todas(nome)
}

/// C10: reaberto com o mesmo modelo, o índice continua de onde parou; com outro, ele apaga os vetores e relê o
/// registro do início, gravando o modelo novo.
#[test]
fn c10_outro_modelo_refaz_o_indice() {
    let mut mundo = Mundo::com_dominio(dominio(), 100_000);
    mundo.escrever(anotacao(CARTAO, "azul", "cliente antigo"));
    let mut vetores = Vetores::abrir(&mundo.eco, &modelo("a")).unwrap();
    let mut pedidos = andar(&mundo, &mut vetores);
    pedidos.sort();
    assert_eq!(pedidos, ["azul", "cliente antigo"]);
    drop(vetores);

    let mut mesmo = Vetores::abrir(&mundo.eco, &modelo("a")).unwrap();
    assert!(
        andar(&mundo, &mut mesmo).is_empty(),
        "o mesmo modelo não refaz nada"
    );
    let achados = mesmo
        .semelhantes(&vetor("azul"), "atendimento", None, 10)
        .unwrap();
    assert_eq!(achados.len(), 1);
    drop(mesmo);

    let mut outro = Vetores::abrir(&mundo.eco, &modelo("b")).unwrap();
    assert_eq!(outro.indexacao().modelo, "b");
    assert!(
        outro
            .semelhantes(&vetor("azul"), "atendimento", None, 10)
            .unwrap()
            .is_empty(),
        "os vetores do modelo a não valem para o b"
    );
    let mut refeitos = andar(&mundo, &mut outro);
    refeitos.sort();
    assert_eq!(
        refeitos,
        ["azul", "cliente antigo"],
        "o registro é relido do início"
    );
    let gravada: Indexacao = serde_json::from_slice(
        &fs::read(mundo.diretorio.join("vetores").join("indexacao.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(gravada, modelo("b"));
}

/// C10: um índice anterior à indexação gravada é adotado pelo modelo que o abre, sem pedir os vetores de novo.
#[test]
fn c10_indice_sem_indexacao_gravada_e_adotado() {
    let mut mundo = Mundo::com_dominio(dominio(), 100_000);
    mundo.escrever(anotacao(CARTAO, "azul", "cliente antigo"));
    let mut vetores = Vetores::abrir(&mundo.eco, &modelo("a")).unwrap();
    andar(&mundo, &mut vetores);
    drop(vetores);
    fs::remove_file(mundo.diretorio.join("vetores").join("indexacao.json")).unwrap();

    let mut adotado = Vetores::abrir(&mundo.eco, &modelo("c")).unwrap();
    assert!(andar(&mundo, &mut adotado).is_empty());
    assert_eq!(
        adotado
            .semelhantes(&vetor("azul"), "atendimento", None, 10)
            .unwrap()
            .len(),
        1
    );
}

/// C10: trocar as relações escolhidas também refaz o índice. C11: só elas ganham vetor.
#[test]
fn c11_so_as_relacoes_escolhidas_ganham_vetor() {
    let mut mundo = Mundo::com_dominio(dominio(), 100_000);
    mundo.escrever(anotacao(CARTAO, "azul", "cliente antigo"));
    let mut todas = Vetores::abrir(&mundo.eco, &modelo("a")).unwrap();
    assert_eq!(andar(&mundo, &mut todas).len(), 2);
    drop(todas);

    let so_apelido = Indexacao {
        modelo: "a".into(),
        relacoes: Some(BTreeSet::from(["apelido".to_string()])),
    };
    let mut vetores = Vetores::abrir(&mundo.eco, &so_apelido).unwrap();
    assert_eq!(andar(&mundo, &mut vetores), ["azul"]);
    let achados = vetores
        .semelhantes(&vetor("cliente antigo"), "atendimento", None, 10)
        .unwrap();
    assert!(
        achados.iter().all(|a| a.relacao == "apelido"),
        "{achados:?}"
    );
}
