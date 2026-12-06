//! Spec 04-fotografia-e-segmentos, critérios C12 a C14.

mod comum;

use std::fs;

use comum::*;

#[test]
fn c12_segmento_fechado_nao_muda_com_escritas_posteriores() {
    let mut mundo = Mundo::novo(3);
    mundo.escrever(emissao(CARTAO, 5000));
    mundo.escrever(reserva("R1", 100, SETE_DIAS));
    mundo.escrever(reserva("R2", 100, SETE_DIAS));
    let fechado = mundo.diretorio.join("banco/p0/00000000000000000001.jsonl");
    let conteudo = fs::read(&fechado).expect("o terceiro acontecimento fecha o segmento");
    assert_eq!(conteudo.iter().filter(|b| **b == b'\n').count(), 3);

    mundo.escrever(reserva("R3", 100, SETE_DIAS));
    mundo.escrever(reserva("R4", 100, SETE_DIAS));
    assert_eq!(fs::read(&fechado).unwrap(), conteudo);
    let aberto = fs::read_to_string(mundo.diretorio.join("banco/p0.jsonl")).unwrap();
    assert_eq!(aberto.lines().count(), 2);
}

#[test]
fn c13_por_que_le_exatamente_um_segmento() {
    let mut mundo = Mundo::novo(3);
    mundo.escrever(emissao(CARTAO, 5000)); // 1
    mundo.escrever(reserva("R1", 100, SETE_DIAS)); // 2
    mundo.escrever(reserva("R2", 100, SETE_DIAS)); // 3: produz o limite vigente, num segmento que fecha aqui
    for _ in 0..7 {
        mundo.escrever(emissao(OUTRO, 1000)); // 4 a 10: mais dois segmentos fechados
    }
    let antes = mundo.banco().segmentos_lidos();
    let origem = mundo
        .eco
        .por_que(CARTAO, "limite_disponivel")
        .unwrap()
        .unwrap();
    assert_eq!(origem.id, "banco/p0/3");
    assert_eq!(mundo.banco().segmentos_lidos() - antes, 1);
}

#[test]
fn c14_fluxo_atravessa_segmentos_fechados_e_o_aberto() {
    let mut mundo = Mundo::novo(2);
    mundo.escrever(emissao(CARTAO, 5000));
    for i in 0..6 {
        mundo.escrever(reserva(&format!("R{i}"), 100, SETE_DIAS));
    }
    let ids: Vec<String> = mundo
        .banco()
        .desde(3)
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(
        ids,
        ["banco/p0/4", "banco/p0/5", "banco/p0/6", "banco/p0/7"]
    );
}
