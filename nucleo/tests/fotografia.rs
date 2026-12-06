//! Spec 04-fotografia-e-segmentos, critérios C1 a C11 e C15.

mod comum;

use std::fs;

use comum::*;
use nucleo::Valor;
use serde_json::json;

/// Emissão (posição 1), reserva R1 (2), fotografia em 2, reserva R2 (3).
fn com_fotografia_em_2(limite: usize) -> Mundo {
    let mut mundo = Mundo::novo(limite);
    assert!(mundo.escrever(emissao(CARTAO, 5000)).aceita());
    assert!(mundo.escrever(reserva("R1", 1000, SETE_DIAS)).aceita());
    mundo.eco.fotografar().unwrap();
    assert!(mundo.escrever(reserva("R2", 500, SETE_DIAS)).aceita());
    mundo
}

const RELACOES: [&str; 3] = ["limite_disponivel", "limite_comprometido", "reserva_aberta"];

fn leituras(mundo: &Mundo) -> Vec<Option<Valor>> {
    let mut valores: Vec<_> = RELACOES.iter().map(|r| mundo.ler(r)).collect();
    valores.push(
        mundo
            .eco
            .ler(&format!("reserva:R2@{CARTAO}"), "reserva_aberta"),
    );
    valores
}

#[test]
fn c1_reiniciada_com_fotografia_le_os_mesmos_valores() {
    let mut mundo = com_fotografia_em_2(100);
    let antes = leituras(&mundo);
    mundo.reiniciar();
    assert_eq!(leituras(&mundo), antes);
}

#[test]
fn c2_aplica_so_as_entradas_depois_da_fotografia() {
    let mut mundo = com_fotografia_em_2(100);
    mundo.reiniciar();
    assert_eq!(mundo.banco().total(), 3);
    assert_eq!(mundo.banco().aplicadas_na_recuperacao, 3 - 2);
}

#[test]
fn c3_sem_fotografia_le_os_mesmos_valores() {
    let mut mundo = Mundo::novo(2);
    mundo.escrever(emissao(CARTAO, 5000));
    for i in 0..4 {
        mundo.escrever(reserva(&format!("R{i}"), 100, SETE_DIAS));
    }
    let antes = leituras(&mundo);
    mundo.reiniciar();
    assert_eq!(leituras(&mundo), antes);
    assert_eq!(mundo.banco().aplicadas_na_recuperacao, 5);
}

#[test]
fn c4_fotografia_truncada_e_descartada() {
    let mut mundo = com_fotografia_em_2(100);
    let antes = leituras(&mundo);
    let caminho = mundo.banco().caminho_da_fotografia().clone();
    let conteudo = fs::read(&caminho).unwrap();
    fs::write(&caminho, &conteudo[..conteudo.len() / 2]).unwrap();
    mundo.reiniciar();
    assert_eq!(leituras(&mundo), antes);
    assert_eq!(mundo.banco().aplicadas_na_recuperacao, 3);
}

#[test]
fn c5_gravacao_interrompida_mantem_a_fotografia_anterior() {
    let mut mundo = com_fotografia_em_2(100);
    mundo.escrever(reserva("R3", 100, SETE_DIAS));
    // A segunda fotografia caiu no meio: só o temporário, incompleto, chegou ao disco.
    let temporario = mundo.banco().caminho_da_fotografia().with_extension("tmp");
    fs::write(&temporario, b"{\"fonte\":\"banco\",\"indice\":0,\"posi").unwrap();
    mundo.reiniciar();
    assert_eq!(mundo.banco().total(), 4);
    assert_eq!(mundo.banco().aplicadas_na_recuperacao, 4 - 2);
}

#[test]
fn c6_prazo_da_fotografia_vence_depois_do_reinicio() {
    let mut mundo = Mundo::novo(100);
    mundo.escrever(emissao(CARTAO, 5000));
    mundo.escrever(reserva("R1", 1000, 10));
    mundo.eco.fotografar().unwrap();
    mundo.reiniciar();
    assert_eq!(mundo.banco().aplicadas_na_recuperacao, 0);
    mundo.avancar(100);
    let decisoes = mundo.eco.processar_prazos().unwrap();
    assert_eq!(decisoes.iter().filter(|d| d.aceita()).count(), 1);
    assert_eq!(mundo.banco().ultima().unwrap().tipo, "expiracao");
}

#[test]
fn c7_chave_na_janela_devolve_a_decisao_original_depois_do_reinicio() {
    let mut mundo = Mundo::novo(100);
    mundo.escrever(emissao(CARTAO, 5000));
    let original = mundo.escrever(reserva("R1", 1000, SETE_DIAS));
    mundo.eco.fotografar().unwrap();
    mundo.reiniciar();
    let repetida = mundo.escrever(reserva("R1", 1000, SETE_DIAS));
    assert_eq!(repetida, original);
    assert_eq!(mundo.banco().total(), 2);
}

#[test]
fn c8_chave_fora_da_janela_nao_entra_na_fotografia() {
    let mut dominio = dominio_da_compra();
    dominio["fontes"] = json!({"banco": {"janela_de_idempotencia": 50}});
    let mut mundo = Mundo::com_dominio(dominio, 100);
    mundo.escrever(emissao(CARTAO, 5000));
    mundo.escrever(reserva("velha", 100, SETE_DIAS));
    mundo.avancar(1000);
    mundo.escrever(reserva("nova", 100, SETE_DIAS));
    mundo.eco.fotografar().unwrap();
    let chaves: Vec<String> = mundo.fotografia()["chaves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["chave"].as_str().unwrap().to_string())
        .collect();
    assert!(!chaves.contains(&"velha/reserva".to_string()), "{chaves:?}");
    assert!(chaves.contains(&"nova/reserva".to_string()), "{chaves:?}");
}

#[test]
fn c9_mil_alteracoes_deixam_um_valor_na_fotografia() {
    let mut mundo = Mundo::novo(100);
    for i in 0..1000 {
        assert!(mundo.escrever(emissao(CARTAO, 1000 + i)).aceita());
    }
    mundo.eco.fotografar().unwrap();
    let fotografia = mundo.fotografia();
    let do_par = fotografia["estado"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["entidade"] == CARTAO && v["relacao"] == "limite_disponivel")
        .count();
    assert_eq!(do_par, 1);
}

#[test]
fn c10_memoria_guarda_so_o_vigente() {
    let mut mundo = Mundo::novo(100);
    for i in 0..1000 {
        mundo.escrever(emissao(CARTAO, 1000 + i));
    }
    mundo.eco.fotografar().unwrap();
    mundo.reiniciar();
    let memoria = mundo.banco().memoria();
    assert_eq!(memoria.pares, 1);
    assert!(memoria.entradas_do_segmento_aberto <= 100, "{memoria:?}");
}

#[test]
fn c11_ler_em_antes_da_fotografia_depois_do_reinicio() {
    let mut mundo = Mundo::novo(3);
    mundo.escrever(emissao(CARTAO, 5000)); // instante 1
    mundo.escrever(reserva("R1", 1000, SETE_DIAS)); // 2
    mundo.escrever(reserva("R2", 1000, SETE_DIAS)); // 3, fecha o primeiro segmento
    mundo.escrever(reserva("R3", 1000, SETE_DIAS)); // 4
    mundo.eco.fotografar().unwrap();
    mundo.reiniciar();
    let em = |t| mundo.eco.ler_em(CARTAO, "limite_disponivel", t).unwrap();
    assert_eq!(em(1), Some(Valor::quantia(500_000, "BRL")));
    assert_eq!(em(2), Some(Valor::quantia(400_000, "BRL")));
    assert_eq!(em(3), Some(Valor::quantia(300_000, "BRL")));
    assert_eq!(em(0), None);
}

#[test]
fn c15_fotografia_vale_depois_de_um_tipo_mudar_de_versao() {
    let mut mundo = com_fotografia_em_2(100);
    let antes = leituras(&mundo);
    let mut dominio = dominio_da_compra();
    for tipo in dominio["tipos"].as_array_mut().unwrap() {
        if tipo["nome"] == "reserva" {
            tipo["versao"] = json!(2);
        }
    }
    mundo.reiniciar_com(dominio);
    assert_eq!(leituras(&mundo), antes);
    assert_eq!(
        mundo.banco().aplicadas_na_recuperacao,
        1,
        "a fotografia foi usada, não descartada"
    );
}
