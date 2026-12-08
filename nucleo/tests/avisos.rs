//! Spec 17-avisos, critérios C1 a C15.

mod comum;

use std::fs;

use comum::*;
use nucleo::{Avisos, Inscricao, Valor};
use serde_json::{Value, json};

/// O domínio da compra, com um diagnóstico sensível e os propósitos declarados.
fn dominio() -> Value {
    let mut d = dominio_da_compra();
    d["relacoes"].as_array_mut().unwrap().push(json!({
        "nome": "cid", "significado": "Código do diagnóstico", "tipo": "texto", "dona": "marketplace"}));
    d["tipos"].as_array_mut().unwrap().push(json!({
        "nome": "diagnostico", "fonte": "marketplace", "papeis": ["paciente"], "ancora": "paciente",
        "permissao": {"texto": "Só a clínica.", "autores": ["sistema:clinica"], "proposito": "atender"},
        "efeitos": [{"papel": "paciente", "relacao": "cid", "operacao": "=", "campo": "cid"}],
        "sensibilidade": "saude"
    }));
    d["propositos"] = json!({"atendimento": ["comum"], "medico": ["comum", "saude"]});
    d
}

fn diagnostico(paciente: &str) -> Value {
    json!({"tipo": "diagnostico", "papeis": {"paciente": paciente},
           "dados": {"cid": {"t": "texto", "v": "I10"}}, "autor": "sistema:clinica", "proposito": "atender"})
}

fn mundo() -> (Mundo, Avisos) {
    let mundo = Mundo::com_dominio(dominio(), 100_000);
    let avisos = Avisos::abrir(&mundo.eco).unwrap();
    (mundo, avisos)
}

fn inscricao(relacao: &str, entidade: Option<&str>, proposito: &str) -> Inscricao {
    Inscricao {
        relacao: relacao.into(),
        entidade: entidade.map(String::from),
        proposito: proposito.into(),
    }
}

fn limite(entidade: Option<&str>) -> Inscricao {
    inscricao("limite_disponivel", entidade, "atendimento")
}

fn processar(mundo: &Mundo, avisos: &mut Avisos) {
    avisos.processar_pendentes(&mundo.eco, usize::MAX).unwrap();
}

fn todos(avisos: &Avisos, nome: &str) -> Vec<nucleo::Aviso> {
    avisos.receber(nome, 0, usize::MAX)
}

#[test]
fn c1_mudanca_na_relacao_inscrita_gera_aviso_de_qualquer_entidade() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    mundo.escrever(emissao(OUTRO, 100));
    processar(&mundo, &mut avisos);
    let entidades: Vec<String> = todos(&avisos, "risco")
        .into_iter()
        .map(|a| a.entidade)
        .collect();
    assert_eq!(entidades.len(), 2);
    assert!(entidades.contains(&CARTAO.to_string()) && entidades.contains(&OUTRO.to_string()));
}

#[test]
fn c2_inscricao_numa_entidade_ignora_as_outras() {
    let (mut mundo, mut avisos) = mundo();
    avisos
        .inscrever(&mundo.eco, "risco", limite(Some(CARTAO)))
        .unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    mundo.escrever(emissao(OUTRO, 100));
    processar(&mundo, &mut avisos);
    let recebidos = todos(&avisos, "risco");
    assert_eq!(recebidos.len(), 1);
    assert_eq!(recebidos[0].entidade, CARTAO);
}

#[test]
fn c3_relacao_nao_inscrita_nao_avisa() {
    let (mut mundo, mut avisos) = mundo();
    avisos
        .inscrever(
            &mundo.eco,
            "risco",
            inscricao("limite_comprometido", None, "atendimento"),
        )
        .unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    processar(&mundo, &mut avisos);
    assert!(todos(&avisos, "risco").is_empty());
}

#[test]
fn c4_o_aviso_traz_acontecimento_entidade_relacao_e_valor() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    processar(&mundo, &mut avisos);
    let aviso = &todos(&avisos, "risco")[0];
    let entrada = mundo.banco().ultima().unwrap().clone();
    assert_eq!(aviso.acontecimento, entrada.id);
    assert_eq!(aviso.tipo, "emissao");
    assert_eq!(aviso.instante, entrada.instante);
    assert_eq!(
        (aviso.entidade.as_str(), aviso.relacao.as_str()),
        (CARTAO, "limite_disponivel")
    );
    assert_eq!(aviso.valor, Valor::quantia(500_000, "BRL"));
}

#[test]
fn c5_a_escrita_nao_espera_o_aviso() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    assert!(mundo.escrever(emissao(CARTAO, 5000)).aceita());
    assert!(mundo.ler("limite_disponivel").is_some());
    assert!(todos(&avisos, "risco").is_empty());
    processar(&mundo, &mut avisos);
    assert_eq!(todos(&avisos, "risco").len(), 1);
}

#[test]
fn c6_posicoes_sem_lacuna_e_leitura_a_partir_de_uma() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    for reais in [1, 2, 3] {
        mundo.escrever(emissao(CARTAO, reais));
    }
    processar(&mundo, &mut avisos);
    let posicoes: Vec<u64> = todos(&avisos, "risco").iter().map(|a| a.posicao).collect();
    assert_eq!(posicoes, vec![0, 1, 2]);
    let um = avisos.receber("risco", 1, 1);
    assert_eq!((um.len(), um[0].posicao), (1, 1));
    assert_eq!(um[0].valor, Valor::quantia(200, "BRL"));
}

#[test]
fn c7_reprocessar_nao_duplica() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    processar(&mundo, &mut avisos);
    drop(avisos);
    fs::remove_file(mundo.diretorio.join("leitores/avisos.json")).unwrap();
    let mut avisos = Avisos::abrir(&mundo.eco).unwrap();
    processar(&mundo, &mut avisos);
    assert_eq!(todos(&avisos, "risco").len(), 1);
}

#[test]
fn c8_reabrir_mantem_inscricoes_e_avisos() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    processar(&mundo, &mut avisos);
    let antes = todos(&avisos, "risco");
    drop(avisos);
    mundo.reiniciar();
    let mut avisos = Avisos::abrir(&mundo.eco).unwrap();
    assert_eq!(todos(&avisos, "risco"), antes);
    assert_eq!(avisos.inscricao("risco"), Some(&limite(None)));
    mundo.escrever(emissao(OUTRO, 1));
    processar(&mundo, &mut avisos);
    assert_eq!(todos(&avisos, "risco").len(), 2);
}

#[test]
fn c9_proposito_que_nao_alcanca_a_sensibilidade_nao_recebe() {
    let (mut mundo, mut avisos) = mundo();
    avisos
        .inscrever(
            &mundo.eco,
            "atendente",
            inscricao("cid", None, "atendimento"),
        )
        .unwrap();
    avisos
        .inscrever(&mundo.eco, "medica", inscricao("cid", None, "medico"))
        .unwrap();
    assert!(mundo.escrever(diagnostico("pessoa:Maria")).aceita());
    processar(&mundo, &mut avisos);
    assert!(todos(&avisos, "atendente").is_empty());
    assert_eq!(todos(&avisos, "medica").len(), 1);
}

#[test]
fn c10_proposito_nao_declarado_e_recusado() {
    let (mundo, mut avisos) = mundo();
    assert!(
        avisos
            .inscrever(
                &mundo.eco,
                "risco",
                inscricao("limite_disponivel", None, "curiosidade")
            )
            .is_err()
    );
}

#[test]
fn c11_nome_fora_do_padrao_e_recusado() {
    let (mundo, mut avisos) = mundo();
    for nome in ["Risco", "../risco", "", "risco.json"] {
        assert!(
            avisos.inscrever(&mundo.eco, nome, limite(None)).is_err(),
            "{nome:?}"
        );
    }
}

#[test]
fn c12_desinscrever_para_de_avisar_e_mantem_o_entregue() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    processar(&mundo, &mut avisos);
    avisos.desinscrever("risco").unwrap();
    mundo.escrever(emissao(OUTRO, 1));
    processar(&mundo, &mut avisos);
    assert_eq!(todos(&avisos, "risco").len(), 1);
}

#[test]
fn c13_linha_cortada_e_descartada_e_o_aviso_volta_na_mesma_posicao() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(CARTAO, 1));
    mundo.escrever(emissao(CARTAO, 2));
    processar(&mundo, &mut avisos);
    let antes = todos(&avisos, "risco");
    drop(avisos);
    // Queda no meio da última linha, antes de gravar a posição do leitor.
    let arquivo = mundo.diretorio.join("avisos/risco.jsonl");
    let conteudo = fs::read(&arquivo).unwrap();
    fs::write(&arquivo, &conteudo[..conteudo.len() - 10]).unwrap();
    fs::remove_file(mundo.diretorio.join("leitores/avisos.json")).unwrap();
    let mut avisos = Avisos::abrir(&mundo.eco).unwrap();
    assert_eq!(todos(&avisos, "risco").len(), 1);
    processar(&mundo, &mut avisos);
    assert_eq!(todos(&avisos, "risco"), antes);
}

#[test]
fn c15_relacao_desconhecida_e_recusada() {
    let (mundo, mut avisos) = mundo();
    assert!(
        avisos
            .inscrever(
                &mundo.eco,
                "risco",
                inscricao("nao_existe", None, "atendimento")
            )
            .is_err()
    );
}

/// Spec 50, C6: `andar` grava o aviso e deixa a posição no disco como estava; `confirmar` a grava.
#[test]
fn spec50_c6_andar_nao_grava_a_posicao_e_confirmar_grava() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(OUTRO, 1));
    processar(&mundo, &mut avisos);
    let posicao = mundo.diretorio.join("leitores/avisos.json");
    let antes = fs::read(&posicao).unwrap();
    mundo.escrever(emissao(CARTAO, 5000));
    assert_eq!(avisos.andar(&mundo.eco, usize::MAX).unwrap(), 1);
    assert_eq!(todos(&avisos, "risco").len(), 2);
    assert_eq!(fs::read(&posicao).unwrap(), antes);
    avisos.confirmar().unwrap();
    assert_ne!(fs::read(&posicao).unwrap(), antes);
}

/// Spec 50, C7: depois de `andar` sem `confirmar`, os avisos reabertos releem o trecho e não repetem o aviso.
#[test]
fn spec50_c7_reabrir_sem_confirmar_nao_repete() {
    let (mut mundo, mut avisos) = mundo();
    avisos.inscrever(&mundo.eco, "risco", limite(None)).unwrap();
    mundo.escrever(emissao(OUTRO, 1));
    processar(&mundo, &mut avisos);
    mundo.escrever(emissao(CARTAO, 5000));
    avisos.andar(&mundo.eco, usize::MAX).unwrap();
    drop(avisos);
    let mut avisos = Avisos::abrir(&mundo.eco).unwrap();
    assert!(
        avisos.atraso(&mundo.eco) > 0,
        "o trecho não confirmado volta"
    );
    processar(&mundo, &mut avisos);
    assert_eq!(todos(&avisos, "risco").len(), 2);
}
