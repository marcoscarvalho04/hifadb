//! Spec 19-inferencia-barata, critérios C1 a C15.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use nucleo::inferencia::{compensacao_de_promocao, entidade_do_par, promocao};
use nucleo::{
    Acontecimento, Dominio, Ecossistema, Entrada, Inferidor, Opcoes, Orcamento, Travessia, Valor,
    Vizinhanca, atravessar,
};
use serde_json::{Value, json};

const CLIENTE: &str = "banco:cliente:1";
const ALUNO: &str = "escola:aluno:9";

fn relacao(nome: &str, dona: &str) -> Value {
    json!({"nome": nome, "significado": nome, "tipo": "texto", "dona": dona})
}

fn tipo(
    nome: &str,
    fonte: &str,
    papel: &str,
    autor: &str,
    efeitos: &[(&str, &str)],
    sensibilidade: &str,
) -> Value {
    let efeitos: Vec<Value> = efeitos
        .iter()
        .map(|(r, c)| json!({"papel": papel, "relacao": r, "operacao": "=", "campo": c}))
        .collect();
    json!({"nome": nome, "fonte": fonte, "papeis": [papel], "ancora": papel,
           "permissao": {"texto": "Teste.", "autores": [autor], "proposito": "cadastrar"},
           "efeitos": efeitos, "sensibilidade": sensibilidade})
}

fn dominio(promover_a_partir_de: Option<i64>) -> Value {
    let mut inferencia = json!({
        "chaves": [
            {"nome": "documento", "degrau": "identificador", "certeza": 990,
             "componentes": [["cpf_no_banco", "cpf_na_escola"]]},
            {"nome": "endereco", "degrau": "estrutura", "certeza": 800,
             "componentes": [["cep_banco", "cep_escola"], ["numero_banco", "numero_escola"]]}
        ],
        "autoridades": ["sistema:cadastro"]
    });
    if let Some(limite) = promover_a_partir_de {
        inferencia["promover_a_partir_de"] = json!(limite);
    }
    json!({
        "relacoes": [relacao("cpf_no_banco", "banco"), relacao("cep_banco", "banco"), relacao("numero_banco", "banco"),
                     relacao("cpf_na_escola", "escola"), relacao("cep_escola", "escola"),
                     relacao("numero_escola", "escola")],
        "tipos": [
            tipo("cadastro_banco", "banco", "cliente", "sistema:banco", &[("cpf_no_banco", "cpf")], "comum"),
            tipo("endereco_banco", "banco", "cliente", "sistema:banco",
                 &[("cep_banco", "cep"), ("numero_banco", "numero")], "comum"),
            tipo("matricula", "escola", "aluno", "sistema:escola", &[("cpf_na_escola", "cpf")], "comum"),
            tipo("matricula_especial", "escola", "aluno", "sistema:escola", &[("cpf_na_escola", "cpf")], "saude"),
            tipo("endereco_escola", "escola", "aluno", "sistema:escola",
                 &[("cep_escola", "cep"), ("numero_escola", "numero")], "comum")
        ],
        "propositos": {"atendimento": ["comum"], "medico": ["comum", "saude"]},
        "inferencia": inferencia
    })
}

struct Mundo {
    diretorio: PathBuf,
    agora: Rc<Cell<i64>>,
    dominio: Value,
    eco: Ecossistema,
    inferidor: Inferidor,
}

fn abrir(diretorio: &std::path::Path, dominio: &Value, agora: &Rc<Cell<i64>>) -> Ecossistema {
    let dominio = Dominio::de_json(&dominio.to_string()).unwrap();
    let particoes = BTreeMap::from([
        ("banco".to_string(), 2),
        ("escola".to_string(), 2),
        ("inferencia".to_string(), 2),
    ]);
    let agora = Rc::clone(agora);
    let relogio = Box::new(move || {
        agora.set(agora.get() + 1);
        agora.get()
    });
    Ecossistema::abrir(diretorio, dominio, particoes, relogio, Opcoes::default()).unwrap()
}

impl Mundo {
    fn novo() -> Mundo {
        Mundo::com(dominio(None))
    }

    fn com(dominio: Value) -> Mundo {
        static N: AtomicU32 = AtomicU32::new(0);
        let diretorio = std::env::temp_dir().join(format!(
            "nucleo-spec19-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&diretorio);
        let agora = Rc::new(Cell::new(0));
        let eco = abrir(&diretorio, &dominio, &agora);
        let inferidor = Inferidor::abrir(&eco).unwrap();
        Mundo {
            diretorio,
            agora,
            dominio,
            eco,
            inferidor,
        }
    }

    fn reabrir(&mut self) {
        self.eco = abrir(&self.diretorio, &self.dominio, &self.agora);
        self.inferidor = Inferidor::abrir(&self.eco).unwrap();
    }

    fn escrever(&mut self, tipo: &str, entidade: &str, dados: &[(&str, &str)]) -> bool {
        let (papel, autor) = if entidade.starts_with("banco:") {
            ("cliente", "sistema:banco")
        } else {
            ("aluno", "sistema:escola")
        };
        let dados: serde_json::Map<String, Value> = dados
            .iter()
            .map(|(k, v)| (k.to_string(), json!({"t": "texto", "v": v})))
            .collect();
        let a: Acontecimento =
            serde_json::from_value(json!({"tipo": tipo, "papeis": {papel: entidade},
            "dados": dados, "autor": autor, "proposito": "cadastrar"}))
            .unwrap();
        self.eco.escrever(&a).unwrap().aceita()
    }

    fn processar(&mut self) -> u64 {
        self.inferidor
            .processar_pendentes(&mut self.eco, usize::MAX)
            .unwrap()
    }

    fn da_inferencia(&self) -> Vec<Entrada> {
        self.eco
            .particoes()
            .filter(|p| p.fonte == "inferencia")
            .flat_map(|p| p.trecho(0, usize::MAX).unwrap())
            .collect()
    }

    fn entendimentos(&self) -> Vec<Entrada> {
        self.da_inferencia()
            .into_iter()
            .filter(|e| e.tipo.starts_with("entendimento"))
            .collect()
    }
}

impl Drop for Mundo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.diretorio);
    }
}

fn texto(v: &str) -> Valor {
    Valor::Texto { v: v.into() }
}

fn par() -> String {
    entidade_do_par(CLIENTE, ALUNO).0
}

/// Cliente e aluno com o mesmo CPF, já processados.
fn mesmos_documentos() -> Mundo {
    let mut m = Mundo::novo();
    assert!(m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]));
    assert!(m.escrever("matricula", ALUNO, &[("cpf", "123")]));
    m.processar();
    m
}

#[test]
fn c1_chave_com_relacao_desconhecida_falha() {
    let mut d = dominio(None);
    d["inferencia"]["chaves"][0]["componentes"][0][0] = json!("nao_existe");
    assert!(
        Dominio::de_json(&d.to_string())
            .unwrap_err()
            .contains("desconhecida")
    );
}

#[test]
fn c2_mesmo_identificador_gera_entendimento_do_agente() {
    let m = mesmos_documentos();
    let e = &m.entendimentos()[0];
    assert_eq!(
        (e.tipo.as_str(), e.fonte.as_str(), e.autor.as_str()),
        ("entendimento", "inferencia", "agente:inferencia")
    );
    assert_eq!(
        (e.papeis["a"].as_str(), e.papeis["b"].as_str()),
        (CLIENTE, ALUNO)
    );
}

#[test]
fn c3_relacao_certeza_degrau_e_evidencia() {
    let m = mesmos_documentos();
    let e = &m.entendimentos()[0];
    assert_eq!(e.dados["relacao"], texto("mesma_que"));
    assert_eq!(e.dados["certeza"], Valor::quantia(990, "milesimos"));
    assert_eq!(e.dados["degrau"], texto("identificador"));
    let origem_cliente = m
        .eco
        .particao_de("banco", CLIENTE)
        .origem_de(CLIENTE, "cpf_no_banco")
        .unwrap()
        .to_string();
    let origem_aluno = m
        .eco
        .particao_de("escola", ALUNO)
        .origem_de(ALUNO, "cpf_na_escola")
        .unwrap()
        .to_string();
    let Valor::Texto { v: evidencia } = &e.dados["evidencia"] else {
        panic!()
    };
    assert!(
        evidencia.contains(&origem_cliente) && evidencia.contains(&origem_aluno),
        "{evidencia}"
    );
}

#[test]
fn c4_entendimento_nao_muda_o_estado_das_comparadas() {
    let m = mesmos_documentos();
    assert_eq!(m.eco.ler(CLIENTE, "cpf_no_banco"), Some(texto("123")));
    assert_eq!(m.eco.ler(ALUNO, "cpf_na_escola"), Some(texto("123")));
    let mudados: Vec<String> = m.entendimentos()[0]
        .efeitos
        .iter()
        .map(|(e, _, _)| e.clone())
        .collect();
    assert_eq!(mudados, vec![par()]);
}

#[test]
fn c5_estrutura_compara_normalizado() {
    let mut m = Mundo::novo();
    m.escrever(
        "endereco_banco",
        CLIENTE,
        &[("cep", "01310-100"), ("numero", "12")],
    );
    m.escrever(
        "endereco_escola",
        ALUNO,
        &[("cep", "01310100"), ("numero", "12")],
    );
    m.processar();
    let e = &m.entendimentos()[0];
    assert_eq!(e.dados["degrau"], texto("estrutura"));
    assert_eq!(e.dados["certeza"], Valor::quantia(800, "milesimos"));
}

#[test]
fn c6_par_que_casa_nos_dois_degraus_gera_um_entendimento_do_mais_barato() {
    let mut m = Mundo::novo();
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]);
    m.escrever(
        "endereco_banco",
        CLIENTE,
        &[("cep", "01310-100"), ("numero", "12")],
    );
    m.escrever("matricula", ALUNO, &[("cpf", "123")]);
    m.escrever(
        "endereco_escola",
        ALUNO,
        &[("cep", "01310100"), ("numero", "12")],
    );
    m.processar();
    let entendimentos = m.entendimentos();
    assert_eq!(entendimentos.len(), 1);
    assert_eq!(entendimentos[0].dados["degrau"], texto("identificador"));
}

#[test]
fn c7_so_compara_candidatos_do_indice() {
    let mut m = Mundo::novo();
    for i in 0..1_000 {
        m.escrever(
            "cadastro_banco",
            &format!("banco:cliente:{i}"),
            &[("cpf", &format!("cpf-{i}"))],
        );
    }
    m.processar();
    let antes = m.inferidor.comparacoes();
    m.escrever("matricula", ALUNO, &[("cpf", "cpf-500")]);
    m.processar();
    assert_eq!(m.inferidor.comparacoes() - antes, 1);
    assert_eq!(m.entendimentos().len(), 1);
}

#[test]
fn c8_reprocessar_nao_duplica() {
    let mut m = mesmos_documentos();
    fs::remove_file(m.diretorio.join("leitores/inferencia.json")).unwrap();
    m.reabrir();
    m.processar();
    assert_eq!(m.entendimentos().len(), 1);
}

#[test]
fn c9_entendimento_herda_a_sensibilidade_da_evidencia() {
    let mut m = Mundo::novo();
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]);
    m.escrever("matricula_especial", ALUNO, &[("cpf", "123")]);
    m.processar();
    let e = &m.entendimentos()[0];
    assert_eq!(
        (e.tipo.as_str(), e.sensibilidade.as_str()),
        ("entendimento_saude", "saude")
    );
    let mut v = Vizinhanca::abrir(&m.eco, 2).unwrap();
    v.processar_pendentes(&m.eco, usize::MAX).unwrap();
    let travessia = |proposito: &str| Travessia {
        origem: CLIENTE.into(),
        proposito: proposito.into(),
        orcamento: Orcamento {
            saltos: 2,
            ..Orcamento::default()
        },
        ..Travessia::default()
    };
    let atendimento = atravessar(&m.eco, &v, &travessia("atendimento")).unwrap();
    assert!(!atendimento.entidades.contains_key(ALUNO));
    let medico = atravessar(&m.eco, &v, &travessia("medico")).unwrap();
    assert!(medico.entidades.contains_key(ALUNO));
}

#[test]
fn c10_evidencia_que_muda_marca_para_reavaliar() {
    let mut m = mesmos_documentos();
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "999")]);
    m.processar();
    assert_eq!(
        m.eco.ler(&par(), "situacao_do_entendimento"),
        Some(texto("a_reavaliar"))
    );
}

#[test]
fn c11_promocao_por_autoridade_junta_o_grupo() {
    let mut m = mesmos_documentos();
    assert!(
        m.eco
            .escrever(&promocao(&par(), "sistema:cadastro"))
            .unwrap()
            .aceita()
    );
    m.processar();
    assert_eq!(
        m.eco.ler(&par(), "situacao_do_entendimento"),
        Some(texto("promovido"))
    );
    assert!(m.inferidor.mesma_que(CLIENTE).contains(ALUNO));
}

#[test]
fn c12_promocao_por_quem_nao_e_autoridade_e_recusada() {
    let mut m = mesmos_documentos();
    assert!(
        !m.eco
            .escrever(&promocao(&par(), "sistema:qualquer"))
            .unwrap()
            .aceita()
    );
    m.processar();
    assert!(!m.inferidor.mesma_que(CLIENTE).contains(ALUNO));
}

#[test]
fn c13_regra_de_alta_confianca_promove_pelo_proprio_agente() {
    let mut m = Mundo::com(dominio(Some(990)));
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]);
    m.escrever("matricula", ALUNO, &[("cpf", "123")]);
    m.processar();
    m.processar();
    let promocoes: Vec<Entrada> = m
        .da_inferencia()
        .into_iter()
        .filter(|e| e.tipo == "promocao")
        .collect();
    assert_eq!(promocoes.len(), 1);
    assert_eq!(promocoes[0].autor, "agente:inferencia");
    assert!(m.inferidor.mesma_que(CLIENTE).contains(ALUNO));
}

#[test]
fn c14_compensar_a_promocao_separa_o_grupo_e_guarda_a_historia() {
    let mut m = mesmos_documentos();
    m.eco
        .escrever(&promocao(&par(), "sistema:cadastro"))
        .unwrap();
    m.processar();
    assert!(
        m.eco
            .escrever(&compensacao_de_promocao(&par(), "sistema:cadastro"))
            .unwrap()
            .aceita()
    );
    m.processar();
    assert!(!m.inferidor.mesma_que(CLIENTE).contains(ALUNO));
    let tipos: Vec<String> = m.da_inferencia().into_iter().map(|e| e.tipo).collect();
    assert_eq!(
        tipos,
        vec!["entendimento", "promocao", "compensacao_de_promocao"]
    );
}

#[test]
fn c15_retoma_depois_de_reabrir() {
    let mut m = Mundo::novo();
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]);
    for i in 0..20 {
        m.escrever(
            "cadastro_banco",
            &format!("banco:cliente:x{i}"),
            &[("cpf", &format!("x{i}"))],
        );
    }
    m.processar();
    m.reabrir();
    m.escrever("matricula", ALUNO, &[("cpf", "123")]);
    assert_eq!(m.processar(), 1, "só a matrícula nova é lida");
    assert_eq!(m.entendimentos().len(), 1);
}

#[test]
fn c6_identificador_que_chega_depois_supera_a_estrutura() {
    let mut m = Mundo::novo();
    m.escrever(
        "endereco_banco",
        CLIENTE,
        &[("cep", "01310-100"), ("numero", "12")],
    );
    m.escrever(
        "endereco_escola",
        ALUNO,
        &[("cep", "01310100"), ("numero", "12")],
    );
    m.processar();
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]);
    m.escrever("matricula", ALUNO, &[("cpf", "123")]);
    m.processar();
    let vigente = m.inferidor.entendimentos_de(CLIENTE)[0].clone();
    assert_eq!(
        (vigente.degrau, vigente.geracao),
        (nucleo::dominio::Degrau::Identificador, 1)
    );
}

#[test]
fn c6_ordem_dentro_do_trecho_nao_importa() {
    let mut m = Mundo::novo();
    m.escrever(
        "endereco_banco",
        CLIENTE,
        &[("cep", "01310-100"), ("numero", "12")],
    );
    m.escrever(
        "endereco_escola",
        ALUNO,
        &[("cep", "01310100"), ("numero", "12")],
    );
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]);
    m.escrever("matricula", ALUNO, &[("cpf", "123")]);
    m.processar();
    let entendimentos = m.entendimentos();
    assert_eq!(entendimentos.len(), 1);
    assert_eq!(entendimentos[0].dados["degrau"], texto("identificador"));
}

#[test]
fn c13_promocao_automatica_vale_ja_no_mesmo_processamento() {
    let mut m = Mundo::com(dominio(Some(990)));
    m.escrever("cadastro_banco", CLIENTE, &[("cpf", "123")]);
    m.escrever("matricula", ALUNO, &[("cpf", "123")]);
    m.processar();
    assert!(m.inferidor.mesma_que(CLIENTE).contains(ALUNO));
}
