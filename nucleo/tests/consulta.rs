//! Spec 13-consulta-com-orcamento, critérios C1 a C13.

mod comum;

use std::time::Duration;

use comum::*;
use nucleo::{Dominio, Interrupcao, Orcamento, Travessia, Vizinhanca, atravessar};
use serde_json::{Value, json};

const MARIA: &str = "pessoa:Maria";

/// O domínio da compra, com um tipo sensível e os propósitos declarados.
fn dominio() -> Value {
    let mut d = dominio_da_compra();
    d["tipos"].as_array_mut().unwrap().push(json!({
        "nome": "consulta_medica", "fonte": "marketplace", "papeis": ["paciente", "clinica"], "ancora": "paciente",
        "permissao": {"texto": "Só a clínica.", "autores": ["sistema:clinica"], "proposito": "atender"},
        "sensibilidade": "saude"
    }));
    d["propositos"] = json!({"atendimento": ["comum"], "medico": ["comum", "saude"]});
    d
}

fn pedido(n: u32, comprador: &str, loja: &str) -> Value {
    json!({"tipo": "pedido_criado",
           "papeis": {"pedido": format!("pedido:{n}"), "comprador": comprador, "loja": loja,
                      "reserva": format!("reserva:R{n}@{CARTAO}")},
           "dados": {"vigente": {"t": "booleano", "v": true}},
           "autor": "sistema:checkout", "proposito": "concluir_compra"})
}

fn consulta_medica(paciente: &str, clinica: &str) -> Value {
    json!({"tipo": "consulta_medica", "papeis": {"paciente": paciente, "clinica": clinica},
           "autor": "sistema:clinica", "proposito": "atender"})
}

/// Maria comprou na loja:Fones (pedido 1); João também (pedido 2). Maria foi à clinica:Coracao.
/// A 1 salto de Maria: pedido:1, loja:Fones, reserva R1. A 2 saltos: pedido:2, João, reserva R2.
fn mundo() -> (Mundo, Vizinhanca) {
    let mut mundo = Mundo::com_dominio(dominio(), 100_000);
    mundo.escrever(pedido(1, MARIA, "loja:Fones"));
    mundo.escrever(pedido(2, "pessoa:Joao", "loja:Fones"));
    mundo.escrever(consulta_medica(MARIA, "clinica:Coracao"));
    mundo.escrever(consulta_medica("pessoa:Ana", "clinica:Coracao"));
    let mut v = Vizinhanca::abrir(&mundo.eco, 2).unwrap();
    v.processar_pendentes(&mundo.eco, usize::MAX).unwrap();
    (mundo, v)
}

fn pedido_de(proposito: &str, saltos: u32) -> Travessia {
    Travessia {
        origem: MARIA.into(),
        proposito: proposito.into(),
        orcamento: Orcamento {
            saltos,
            ..Orcamento::default()
        },
        ..Travessia::default()
    }
}

#[test]
fn c1_um_salto_nao_alcanca_o_segundo() {
    let (mundo, v) = mundo();
    let r = atravessar(&mundo.eco, &v, &pedido_de("atendimento", 1)).unwrap();
    assert!(r.entidades.contains_key("loja:Fones"));
    assert!(!r.entidades.contains_key("pessoa:Joao"));
}

#[test]
fn c2_dois_saltos_com_o_numero_do_salto() {
    let (mundo, v) = mundo();
    let r = atravessar(&mundo.eco, &v, &pedido_de("atendimento", 2)).unwrap();
    assert_eq!(r.entidades.get("loja:Fones"), Some(&1));
    assert_eq!(r.entidades.get("pessoa:Joao"), Some(&2));
}

#[test]
fn c3_orcamento_de_entidades() {
    let (mundo, v) = mundo();
    let mut pedido = pedido_de("atendimento", 3);
    pedido.orcamento.entidades = 3;
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(r.interrompida, Some(Interrupcao::Entidades));
    assert_eq!(r.entidades.len(), 3);
    assert_eq!(r.ultimo_salto_completo, 0);
}

#[test]
fn c4_orcamento_de_tempo() {
    let (mundo, v) = mundo();
    let mut pedido = pedido_de("atendimento", 3);
    pedido.orcamento.tempo = Duration::ZERO;
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(r.interrompida, Some(Interrupcao::Tempo));
}

#[test]
fn c5_ligacao_fora_do_proposito_nao_aparece() {
    let (mundo, v) = mundo();
    let r = atravessar(&mundo.eco, &v, &pedido_de("atendimento", 1)).unwrap();
    assert!(!r.entidades.contains_key("clinica:Coracao"));
    assert!(
        r.acontecimentos
            .iter()
            .all(|a| a.starts_with("marketplace/") && !a.ends_with("/3"))
    );
    let r = atravessar(&mundo.eco, &v, &pedido_de("medico", 1)).unwrap();
    assert!(r.entidades.contains_key("clinica:Coracao"));
}

#[test]
fn c6_entidade_so_alcancavel_fora_do_proposito_nao_aparece() {
    let (mundo, v) = mundo();
    let r = atravessar(&mundo.eco, &v, &pedido_de("atendimento", 3)).unwrap();
    assert!(!r.entidades.contains_key("pessoa:Ana"));
    let r = atravessar(&mundo.eco, &v, &pedido_de("medico", 2)).unwrap();
    assert!(r.entidades.contains_key("pessoa:Ana"));
}

#[test]
fn c7_proposito_nao_declarado_so_a_origem() {
    let (mundo, v) = mundo();
    let r = atravessar(&mundo.eco, &v, &pedido_de("curiosidade", 3)).unwrap();
    assert_eq!(r.entidades.keys().collect::<Vec<_>>(), vec![MARIA]);
}

#[test]
fn c8_propositos_declarados_no_dominio() {
    let d = Dominio::de_json(&dominio().to_string()).unwrap();
    assert!(d.propositos["medico"].contains("saude"));
    let mut invalido = dominio();
    invalido["propositos"] = json!({"atendimento": "comum"});
    assert!(Dominio::de_json(&invalido.to_string()).is_err());
}

#[test]
fn c9_orcamento_padrao() {
    let o = Orcamento::default();
    assert_eq!(
        (o.tempo, o.saltos, o.entidades),
        (Duration::from_millis(500), 3, 10_000)
    );
}

#[test]
fn c10_frescor_da_vizinhanca() {
    let (mundo, v) = mundo();
    let r = atravessar(&mundo.eco, &v, &pedido_de("atendimento", 1)).unwrap();
    assert_eq!(&r.frescor, v.frescor());
    assert_eq!(r.frescor[&("marketplace".to_string(), 0)].posicao, 4);
}

#[test]
fn c11_detalhe_so_quando_pedido() {
    let (mundo, v) = mundo();
    let r = atravessar(&mundo.eco, &v, &pedido_de("atendimento", 1)).unwrap();
    assert!(r.detalhe.is_empty());
    let mut pedido = pedido_de("atendimento", 1);
    pedido.detalhe = true;
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(
        r.detalhe.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        r.acontecimentos
    );
    assert_eq!(r.detalhe[0].tipo, "pedido_criado");
}

#[test]
fn c12_periodo() {
    let (mundo, v) = mundo();
    // pedido 1 no instante 1, pedido 2 no 2: restrita ao instante 2, Maria (só no 1) não sai do lugar.
    let mut pedido = pedido_de("atendimento", 2);
    pedido.desde = Some(2);
    pedido.ate = Some(2);
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(r.entidades.len(), 1);
    pedido.desde = Some(1);
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert!(r.entidades.contains_key("pessoa:Joao"));
}

#[test]
fn c13_lista_de_acontecimentos_limitada() {
    let (mundo, v) = mundo();
    let mut pedido = pedido_de("atendimento", 2);
    pedido.orcamento.acontecimentos = 1;
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(r.acontecimentos.len(), 1);
    assert!(r.acontecimentos_cortados);
}

#[test]
fn tempo_zero_interrompe_mesmo_sem_ligacoes() {
    let (mundo, v) = mundo();
    let mut pedido = pedido_de("atendimento", 3);
    pedido.origem = "pessoa:Ninguem".into();
    pedido.orcamento.tempo = Duration::ZERO;
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(r.interrompida, Some(Interrupcao::Tempo));
}

#[test]
fn detalhe_segue_a_lista_de_acontecimentos() {
    let (mundo, v) = mundo();
    let mut pedido = pedido_de("atendimento", 2);
    pedido.detalhe = true;
    pedido.orcamento.acontecimentos = 1;
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(r.detalhe.len(), 1);
    pedido.orcamento.acontecimentos = 1_000;
    pedido.orcamento.entidades = 3;
    let r = atravessar(&mundo.eco, &v, &pedido).unwrap();
    assert_eq!(
        r.detalhe.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        r.acontecimentos
    );
}

/// Spec 44, C11: a origem de que nada se sabe é dita, e a sensibilidade não vaza por aqui.
#[test]
fn spec44_c11_origem_sem_ligacoes() {
    let (mundo, v) = mundo();
    let de = |origem: &str, proposito: &str| {
        let pedido = Travessia {
            origem: origem.into(),
            ..pedido_de(proposito, 1)
        };
        atravessar(&mundo.eco, &v, &pedido)
            .unwrap()
            .origem_sem_ligacoes
    };
    assert!(!de(MARIA, "atendimento"));
    assert!(de("pessoa:Ninguem", "atendimento"));
    assert!(de("pessoa:Ana", "atendimento"));
    assert!(!de("pessoa:Ana", "medico"));
}
