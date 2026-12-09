//! Spec 48-buscar-perto-e-varias-origens, critérios C1 a C4 e C6 a C8.

mod comum;

use comum::*;
use nucleo::{Agrupamento, Busca, Chave, Orcamento, Travessia, Vista, Vizinhanca, atravessar};
use serde_json::{Value, json};

fn tipo(nome: &str, papeis: &[&str], sensibilidade: &str, efeito: Option<&str>) -> Value {
    let mut t = json!({"nome": nome, "fonte": "banco", "papeis": papeis, "ancora": papeis[0],
           "permissao": {"texto": "Teste.", "autores": ["sistema:camara"], "proposito": "carregar"},
           "sensibilidade": sensibilidade});
    if let Some(r) = efeito {
        t["efeitos"] = json!([{"papel": papeis[0], "relacao": r, "operacao": "=", "campo": "v"}]);
    }
    t
}

fn dominio() -> Value {
    json!({"relacoes": [{"nome": "descricao", "significado": "d", "tipo": "texto", "dona": "banco"}],
           "tipos": [tipo("votacao_realizada", &["votacao"], "comum", Some("descricao")),
                     tipo("objeto", &["votacao", "proposicao"], "comum", None),
                     tipo("segredo", &["votacao", "proposicao"], "saude", None),
                     tipo("voto", &["votacao", "deputado"], "comum", None)],
           "propositos": {"consultar": ["comum"], "medico": ["comum", "saude"]}})
}

fn escrever(m: &mut Mundo, tipo: &str, papeis: Value, dados: Value) {
    let d = m.escrever(json!({"tipo": tipo, "papeis": papeis, "dados": dados,
                              "autor": "sistema:camara", "proposito": "carregar"}));
    assert!(d.aceita(), "{d:?}");
}

/// votacao:1 e votacao:2 têm a mesma descrição; 1 é da proposicao:A, 2 da proposicao:B; 3 só está ligada a A por um
/// acontecimento sensível. Os deputados a e b votaram na 1; b e c na 2.
fn mundo() -> (Mundo, Vizinhanca, Busca) {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    for v in ["1", "2", "3"] {
        escrever(
            &mut m,
            "votacao_realizada",
            json!({"votacao": format!("votacao:{v}")}),
            json!({"v": {"t": "texto", "v": "Aprovado em primeiro turno"}}),
        );
    }
    escrever(
        &mut m,
        "objeto",
        json!({"votacao": "votacao:1", "proposicao": "proposicao:A"}),
        json!({}),
    );
    escrever(
        &mut m,
        "objeto",
        json!({"votacao": "votacao:2", "proposicao": "proposicao:B"}),
        json!({}),
    );
    escrever(
        &mut m,
        "segredo",
        json!({"votacao": "votacao:3", "proposicao": "proposicao:A"}),
        json!({}),
    );
    for (v, d) in [("1", "a"), ("1", "b"), ("2", "b"), ("2", "c")] {
        escrever(
            &mut m,
            "voto",
            json!({"votacao": format!("votacao:{v}"), "deputado": format!("deputado:{d}")}),
            json!({}),
        );
    }
    let mut v = Vizinhanca::abrir(&m.eco, 2).unwrap();
    v.processar_pendentes(&m.eco, usize::MAX).unwrap();
    let mut b = Busca::abrir(&m.eco).unwrap();
    b.processar_pendentes(&m.eco, usize::MAX).unwrap();
    (m, v, b)
}

fn perto(
    m: &Mundo,
    v: &Vizinhanca,
    b: &Busca,
    com: &str,
    proposito: &str,
    maximo: usize,
) -> (Vec<String>, bool) {
    let alcancadas = m.eco.dominio.propositos.get(proposito);
    let aceita = v.junto_de(com, alcancadas);
    let (achados, cortado) = b.buscar_onde("primeiro turno", proposito, None, maximo, &aceita);
    (achados.into_iter().map(|a| a.entidade).collect(), cortado)
}

#[test]
fn c1_so_as_ligadas_a_com() {
    let (m, v, b) = mundo();
    assert_eq!(
        perto(&m, &v, &b, "proposicao:A", "consultar", 50).0,
        ["votacao:1"]
    );
    assert_eq!(
        perto(&m, &v, &b, "proposicao:B", "consultar", 50).0,
        ["votacao:2"]
    );
}

#[test]
fn c2_com_sem_ligacoes_nao_acha_nada() {
    let (m, v, b) = mundo();
    assert!(
        perto(&m, &v, &b, "proposicao:Z", "consultar", 50)
            .0
            .is_empty()
    );
}

#[test]
fn c3_acontecimento_sensivel_nao_liga() {
    let (m, v, b) = mundo();
    assert_eq!(
        perto(&m, &v, &b, "proposicao:A", "consultar", 50).0,
        ["votacao:1"]
    );
    assert_eq!(
        perto(&m, &v, &b, "proposicao:A", "medico", 50).0,
        ["votacao:1", "votacao:3"]
    );
}

#[test]
fn c4_maximo_conta_so_os_que_passaram() {
    let (m, v, b) = mundo();
    assert_eq!(
        perto(&m, &v, &b, "proposicao:A", "medico", 1),
        (vec!["votacao:1".to_string()], true)
    );
    assert_eq!(
        perto(&m, &v, &b, "proposicao:A", "consultar", 1),
        (vec!["votacao:1".to_string()], false)
    );
}

fn travessia(origens: &[&str]) -> Travessia {
    Travessia {
        origens: origens.iter().map(|o| o.to_string()).collect(),
        proposito: "consultar".into(),
        orcamento: Orcamento {
            saltos: 1,
            ..Orcamento::default()
        },
        tipos: vec!["voto".into()],
        agrupar: Some(Agrupamento {
            por: Chave::Papel("deputado".into()),
            somar: None,
        }),
        ..Travessia::default()
    }
}

#[test]
fn c6_c7_varias_origens_cada_acontecimento_uma_vez() {
    let (m, v, _) = mundo();
    let r = atravessar(&m.eco, &v, &travessia(&["votacao:1", "votacao:2"])).unwrap();
    assert_eq!(r.entidades["votacao:1"], 0);
    assert_eq!(r.entidades["votacao:2"], 0);
    assert!(r.entidades.contains_key("deputado:a") && r.entidades.contains_key("deputado:c"));
    assert_eq!(r.acontecimentos.len(), 4);
    let grupos: Vec<(&str, u64)> = r
        .grupos
        .iter()
        .map(|g| (g.chave.as_str(), g.contagem))
        .collect();
    assert_eq!(
        grupos,
        [("deputado:b", 2), ("deputado:a", 1), ("deputado:c", 1)]
    );
    // De dois deputados que votaram juntos na votação 1, o voto de cada um conta uma vez.
    let r = atravessar(&m.eco, &v, &travessia(&["deputado:a", "deputado:b"])).unwrap();
    assert_eq!(r.acontecimentos.len(), 3);
}

#[test]
fn c8_origens_sem_ligacoes() {
    let (m, v, _) = mundo();
    let r = atravessar(&m.eco, &v, &travessia(&["votacao:1", "votacao:9"])).unwrap();
    assert_eq!(r.origens_sem_ligacoes, ["votacao:9"]);
    assert!(!r.origem_sem_ligacoes);
    let r = atravessar(&m.eco, &v, &travessia(&["votacao:8", "votacao:9"])).unwrap();
    assert!(r.origem_sem_ligacoes);
}

/// C7: o voto de a na votação 1 cita as duas origens (votacao:1 e deputado:a); ele é atravessado, listado e contado
/// uma vez só.
#[test]
fn c7_acontecimento_que_cita_duas_origens_conta_uma_vez() {
    let (m, v, _) = mundo();
    let mut t = travessia(&["votacao:1", "deputado:a"]);
    t.detalhe = true;
    let r = atravessar(&m.eco, &v, &t).unwrap();
    let ids: Vec<&String> = r.acontecimentos.iter().collect();
    let unicos: std::collections::HashSet<&String> = ids.iter().copied().collect();
    assert_eq!(ids.len(), unicos.len());
    assert_eq!(
        r.acontecimentos.len(),
        2,
        "votos de a e b na 1; o de a cita as duas origens"
    );
    assert_eq!(r.detalhe.len(), 2);
    let grupos: Vec<(&str, u64)> = r
        .grupos
        .iter()
        .map(|g| (g.chave.as_str(), g.contagem))
        .collect();
    assert_eq!(grupos, [("deputado:a", 1), ("deputado:b", 1)]);
}

/// Spec 51, C4: o parcial com `com` só traz as ligadas a ela. "primeiro zzz" não casa inteiro em nenhuma votação.
#[test]
fn spec51_c4_parcial_respeita_com() {
    let (m, v, b) = mundo();
    let alcancadas = m.eco.dominio().propositos.get("consultar");
    let aceita = v.junto_de("proposicao:A", alcancadas);
    let (achados, _) = b.buscar_onde("primeiro zzz", "consultar", None, 50, &aceita);
    let entidades: Vec<&str> = achados.iter().map(|a| a.entidade.as_str()).collect();
    assert_eq!(entidades, ["votacao:1"]);
    assert_eq!(achados[0].faltaram, ["zzz"]);
}
