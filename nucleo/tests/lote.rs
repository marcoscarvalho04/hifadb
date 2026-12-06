//! Spec 09-escrita-em-lote, critérios C1 a C9.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use comum::*;
use nucleo::{Decisao, indice_da_particao};
use serde_json::{Value, json};

fn aceita(d: &Decisao) -> bool {
    matches!(d, Decisao::Aceita { .. })
}

fn emissao_recusada(cartao: &str) -> Value {
    json!({"tipo": "emissao", "papeis": {"cartao": cartao}, "dados": {"limite": brl(10)},
           "autor": "sistema:intruso", "proposito": "emitir_cartao"})
}

/// Todos os arquivos de um diretório, pelo caminho relativo.
fn arquivos(raiz: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visitar(raiz: &Path, dir: &Path, saida: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap().map(Result::unwrap) {
            let caminho = e.path();
            if caminho.is_dir() {
                visitar(raiz, &caminho, saida);
            } else {
                let relativo = caminho
                    .strip_prefix(raiz)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                saida.insert(relativo, fs::read(&caminho).unwrap());
            }
        }
    }
    let mut saida = BTreeMap::new();
    visitar(raiz, raiz, &mut saida);
    saida
}

fn sequencia() -> Vec<Value> {
    vec![
        emissao(CARTAO, 5000),
        reserva("R1", 100, SETE_DIAS),
        emissao_recusada(OUTRO),
        reserva("R2", 200, SETE_DIAS),
        emissao(OUTRO, 1000),
        reserva("R3", 300, SETE_DIAS),
        reserva("R1", 100, SETE_DIAS),
    ]
}

#[test]
fn c1_uma_decisao_por_acontecimento_na_ordem_de_entrada() {
    let mut mundo = Mundo::novo(100_000);
    let decisoes = mundo.lote(vec![
        emissao(CARTAO, 5000),
        emissao_recusada(OUTRO),
        reserva("R1", 100, SETE_DIAS),
    ]);
    assert_eq!(decisoes.len(), 3);
    assert!(aceita(&decisoes[0]));
    assert!(!aceita(&decisoes[1]));
    assert!(aceita(&decisoes[2]));
}

#[test]
fn c2_lote_e_escritas_uma_a_uma_deixam_os_mesmos_arquivos() {
    // Limite 3: as sete escritas atravessam o limite de segmento.
    let mut um_a_um = Mundo::novo(3);
    for a in sequencia() {
        um_a_um.escrever(a);
    }
    let mut em_lote = Mundo::novo(3);
    em_lote.lote(sequencia());
    let (a, b) = (arquivos(&um_a_um.diretorio), arquivos(&em_lote.diretorio));
    assert!(
        a.keys().any(|k| k.ends_with(".indice.json")),
        "o lote fechou um segmento"
    );
    assert_eq!(a, b);
}

#[test]
fn c3_cada_acontecimento_ve_os_efeitos_dos_anteriores_do_lote() {
    let mut mundo = Mundo::novo(100_000);
    let decisoes = mundo.lote(vec![
        emissao(CARTAO, 100),
        reserva("R1", 60, SETE_DIAS),
        reserva("R2", 60, SETE_DIAS),
    ]);
    assert!(aceita(&decisoes[1]));
    assert!(
        !aceita(&decisoes[2]),
        "o segundo débito violaria nunca_negativo"
    );
}

#[test]
fn c4_mesma_chave_duas_vezes_no_lote() {
    let mut mundo = Mundo::novo(100_000);
    let decisoes = mundo.lote(vec![
        emissao(CARTAO, 5000),
        reserva("R1", 100, SETE_DIAS),
        reserva("R1", 100, SETE_DIAS),
    ]);
    assert_eq!(decisoes[1], decisoes[2]);
    assert_eq!(mundo.banco().total(), 2);
}

#[test]
fn c5_uma_sincronizacao_por_lote_numa_particao() {
    let mut mundo = Mundo::novo(100_000);
    let antes = mundo.banco().sincronizacoes();
    let mut lote = vec![emissao(CARTAO, 5000)];
    lote.extend((0..20).map(|i| reserva(&format!("R{i}"), 1, SETE_DIAS)));
    let decisoes = mundo.lote(lote);
    assert!(decisoes.iter().all(aceita));
    assert_eq!(mundo.banco().sincronizacoes() - antes, 1);
}

#[test]
fn c6_uma_sincronizacao_em_cada_particao_tocada_e_nenhuma_nas_demais() {
    let mut mundo = Mundo::com_particoes(4);
    let cartoes: Vec<String> = (0..40).map(|i| format!("cartao:{i}")).collect();
    let indices: Vec<u32> = cartoes.iter().map(|c| indice_da_particao(c, 4)).collect();
    // Dois cartões de cada uma de duas partições; as outras duas não são tocadas.
    let alvo = [
        indices[0],
        indices.iter().copied().find(|i| *i != indices[0]).unwrap(),
    ];
    let escolhidos: Vec<&String> = cartoes
        .iter()
        .zip(&indices)
        .filter(|(_, i)| alvo.contains(i))
        .map(|(c, _)| c)
        .take(4)
        .collect();
    let antes: Vec<u64> = (0..4)
        .map(|i| mundo.eco.particao("banco", i).sincronizacoes())
        .collect();
    let decisoes = mundo.lote(escolhidos.iter().map(|c| emissao(c, 10)).collect());
    assert!(decisoes.iter().all(aceita));
    for i in 0..4 {
        let feitas = mundo.eco.particao("banco", i).sincronizacoes() - antes[i as usize];
        assert_eq!(feitas, u64::from(alvo.contains(&i)), "partição {i}");
    }
}

#[test]
fn c7_lote_so_de_recusas_nao_sincroniza() {
    let mut mundo = Mundo::novo(100_000);
    let antes = mundo.banco().sincronizacoes();
    let decisoes = mundo.lote(vec![emissao_recusada(CARTAO), emissao_recusada(CARTAO)]);
    assert!(!decisoes.iter().any(aceita));
    assert_eq!(mundo.banco().sincronizacoes(), antes);
}

#[test]
fn c8_aceitos_do_lote_sobrevivem_a_reabrir_sem_fotografia() {
    let mut mundo = Mundo::novo(100_000);
    mundo.lote(vec![
        emissao(CARTAO, 5000),
        reserva("R1", 100, SETE_DIAS),
        emissao(OUTRO, 700),
    ]);
    mundo.reiniciar();
    assert!(!mundo.banco().caminho_da_fotografia().exists());
    assert_eq!(
        mundo.ler("limite_disponivel"),
        Some(serde_json::from_value(brl(4900)).unwrap())
    );
    assert_eq!(
        mundo.eco.ler(OUTRO, "limite_disponivel"),
        Some(serde_json::from_value(brl(700)).unwrap())
    );
}

#[test]
fn c9_escrever_e_o_lote_de_um() {
    let mut mundo = Mundo::novo(100_000);
    let antes = mundo.banco().sincronizacoes();
    mundo.escrever(emissao(CARTAO, 5000));
    mundo.escrever(reserva("R1", 100, SETE_DIAS));
    assert_eq!(mundo.banco().sincronizacoes() - antes, 2);
}

#[test]
fn c5_lote_que_atravessa_o_limite_sincroniza_mais_uma_vez_por_segmento_fechado() {
    // Limite 3: sete aceitos fecham dois segmentos (posições 1–3 e 4–6) e deixam um no aberto.
    let mut mundo = Mundo::novo(3);
    let antes = mundo.banco().sincronizacoes();
    let mut lote = vec![emissao(CARTAO, 5000)];
    lote.extend((0..6).map(|i| reserva(&format!("R{i}"), 1, SETE_DIAS)));
    let decisoes = mundo.lote(lote);
    assert!(decisoes.iter().all(aceita));
    assert_eq!(mundo.banco().sincronizacoes() - antes, 1 + 2);
}

#[test]
fn c5_lote_cujo_ultimo_aceito_fecha_o_segmento_nao_sincroniza_de_novo() {
    // Limite 3 e segmento vazio: o terceiro aceito fecha o segmento, e nada fica pendente no aberto.
    let mut mundo = Mundo::novo(3);
    let antes = mundo.banco().sincronizacoes();
    let decisoes = mundo.lote(vec![
        emissao(CARTAO, 5000),
        reserva("R1", 1, SETE_DIAS),
        reserva("R2", 1, SETE_DIAS),
    ]);
    assert!(decisoes.iter().all(aceita));
    assert_eq!(mundo.banco().sincronizacoes() - antes, 1);
    assert_eq!(mundo.banco().memoria().entradas_do_segmento_aberto, 0);
}
