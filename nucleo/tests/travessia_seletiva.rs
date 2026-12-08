//! Spec 45-travessia-seletiva, critérios C1 a C11.

mod comum;

use comum::*;
use nucleo::{Agrupamento, Chave, Grupo, Orcamento, Resultado, Travessia, Vizinhanca, atravessar};
use serde_json::{Value, json};

fn tipo(nome: &str, papeis: &[&str], sensibilidade: &str) -> Value {
    json!({"nome": nome, "fonte": "banco", "papeis": papeis, "ancora": papeis[0],
           "permissao": {"texto": "Teste.", "autores": ["sistema:camara"], "proposito": "carregar"},
           "sensibilidade": sensibilidade})
}

fn dominio() -> Value {
    json!({"relacoes": [],
           "tipos": [tipo("voto", &["votacao", "deputado"], "comum"),
                     tipo("objeto", &["votacao", "proposicao"], "comum"),
                     tipo("despesa", &["deputado", "fornecedor"], "comum"),
                     tipo("consulta", &["deputado", "clinica"], "saude")],
           "propositos": {"consultar": ["comum"], "medico": ["comum", "saude"]}})
}

fn escrever(m: &mut Mundo, tipo: &str, papeis: Value, dados: Value) {
    let d = m.escrever(json!({"tipo": tipo, "papeis": papeis, "dados": dados,
                              "autor": "sistema:camara", "proposito": "carregar"}));
    assert!(d.aceita(), "{d:?}");
}

fn brl_(reais: i64) -> Value {
    json!({"t": "quantia", "q": reais, "u": "BRL"})
}

/// votacao:1 tem três votos (a Sim, b Não, c Sim) e um objeto; a pagou x duas vezes (100, 50) e y uma (300); b pagou
/// x (10); a foi à clínica (sensível).
fn mundo() -> (Mundo, Vizinhanca) {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    for (dep, voto) in [("a", "Sim"), ("b", "Não"), ("c", "Sim")] {
        escrever(
            &mut m,
            "voto",
            json!({"votacao": "votacao:1", "deputado": format!("deputado:{dep}")}),
            json!({"voto": {"t": "texto", "v": voto}}),
        );
    }
    escrever(
        &mut m,
        "objeto",
        json!({"votacao": "votacao:1", "proposicao": "proposicao:9"}),
        json!({}),
    );
    for (dep, forn, valor) in [
        ("a", "x", 100),
        ("a", "x", 50),
        ("a", "y", 300),
        ("b", "x", 10),
    ] {
        escrever(
            &mut m,
            "despesa",
            json!({"deputado": format!("deputado:{dep}"), "fornecedor": format!("fornecedor:{forn}")}),
            json!({"valor": brl_(valor)}),
        );
    }
    escrever(
        &mut m,
        "consulta",
        json!({"deputado": "deputado:a", "clinica": "clinica:1"}),
        json!({}),
    );
    let mut v = Vizinhanca::abrir(&m.eco, 2).unwrap();
    v.processar_pendentes(&m.eco, usize::MAX).unwrap();
    (m, v)
}

fn travessia(origem: &str) -> Travessia {
    Travessia {
        origem: origem.into(),
        proposito: "consultar".into(),
        orcamento: Orcamento {
            saltos: 1,
            ..Orcamento::default()
        },
        ..Travessia::default()
    }
}

fn rodar(m: &Mundo, v: &Vizinhanca, t: &Travessia) -> Resultado {
    atravessar(&m.eco, v, t).unwrap()
}

fn por(chave: Chave, somar: Option<&str>) -> Option<Agrupamento> {
    Some(Agrupamento {
        por: chave,
        somar: somar.map(str::to_string),
    })
}

fn chaves(grupos: &[Grupo]) -> Vec<(&str, u64)> {
    grupos
        .iter()
        .map(|g| (g.chave.as_str(), g.contagem))
        .collect()
}

#[test]
fn c1_so_os_tipos_pedidos() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            tipos: vec!["voto".into()],
            ..travessia("votacao:1")
        },
    );
    assert_eq!(r.acontecimentos.len(), 3);
    assert!(!r.entidades.contains_key("proposicao:9"));
    assert!(r.entidades.contains_key("deputado:b"));
}

#[test]
fn c2_so_os_que_tambem_citam() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            com: Some("deputado:b".into()),
            detalhe: true,
            ..travessia("votacao:1")
        },
    );
    assert_eq!(r.detalhe.len(), 1);
    assert_eq!(r.detalhe[0].papeis["deputado"], "deputado:b");
}

#[test]
fn c3_fora_do_proposito_nem_lista_nem_conta() {
    let (m, v) = mundo();
    let t = Travessia {
        tipos: vec!["consulta".into()],
        com: Some("clinica:1".into()),
        agrupar: por(Chave::Papel("clinica".into()), None),
        ..travessia("deputado:a")
    };
    let r = rodar(&m, &v, &t);
    assert!(r.acontecimentos.is_empty() && r.grupos.is_empty());
    let r = rodar(
        &m,
        &v,
        &Travessia {
            proposito: "medico".into(),
            ..t
        },
    );
    assert_eq!(chaves(&r.grupos), [("clinica:1", 1)]);
}

#[test]
fn c4_c5_paginas_cobrem_tudo_sem_repetir() {
    let (m, v) = mundo();
    let inteira = rodar(
        &m,
        &v,
        &Travessia {
            detalhe: true,
            ..travessia("votacao:1")
        },
    );
    assert_eq!(inteira.acontecimentos.len(), 4);
    assert_eq!(inteira.proximo, None);
    let pagina = |pular| {
        let mut t = Travessia {
            pular,
            detalhe: true,
            ..travessia("votacao:1")
        };
        t.orcamento.acontecimentos = 3;
        rodar(&m, &v, &t)
    };
    let primeira = pagina(0);
    assert_eq!(primeira.proximo, Some(3));
    let segunda = pagina(3);
    assert_eq!(segunda.proximo, None);
    let juntas: Vec<String> = primeira
        .acontecimentos
        .iter()
        .chain(&segunda.acontecimentos)
        .cloned()
        .collect();
    assert_eq!(juntas, inteira.acontecimentos);
    let detalhes: Vec<String> = primeira
        .detalhe
        .iter()
        .chain(&segunda.detalhe)
        .map(|e| e.id.clone())
        .collect();
    assert_eq!(detalhes, inteira.acontecimentos);
}

#[test]
fn c6_agrupa_pela_entidade_no_papel() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            agrupar: por(Chave::Papel("deputado".into()), None),
            ..travessia("fornecedor:x")
        },
    );
    assert_eq!(chaves(&r.grupos), [("deputado:a", 2), ("deputado:b", 1)]);
}

#[test]
fn c7_agrupa_pelo_valor_do_dado() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            agrupar: por(Chave::Dado("voto".into()), None),
            ..travessia("votacao:1")
        },
    );
    assert_eq!(chaves(&r.grupos), [("Sim", 2), ("Não", 1)]);
}

#[test]
fn c8_c9_soma_por_unidade_e_ordena_pela_soma() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            agrupar: por(Chave::Papel("fornecedor".into()), Some("valor")),
            ..travessia("deputado:a")
        },
    );
    let somas: Vec<(&str, u64, i64)> = r
        .grupos
        .iter()
        .map(|g| (g.chave.as_str(), g.contagem, g.soma["BRL"]))
        .collect();
    assert_eq!(somas, [("fornecedor:y", 1, 300), ("fornecedor:x", 2, 150)]);
}

#[test]
fn c9_empate_pela_chave() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            agrupar: por(Chave::Papel("deputado".into()), None),
            ..travessia("votacao:1")
        },
    );
    assert_eq!(
        chaves(&r.grupos),
        [("deputado:a", 1), ("deputado:b", 1), ("deputado:c", 1)]
    );
}

#[test]
fn c10_grupos_contam_alem_da_pagina() {
    let (m, v) = mundo();
    let mut t = Travessia {
        agrupar: por(Chave::Dado("voto".into()), None),
        ..travessia("votacao:1")
    };
    t.orcamento.acontecimentos = 1;
    let r = rodar(&m, &v, &t);
    assert_eq!(r.acontecimentos.len(), 1);
    assert_eq!(chaves(&r.grupos), [("Sim", 2), ("Não", 1)]);
}

#[test]
fn c11_maximo_de_grupos() {
    let (m, v) = mundo();
    let t = Travessia {
        agrupar: por(Chave::Papel("deputado".into()), None),
        maximo_de_grupos: 2,
        ..travessia("votacao:1")
    };
    let r = rodar(&m, &v, &t);
    assert_eq!(r.grupos.len(), 2);
    assert!(r.grupos_cortados);
    let r = rodar(
        &m,
        &v,
        &Travessia {
            maximo_de_grupos: 3,
            ..t
        },
    );
    assert!(!r.grupos_cortados);
}

/// Com `somar`, soma empatada desempata pela chave, não pela contagem.
#[test]
fn c9_com_somar_empate_pela_chave() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    for (forn, valor) in [("a", 30), ("z", 10), ("z", 20)] {
        escrever(
            &mut m,
            "despesa",
            json!({"deputado": "deputado:d", "fornecedor": format!("fornecedor:{forn}")}),
            json!({"valor": brl_(valor)}),
        );
    }
    let mut v = Vizinhanca::abrir(&m.eco, 2).unwrap();
    v.processar_pendentes(&m.eco, usize::MAX).unwrap();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            agrupar: por(Chave::Papel("fornecedor".into()), Some("valor")),
            ..travessia("deputado:d")
        },
    );
    assert_eq!(
        chaves(&r.grupos),
        [("fornecedor:a", 1), ("fornecedor:z", 2)]
    );
}

// ---------- spec 49: filtro por dado ----------

fn mapa(pares: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
    pares
        .iter()
        .map(|(d, v)| (d.to_string(), v.to_string()))
        .collect()
}

#[test]
fn spec49_c1_onde_so_os_que_tem_o_valor() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            onde: mapa(&[("voto", "Sim")]),
            detalhe: true,
            ..travessia("votacao:1")
        },
    );
    let deputados: Vec<&str> = r
        .detalhe
        .iter()
        .map(|e| e.papeis["deputado"].as_str())
        .collect();
    assert_eq!(deputados, ["deputado:a", "deputado:c"]);
    // O objeto não tem o dado voto: não passa.
    assert!(!r.entidades.contains_key("proposicao:9"));
}

#[test]
fn spec49_c2_exceto_so_os_que_tem_outro_valor() {
    let (m, v) = mundo();
    let r = rodar(
        &m,
        &v,
        &Travessia {
            exceto: mapa(&[("voto", "Sim")]),
            detalhe: true,
            ..travessia("votacao:1")
        },
    );
    let deputados: Vec<&str> = r
        .detalhe
        .iter()
        .map(|e| e.papeis["deputado"].as_str())
        .collect();
    assert_eq!(deputados, ["deputado:b"]);
}

#[test]
fn spec49_c3_c4_barrado_nao_conta_e_atravessados_conta_alem_da_pagina() {
    let (m, v) = mundo();
    let mut t = Travessia {
        onde: mapa(&[("voto", "Sim")]),
        agrupar: por(Chave::Papel("deputado".into()), None),
        ..travessia("votacao:1")
    };
    t.orcamento.acontecimentos = 1;
    let r = rodar(&m, &v, &t);
    assert_eq!(chaves(&r.grupos), [("deputado:a", 1), ("deputado:c", 1)]);
    assert!(!r.entidades.contains_key("deputado:b"));
    assert_eq!(r.atravessados, 2);
    assert_eq!(r.acontecimentos.len(), 1);
}
