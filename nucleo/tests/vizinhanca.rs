//! Spec 12-vizinhanca, critérios C1 a C11.

mod comum;

use std::fs;

use comum::*;
use nucleo::{Filtro, Ligacao, Vizinhanca};
use serde_json::{Value, json};

const MARIA: &str = "pessoa:Maria";

fn pedido(n: u32, comprador: &str) -> Value {
    json!({"tipo": "pedido_criado",
           "papeis": {"pedido": format!("pedido:{n}"), "comprador": comprador, "loja": "loja:Fones",
                      "reserva": format!("reserva:R{n}@{CARTAO}")},
           "dados": {"vigente": {"t": "booleano", "v": true}},
           "autor": "sistema:checkout", "proposito": "concluir_compra"})
}

fn tudo() -> Filtro {
    Filtro::default()
}

fn processar(mundo: &Mundo, v: &mut Vizinhanca) {
    v.processar_pendentes(&mundo.eco, usize::MAX).unwrap();
}

#[test]
fn c1_sentido_de_volta() {
    let mut mundo = Mundo::novo(100_000);
    let id = mundo.escrever(pedido(1, MARIA)).id().unwrap().to_string();
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    let ligacoes = v.ligacoes_de(MARIA, &tudo());
    assert_eq!(ligacoes.len(), 1);
    assert_eq!(
        (
            ligacoes[0].acontecimento.as_str(),
            ligacoes[0].papel.as_str()
        ),
        (id.as_str(), "comprador")
    );
}

#[test]
fn c2_escrita_legivel_antes_da_vizinhanca() {
    let mut mundo = Mundo::novo(100_000);
    let v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    assert!(mundo.escrever(pedido(1, MARIA)).aceita());
    assert!(mundo.eco.ler("pedido:1", "pedido_vigente").is_some());
    assert!(v.ligacoes_de(MARIA, &tudo()).is_empty());
}

#[test]
fn c3_referencia_nos_dados_vira_ligacao_com_caminho_do_campo() {
    let dominio = json!({
        "relacoes": [],
        "tipos": [{"nome": "entrega", "fonte": "banco", "papeis": ["pedido"], "ancora": "pedido",
                   "permissao": {"texto": "Só a logística.", "autores": ["sistema:logistica"], "proposito": "entregar"}}]
    });
    let mut mundo = Mundo::com_dominio(dominio, 100_000);
    mundo.escrever(json!({"tipo": "entrega", "papeis": {"pedido": "pedido:1"},
        "dados": {"destino": {"t": "registro", "v": {"endereco": {"t": "referencia", "v": "endereco:9"}}}},
        "autor": "sistema:logistica", "proposito": "entregar"}));
    let mut v = Vizinhanca::abrir(&mundo.eco, 2).unwrap();
    processar(&mundo, &mut v);
    let ligacoes = v.ligacoes_de("endereco:9", &tudo());
    assert_eq!(ligacoes.len(), 1);
    assert_eq!(ligacoes[0].papel, "destino.endereco");
}

#[test]
fn c4_ligacao_traz_tipo_instante_e_sensibilidade() {
    let mut mundo = Mundo::novo(100_000);
    mundo.escrever(pedido(1, MARIA));
    let entrada = mundo
        .eco
        .particao_de("marketplace", "pedido:1")
        .ultima()
        .unwrap()
        .clone();
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    let l = &v.ligacoes_de(MARIA, &tudo())[0];
    assert_eq!(
        (l.tipo.as_str(), l.instante, l.sensibilidade.as_str()),
        (
            "pedido_criado",
            entrada.instante,
            entrada.sensibilidade.as_str()
        )
    );
}

#[test]
fn c5_frescor() {
    let mut mundo = Mundo::novo(100_000);
    mundo.escrever(pedido(1, MARIA));
    mundo.escrever(pedido(2, MARIA));
    let ultima = mundo
        .eco
        .particao_de("marketplace", "pedido:1")
        .ultima()
        .unwrap()
        .instante;
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    let marca = v.frescor()[&("marketplace".to_string(), 0)];
    assert_eq!((marca.posicao, marca.instante), (2, Some(ultima)));
}

#[test]
fn c6_reaberta_tem_as_mesmas_ligacoes() {
    let mut mundo = Mundo::novo(100_000);
    for n in 1..=3 {
        mundo.escrever(pedido(n, MARIA));
    }
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    let antes = v.ligacoes_de(MARIA, &tudo());
    drop(v);
    mundo.reiniciar();
    let v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    assert_eq!(v.ligacoes_de(MARIA, &tudo()), antes);
    assert_eq!(v.atraso(&mundo.eco), 0);
}

#[test]
fn c7_reprocessar_nao_duplica() {
    let mut mundo = Mundo::novo(100_000);
    for n in 1..=3 {
        mundo.escrever(pedido(n, MARIA));
    }
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    drop(v);
    // Queda depois de gravar as ligações e antes de gravar a posição: a posição volta ao início.
    fs::remove_file(mundo.diretorio.join("leitores/vizinhanca.json")).unwrap();
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    assert_eq!(v.ligacoes_de(MARIA, &tudo()).len(), 3);
    drop(v);
    let v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    assert_eq!(v.ligacoes_de(MARIA, &tudo()).len(), 3);
}

#[test]
fn c8_filtro_por_tipo() {
    let mut mundo = Mundo::novo(100_000);
    mundo.escrever(emissao(CARTAO, 5000));
    mundo.escrever(reserva("R1", 100, SETE_DIAS));
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    let filtro = Filtro {
        tipo: Some("reserva".into()),
        ..tudo()
    };
    let ligacoes = v.ligacoes_de(CARTAO, &filtro);
    assert_eq!(ligacoes.len(), 1);
    assert!(ligacoes.iter().all(|l| l.tipo == "reserva"));
}

fn instantes(ligacoes: &[Ligacao]) -> Vec<i64> {
    ligacoes.iter().map(|l| l.instante).collect()
}

#[test]
fn c9_filtro_por_periodo_inclusivo() {
    let mut mundo = Mundo::novo(100_000);
    for n in 1..=6 {
        mundo.escrever(pedido(n, MARIA)); // instantes 1 a 6
    }
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    let filtro = Filtro {
        desde: Some(2),
        ate: Some(4),
        ..tudo()
    };
    assert_eq!(instantes(&v.ligacoes_de(MARIA, &filtro)), vec![2, 3, 4]);
}

#[test]
fn c10_supernodo_examina_so_a_fatia() {
    let mut mundo = Mundo::novo(100_000);
    let lote: Vec<Value> = (1..=10_000).map(|n| pedido(n, MARIA)).collect();
    mundo.lote(lote); // instantes 1 a 10.000
    let mut v = Vizinhanca::abrir(&mundo.eco, 4).unwrap();
    processar(&mundo, &mut v);
    let antes = v.ligacoes_examinadas();
    let filtro = Filtro {
        tipo: Some("pedido_criado".into()),
        desde: Some(5001),
        ate: Some(5010),
    };
    let ligacoes = v.ligacoes_de(MARIA, &filtro);
    assert_eq!(ligacoes.len(), 10);
    assert!(
        v.ligacoes_examinadas() - antes <= 11,
        "{}",
        v.ligacoes_examinadas() - antes
    );
}

#[test]
fn c11_posicao_nunca_passa_das_ligacoes_gravadas() {
    let mut mundo = Mundo::novo(100_000);
    for n in 1..=5 {
        mundo.escrever(pedido(n, MARIA));
    }
    let mut v = Vizinhanca::abrir(&mundo.eco, 1).unwrap();
    v.processar_pendentes(&mundo.eco, 3).unwrap();
    let posicao: Value = serde_json::from_slice(
        &fs::read(mundo.diretorio.join("leitores/vizinhanca.json")).unwrap(),
    )
    .unwrap();
    let lida = posicao["particoes"][0]["posicao"].as_u64().unwrap();
    let gravadas = fs::read_to_string(mundo.diretorio.join("vizinhanca/v0.jsonl")).unwrap();
    for n in 1..=lida {
        assert!(
            gravadas.contains(&format!("\"acontecimento\":\"marketplace/p0/{n}\"")),
            "falta a {n}"
        );
    }
}

#[test]
fn linha_cortada_por_queda_nao_contamina_a_seguinte() {
    let mut mundo = Mundo::novo(100_000);
    mundo.escrever(pedido(1, MARIA));
    let mut v = Vizinhanca::abrir(&mundo.eco, 1).unwrap();
    processar(&mundo, &mut v);
    drop(v);
    let arquivo = mundo.diretorio.join("vizinhanca/v0.jsonl");
    let mut conteudo = fs::read(&arquivo).unwrap();
    conteudo.extend_from_slice(b"{\"entidade\":\"pessoa:Maria\",\"acont");
    fs::write(&arquivo, conteudo).unwrap();
    mundo.escrever(pedido(2, MARIA));
    let mut v = Vizinhanca::abrir(&mundo.eco, 1).unwrap();
    processar(&mundo, &mut v);
    drop(v);
    let v = Vizinhanca::abrir(&mundo.eco, 1).unwrap();
    assert_eq!(v.ligacoes_de(MARIA, &tudo()).len(), 2);
}
