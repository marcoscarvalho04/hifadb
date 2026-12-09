//! Spec 44-achar-pelo-nome, critérios C1 a C6 e C14.

mod comum;

use comum::*;
use nucleo::{Busca, Ecossistema};
use serde_json::{Value, json};

const ANA: &str = "cliente:ana";
const BIA: &str = "cliente:bia";

fn tipo(nome: &str, relacao: &str, sensibilidade: &str) -> Value {
    json!({"nome": nome, "fonte": "banco", "papeis": ["cliente"], "ancora": "cliente",
           "permissao": {"texto": "Teste.", "autores": ["sistema:banco"], "proposito": "registrar"},
           "efeitos": [{"papel": "cliente", "relacao": relacao, "operacao": "=", "campo": "v"}],
           "sensibilidade": sensibilidade})
}

fn dominio() -> Value {
    let rel = |nome: &str, pessoal: bool| json!({"nome": nome, "significado": nome, "tipo": "texto", "dona": "banco", "pessoal": pessoal});
    json!({
        "relacoes": [rel("nome", false), rel("apelido", false), rel("diagnostico", false), rel("documento", true)],
        "tipos": [tipo("nomear", "nome", "comum"), tipo("apelidar", "apelido", "comum"),
                  tipo("diagnosticar", "diagnostico", "saude"), tipo("documentar", "documento", "comum")],
        "propositos": {"consultar": ["comum"], "medico": ["comum", "saude"]}
    })
}

fn escrever(m: &mut Mundo, tipo: &str, cliente: &str, texto: &str) {
    let d = m.escrever(json!({"tipo": tipo, "papeis": {"cliente": cliente},
        "dados": {"v": {"t": "texto", "v": texto}}, "autor": "sistema:banco", "proposito": "registrar"}));
    assert!(d.aceita(), "{d:?}");
}

fn achar(b: &Busca, texto: &str, proposito: &str) -> Vec<(String, String)> {
    b.buscar(texto, proposito, None, 50)
        .0
        .into_iter()
        .map(|a| (a.entidade, a.relacao))
        .collect()
}

fn processada(eco: &Ecossistema) -> Busca {
    let mut b = Busca::abrir(eco).unwrap();
    b.processar_pendentes(eco, usize::MAX).unwrap();
    b
}

#[test]
fn c1_acha_por_todas_as_palavras_sem_acento_nem_caixa() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "nomear", ANA, "Acácio Favacho");
    escrever(&mut m, "nomear", BIA, "Acácio Lima");
    let b = processada(&m.eco);
    assert_eq!(
        achar(&b, "acacio FAVACHO", "consultar"),
        [(ANA.into(), "nome".into())]
    );
    assert_eq!(achar(&b, "acácio", "consultar").len(), 2);
    // Nenhum tem todas: os que têm mais delas vêm marcados com a que faltou (emenda da spec 51).
    let (parciais, _) = b.buscar("acacio souza", "consultar", None, 50);
    assert_eq!(parciais.len(), 2);
    assert!(parciais.iter().all(|a| a.faltaram == ["souza"]));
}

#[test]
fn c2_valor_antigo_deixa_de_achar() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "apelidar", ANA, "Tuca");
    escrever(&mut m, "apelidar", ANA, "Nina");
    let b = processada(&m.eco);
    assert!(achar(&b, "tuca", "consultar").is_empty());
    assert_eq!(
        achar(&b, "nina", "consultar"),
        [(ANA.into(), "apelido".into())]
    );
}

#[test]
fn c3_sensibilidade_fora_do_proposito_nao_aparece() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "diagnosticar", ANA, "asma leve");
    let b = processada(&m.eco);
    assert!(achar(&b, "asma", "consultar").is_empty());
    assert_eq!(achar(&b, "asma", "medico").len(), 1);
}

#[test]
fn c4_relacao_pessoal_nao_entra() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "documentar", ANA, "cofre:cliente:ana/1");
    let b = processada(&m.eco);
    assert!(achar(&b, "cofre", "consultar").is_empty());
    assert!(achar(&b, "ana", "consultar").is_empty());
}

#[test]
fn c5_sobrevive_a_fechar_e_abrir() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "nomear", ANA, "Ana Souza");
    escrever(&mut m, "nomear", ANA, "Ana Lima");
    drop(processada(&m.eco));
    m.reiniciar();
    let b = Busca::abrir(&m.eco).unwrap();
    assert_eq!(b.atraso(&m.eco), 0);
    assert_eq!(achar(&b, "lima", "consultar").len(), 1);
    assert!(achar(&b, "souza", "consultar").is_empty());
}

#[test]
fn c6_igual_primeiro_depois_menos_palavras_depois_entidade() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(
        &mut m,
        "nomear",
        "cliente:c",
        "MNR Serviços Especializados de Limpeza LTDA",
    );
    escrever(&mut m, "nomear", "cliente:b", "MNR Serviços");
    escrever(&mut m, "nomear", "cliente:a", "MNR Serviços Gerais");
    escrever(&mut m, "apelidar", "cliente:d", "MNR Serviços Gerais");
    let b = processada(&m.eco);
    let ordem: Vec<String> = achar(&b, "mnr servicos", "consultar")
        .into_iter()
        .map(|(e, _)| e)
        .collect();
    assert_eq!(ordem, ["cliente:b", "cliente:a", "cliente:d", "cliente:c"]);
    let (um, cortado) = b.buscar("mnr", "consultar", None, 1);
    assert!(cortado && um.len() == 1);
    assert!(
        b.buscar("mnr", "consultar", Some("apelido"), 50)
            .0
            .iter()
            .all(|a| a.relacao == "apelido")
    );
}

#[test]
fn c14_titular_esquecido_some_da_busca() {
    let diretorio = std::env::temp_dir().join(format!("nucleo-spec44-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&diretorio);
    let particoes =
        std::collections::BTreeMap::from([("banco".to_string(), 2), ("cofre".to_string(), 1)]);
    let mut relogio = 0;
    let mut eco = Ecossistema::abrir(
        &diretorio,
        nucleo::Dominio::de_json(&dominio().to_string()).unwrap(),
        particoes,
        Box::new(move || {
            relogio += 1;
            relogio
        }),
        nucleo::Opcoes::default(),
    )
    .unwrap();
    let escrever = |eco: &mut Ecossistema, a: Value| {
        let a: nucleo::Acontecimento = serde_json::from_value(a).unwrap();
        assert!(eco.escrever(&a).unwrap().aceita());
    };
    for (tipo, cliente, texto) in [
        ("nomear", ANA, "Ana Souza"),
        ("apelidar", ANA, "Aninha"),
        ("nomear", BIA, "Bia Souza"),
    ] {
        escrever(
            &mut eco,
            json!({"tipo": tipo, "papeis": {"cliente": cliente},
            "dados": {"v": {"t": "texto", "v": texto}}, "autor": "sistema:banco", "proposito": "registrar"}),
        );
    }
    escrever(
        &mut eco,
        json!({"tipo": "titular_esquecido", "papeis": {"titular": ANA},
        "dados": {"finalidades": {"t": "texto", "v": "todas"}, "base": {"t": "texto", "v": "pedido"}},
        "autor": "sistema:cofre", "proposito": "esquecer"}),
    );
    let mut b = processada(&eco);
    assert_eq!(
        achar(&b, "souza", "consultar"),
        [(BIA.into(), "nome".into())]
    );
    assert!(achar(&b, "aninha", "consultar").is_empty());
    // Um valor do titular lido depois do esquecimento (outra partição pode entregá-lo depois) também não entra.
    escrever(
        &mut eco,
        json!({"tipo": "apelidar", "papeis": {"cliente": ANA},
        "dados": {"v": {"t": "texto", "v": "Aninha"}}, "autor": "sistema:banco", "proposito": "registrar"}),
    );
    b.processar_pendentes(&eco, usize::MAX).unwrap();
    assert!(achar(&b, "aninha", "consultar").is_empty());
    drop(b);
    assert!(achar(&processada(&eco), "aninha", "consultar").is_empty());
    drop(eco);
    let _ = std::fs::remove_dir_all(&diretorio);
}

// ---------- spec 51: parcial quando nenhum tem todas ----------

#[test]
fn spec51_c1_c2_parcial_so_sem_achado_completo_e_diz_o_que_faltou() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "nomear", ANA, "Emenda Aglutinativa Substitutiva");
    escrever(&mut m, "nomear", BIA, "Emenda de Plenário");
    let b = processada(&m.eco);
    let (todas, _) = b.buscar("emenda aglutinativa", "consultar", None, 50);
    assert_eq!(todas.len(), 1, "com um achado completo, nenhum parcial");
    assert!(todas[0].faltaram.is_empty());
    let (parciais, _) = b.buscar("Emenda Aglutinativa PEC 31/2007", "consultar", None, 50);
    let vistos: Vec<(&str, Vec<&str>)> = parciais
        .iter()
        .map(|a| {
            (
                a.entidade.as_str(),
                a.faltaram.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        vistos,
        [
            (ANA, vec!["pec", "31", "2007"]),
            (BIA, vec!["aglutinativa", "pec", "31", "2007"])
        ]
    );
}

#[test]
fn spec51_c3_uma_palavra_so_nao_tem_parcial() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "nomear", ANA, "Acácio Favacho");
    let b = processada(&m.eco);
    assert!(b.buscar("souza", "consultar", None, 50).0.is_empty());
}

#[test]
fn spec51_c4_parcial_respeita_relacao_proposito_e_maximo() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    for (i, e) in ["cliente:a", "cliente:b", "cliente:c"].iter().enumerate() {
        escrever(&mut m, "nomear", e, &format!("Acácio {i}"));
    }
    let b = processada(&m.eco);
    let (parciais, cortado) = b.buscar("acacio souza", "consultar", None, 2);
    assert_eq!(parciais.len(), 2);
    assert!(cortado);
    assert!(
        b.buscar("acacio souza", "consultar", Some("outra"), 50)
            .0
            .is_empty()
    );
    assert!(
        b.buscar("acacio souza", "proposito_que_nao_existe", None, 50)
            .0
            .is_empty()
    );
}

/// Spec 51, C4: o parcial não traz valor de sensibilidade que um propósito existente não alcança.
#[test]
fn spec51_c4_parcial_respeita_a_sensibilidade() {
    let mut m = Mundo::com_dominio(dominio(), 100_000);
    escrever(&mut m, "diagnosticar", ANA, "asma leve");
    let b = processada(&m.eco);
    assert!(b.buscar("asma zzz", "consultar", None, 50).0.is_empty());
    let (medico, _) = b.buscar("asma zzz", "medico", None, 50);
    assert_eq!(medico.len(), 1);
    assert_eq!(medico[0].faltaram, ["zzz"]);
}
