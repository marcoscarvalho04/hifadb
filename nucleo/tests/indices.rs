//! Spec 10-indices-em-memoria, critérios C2 a C8.

mod comum;

use comum::*;
use nucleo::Valor;

/// Nove emissões com limite 3: três segmentos fechados (posições 1–3, 4–6, 7–9), a emissão k no instante k.
fn tres_segmentos(indices_em_memoria: usize) -> Mundo {
    let mut mundo = Mundo::novo(3);
    mundo.opcoes.indices_em_memoria = indices_em_memoria;
    mundo.reiniciar();
    for k in 1..=9 {
        mundo.escrever(emissao(CARTAO, 1000 + k));
    }
    mundo
}

fn ler_em(mundo: &Mundo, instante: i64) -> Option<Valor> {
    mundo
        .eco
        .ler_em(CARTAO, "limite_disponivel", instante)
        .unwrap()
}

fn valor(reais: i64) -> Option<Valor> {
    Some(serde_json::from_value(brl(reais)).unwrap())
}

fn lidos(mundo: &Mundo) -> u64 {
    mundo.banco().indices_lidos()
}

#[test]
fn c2_segunda_leitura_do_mesmo_segmento_nao_vai_ao_disco() {
    let mut mundo = tres_segmentos(64);
    mundo.reiniciar();
    assert_eq!(ler_em(&mundo, 2), valor(1002));
    let antes = lidos(&mundo);
    assert_eq!(ler_em(&mundo, 2), valor(1002));
    assert_eq!(lidos(&mundo), antes);
}

#[test]
fn c3_segmento_recem_fechado_ja_esta_em_memoria() {
    let mundo = tres_segmentos(64);
    let antes = lidos(&mundo);
    assert_eq!(ler_em(&mundo, 2), valor(1002));
    assert_eq!(ler_em(&mundo, 5), valor(1005));
    assert_eq!(lidos(&mundo), antes);
}

#[test]
fn c4_segmento_com_faixa_posterior_ao_instante_nao_e_lido() {
    // Cache de um índice só: depois da primeira leitura, as faixas dos três segmentos são conhecidas, e só o
    // índice do mais velho está em memória.
    let mut mundo = tres_segmentos(1);
    mundo.reiniciar();
    assert_eq!(ler_em(&mundo, 2), valor(1002));
    let antes = lidos(&mundo);
    assert_eq!(ler_em(&mundo, 2), valor(1002));
    assert_eq!(
        lidos(&mundo),
        antes,
        "os segmentos 4–6 e 7–9 começam depois do instante 2"
    );
}

#[test]
fn c5_limite_padrao_de_indices_em_memoria() {
    assert_eq!(nucleo::Opcoes::default().indices_em_memoria, 64);
}

#[test]
fn c6_indices_em_memoria_respeitam_o_limite() {
    let mut mundo = tres_segmentos(2);
    mundo.reiniciar();
    ler_em(&mundo, 2);
    ler_em(&mundo, 5);
    ler_em(&mundo, 8);
    assert!(
        mundo.banco().memoria().indices <= 2,
        "{:?}",
        mundo.banco().memoria()
    );
}

#[test]
fn c7_indice_que_saiu_da_memoria_volta_do_disco_com_o_mesmo_valor() {
    let mut mundo = tres_segmentos(1);
    mundo.reiniciar();
    assert_eq!(ler_em(&mundo, 5), valor(1005));
    assert_eq!(ler_em(&mundo, 2), valor(1002)); // tira o índice do segmento 4–6 da memória
    let antes = lidos(&mundo);
    assert_eq!(ler_em(&mundo, 5), valor(1005));
    assert_eq!(lidos(&mundo), antes + 1);
}

#[test]
fn c8_abrir_com_fotografia_le_no_maximo_um_indice() {
    let mut mundo = tres_segmentos(64);
    for k in 10..=30 {
        mundo.escrever(emissao(CARTAO, 1000 + k));
    }
    mundo.eco.fotografar().unwrap();
    mundo.reiniciar();
    assert!(lidos(&mundo) <= 1, "lidos: {}", lidos(&mundo));
}
