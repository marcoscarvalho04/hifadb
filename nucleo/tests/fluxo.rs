//! Spec 11-fluxo-de-mudancas, critérios C1 a C12.

mod comum;

use std::fs;
use std::io;

use comum::*;
use nucleo::{Entrada, Leitor};

fn ler_tudo(mundo: &Mundo, leitor: &mut Leitor) -> Vec<Entrada> {
    let mut vistas = Vec::new();
    leitor
        .processar_pendentes(&mundo.eco, usize::MAX, |e| {
            vistas.push(e.clone());
            Ok(())
        })
        .unwrap();
    vistas
}

fn ids(entradas: &[Entrada]) -> Vec<String> {
    entradas.iter().map(|e| e.id.clone()).collect()
}

fn ids_do_banco(de: u64, ate: u64) -> Vec<String> {
    (de..=ate).map(|i| format!("banco/p0/{i}")).collect()
}

#[test]
fn c1_entradas_na_ordem_do_registro() {
    let mut mundo = Mundo::novo(100_000);
    for k in 1..=5 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut leitor = Leitor::abrir(&mundo.eco, "teste").unwrap();
    assert_eq!(ids(&ler_tudo(&mundo, &mut leitor)), ids_do_banco(1, 5));
}

#[test]
fn c2_reaberto_continua_de_onde_parou() {
    let mut mundo = Mundo::novo(100_000);
    for k in 1..=3 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut leitor = Leitor::abrir(&mundo.eco, "teste").unwrap();
    ler_tudo(&mundo, &mut leitor);
    for k in 4..=5 {
        mundo.escrever(emissao(CARTAO, k));
    }
    mundo.reiniciar();
    let mut leitor = Leitor::abrir(&mundo.eco, "teste").unwrap();
    assert_eq!(ids(&ler_tudo(&mundo, &mut leitor)), ids_do_banco(4, 5));
}

#[test]
fn c3_leitor_novo_le_desde_o_inicio_inclusive_segmentos_fechados() {
    let mut mundo = Mundo::novo(3);
    for k in 1..=8 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut leitor = Leitor::abrir(&mundo.eco, "novo").unwrap();
    assert_eq!(ids(&ler_tudo(&mundo, &mut leitor)), ids_do_banco(1, 8));
}

#[test]
fn c4_desde_o_fim_recebe_so_o_que_vem_depois() {
    let mut mundo = Mundo::novo(100_000);
    mundo.escrever(emissao(CARTAO, 1));
    let mut leitor = Leitor::abrir_desde_o_fim(&mundo.eco, "fim").unwrap();
    mundo.escrever(emissao(CARTAO, 2));
    assert_eq!(ids(&ler_tudo(&mundo, &mut leitor)), ids_do_banco(2, 2));
}

#[test]
fn c5_maximo_por_chamada() {
    let mut mundo = Mundo::novo(3);
    for k in 1..=7 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut leitor = Leitor::abrir(&mundo.eco, "pagina").unwrap();
    let mut primeira = Vec::new();
    leitor
        .processar_pendentes(&mundo.eco, 4, |e| {
            primeira.push(e.id.clone());
            Ok(())
        })
        .unwrap();
    assert_eq!(primeira, ids_do_banco(1, 4));
    assert_eq!(ids(&ler_tudo(&mundo, &mut leitor)), ids_do_banco(5, 7));
}

#[test]
fn c6_falha_no_tratamento_reentrega() {
    let mut mundo = Mundo::novo(100_000);
    for k in 1..=4 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut leitor = Leitor::abrir(&mundo.eco, "falha").unwrap();
    let resultado = leitor.processar_pendentes(&mundo.eco, usize::MAX, |e| {
        if e.id == "banco/p0/3" {
            Err(io::Error::other("falhou"))
        } else {
            Ok(())
        }
    });
    assert!(resultado.is_err());
    let leitor_de_novo = &mut Leitor::abrir(&mundo.eco, "falha").unwrap();
    assert_eq!(ids(&ler_tudo(&mundo, leitor_de_novo)), ids_do_banco(3, 4));
}

#[test]
fn c7_leitor_parado_nao_impede_escrita() {
    let mut mundo = Mundo::novo(100_000);
    let leitor = Leitor::abrir_desde_o_fim(&mundo.eco, "parado").unwrap();
    for k in 0..1000 {
        assert!(mundo.escrever(emissao(&format!("cartao:{k}"), 1)).aceita());
    }
    assert_eq!(leitor.atraso(&mundo.eco), 1000);
}

#[test]
fn c8_frescor_por_particao() {
    let mut mundo = Mundo::novo(100_000);
    mundo.escrever(emissao(CARTAO, 1));
    mundo.escrever(emissao(CARTAO, 2));
    let mut leitor = Leitor::abrir(&mundo.eco, "frescor").unwrap();
    ler_tudo(&mundo, &mut leitor);
    let ultima = mundo.banco().ultima().unwrap().instante;
    let marca = leitor.frescor()[&("banco".to_string(), 0)];
    assert_eq!((marca.posicao, marca.instante), (2, Some(ultima)));
}

#[test]
fn c9_temporario_de_queda_nao_e_lido_como_posicao() {
    let mut mundo = Mundo::novo(100_000);
    for k in 1..=3 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut leitor = Leitor::abrir(&mundo.eco, "atomico").unwrap();
    ler_tudo(&mundo, &mut leitor);
    let pasta = mundo.diretorio.join("leitores");
    fs::write(pasta.join("atomico.tmp"), b"{\"particoes\": [").unwrap();
    let leitor = Leitor::abrir(&mundo.eco, "atomico").unwrap();
    assert_eq!(leitor.frescor()[&("banco".to_string(), 0)].posicao, 3);
    assert!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(pasta.join("atomico.json")).unwrap())
            .is_ok()
    );
}

#[test]
fn c10_trecho_num_segmento_le_um_arquivo() {
    let mut mundo = Mundo::novo(3);
    for k in 1..=10 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let antes = mundo.banco().segmentos_lidos();
    let trecho = mundo.banco().trecho(3, 2).unwrap(); // posições 4 e 5, no segmento 4–6
    assert_eq!(ids(&trecho), ids_do_banco(4, 5));
    assert_eq!(mundo.banco().segmentos_lidos() - antes, 1);
}

#[test]
fn c11_leitores_independentes() {
    let mut mundo = Mundo::novo(100_000);
    for k in 1..=3 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut a = Leitor::abrir(&mundo.eco, "a").unwrap();
    ler_tudo(&mundo, &mut a);
    let mut b = Leitor::abrir(&mundo.eco, "b").unwrap();
    assert_eq!(ids(&ler_tudo(&mundo, &mut b)), ids_do_banco(1, 3));
}

#[test]
fn c12_nome_invalido_e_recusado() {
    let mundo = Mundo::novo(100_000);
    for nome in ["../fora", "a/b", "Maiuscula", "", "com espaço"] {
        assert!(Leitor::abrir(&mundo.eco, nome).is_err(), "{nome:?}");
    }
}

#[test]
fn desfazer_volta_a_ultima_posicao_confirmada() {
    let mut mundo = Mundo::novo(100_000);
    for k in 1..=4 {
        mundo.escrever(emissao(CARTAO, k));
    }
    let mut leitor = Leitor::abrir(&mundo.eco, "desfaz").unwrap();
    leitor.entregar(&mundo.eco, 2, |_| Ok(())).unwrap();
    leitor.confirmar().unwrap();
    leitor.entregar(&mundo.eco, 2, |_| Ok(())).unwrap();
    leitor.desfazer();
    leitor.confirmar().unwrap();
    assert_eq!(leitor.frescor()[&("banco".to_string(), 0)].posicao, 2);
    let reaberto = &mut Leitor::abrir(&mundo.eco, "desfaz").unwrap();
    assert_eq!(ids(&ler_tudo(&mundo, reaberto)), ids_do_banco(3, 4));
}
