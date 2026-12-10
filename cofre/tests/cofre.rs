//! Spec 20-cofre-e-esquecimento, critérios C1 a C15.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use cofre::esquecedor::titular_esquecido;
use cofre::{Cofre, Esquecedor};
use nucleo::inferencia::{entidade_do_par, promocao};
use nucleo::{
    Acontecimento, Avisos, Decisao, Dominio, Ecossistema, Entrada, Inferidor, Inscricao, Opcoes,
    Valor,
};
use serde_json::{Value, json};

const TITULAR: &str = "titular:t-91af";

fn dominio() -> Value {
    let tipo = |nome: &str, relacao: &str, campo: &str| {
        json!({"nome": nome, "fonte": "loja", "papeis": ["cliente"], "ancora": "cliente",
               "permissao": {"texto": "Teste.", "autores": ["sistema:loja"], "proposito": "cadastrar"},
               "efeitos": [{"papel": "cliente", "relacao": relacao, "operacao": "=", "campo": campo}]})
    };
    json!({
        "relacoes": [
            {"nome": "nome_do_cliente", "significado": "Nome", "tipo": "texto", "dona": "loja", "pessoal": true},
            {"nome": "codigo", "significado": "Código interno", "tipo": "texto", "dona": "loja"}
        ],
        "tipos": [tipo("cadastro", "nome_do_cliente", "nome"), tipo("codigo_cliente", "codigo", "codigo")],
        "propositos": {"atendimento": ["comum"]},
        "inferencia": {"chaves": [{"nome": "codigo", "degrau": "identificador", "certeza": 990,
                                   "componentes": [["codigo"]]}],
                       "autoridades": ["sistema:cadastro"]}
    })
}

struct Mundo {
    diretorio: PathBuf,
    eco: Ecossistema,
    cofre: Cofre,
}

impl Mundo {
    fn novo() -> Mundo {
        static N: AtomicU32 = AtomicU32::new(0);
        let diretorio = std::env::temp_dir().join(format!(
            "cofre-spec20-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&diretorio);
        let agora = Rc::new(Cell::new(0));
        let relogio = Box::new(move || {
            agora.set(agora.get() + 1);
            agora.get()
        });
        let dominio = Dominio::de_json(&dominio().to_string()).unwrap();
        let particoes = BTreeMap::from([
            ("loja".to_string(), 2),
            ("cofre".to_string(), 1),
            ("inferencia".to_string(), 1),
        ]);
        let eco =
            Ecossistema::abrir(&diretorio, dominio, particoes, relogio, Opcoes::default()).unwrap();
        let cofre = Cofre::abrir(&diretorio).unwrap();
        Mundo {
            diretorio,
            eco,
            cofre,
        }
    }

    fn escrever(&mut self, tipo: &str, cliente: &str, campo: &str, valor: &str) -> Decisao {
        let a: Acontecimento = serde_json::from_value(json!({"tipo": tipo, "papeis": {"cliente": cliente},
            "dados": {campo: {"t": "texto", "v": valor}}, "autor": "sistema:loja", "proposito": "cadastrar"}))
        .unwrap();
        self.eco.escrever(&a).unwrap()
    }

    fn esquecer(&mut self, titular: &str, finalidades: &[&str]) {
        let finalidades: Vec<String> = finalidades.iter().map(|f| f.to_string()).collect();
        let a = titular_esquecido(titular, &finalidades, "solicitacao_do_titular", None);
        assert!(self.eco.escrever(&a).unwrap().aceita());
    }

    fn todas(&self) -> Vec<Entrada> {
        self.eco
            .particoes()
            .flat_map(|p| p.trecho(0, usize::MAX).unwrap())
            .collect()
    }
}

impl Drop for Mundo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.diretorio);
    }
}

fn arquivos(diretorio: &Path) -> Vec<PathBuf> {
    let mut todos = Vec::new();
    for item in fs::read_dir(diretorio).unwrap() {
        let caminho = item.unwrap().path();
        if caminho.is_dir() {
            todos.extend(arquivos(&caminho));
        } else {
            todos.push(caminho);
        }
    }
    todos
}

#[test]
fn c1_cofre_e_crate_proprio_e_o_nucleo_mantem_tres_dependencias() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    assert!(
        fs::read_to_string(raiz.join("Cargo.toml"))
            .unwrap()
            .contains("\"cofre\"")
    );
    let nucleo = fs::read_to_string(raiz.join("nucleo/Cargo.toml")).unwrap();
    let nomes: Vec<&str> = nucleo
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .lines()
        .filter(|l| l.contains('='))
        .map(|l| l.split('=').next().unwrap().trim())
        .collect();
    assert_eq!(nomes, vec!["crc32fast", "serde", "serde_json"]);
}

#[test]
fn c2_referencia_opaca_e_nada_em_claro_no_disco() {
    let m = Mundo::novo();
    let referencia = m
        .cofre
        .guardar(TITULAR, "execucao_de_contrato", "Maria Souza", None)
        .unwrap();
    assert_eq!(referencia, format!("cofre:{TITULAR}/1"));
    for arquivo in arquivos(&m.diretorio.join("cofre")) {
        let bytes = fs::read(&arquivo).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes).contains("Maria Souza"),
            "{}",
            arquivo.display()
        );
    }
}

#[test]
fn c3_ler_enquanto_a_chave_existe() {
    let m = Mundo::novo();
    let referencia = m
        .cofre
        .guardar(TITULAR, "execucao_de_contrato", "Maria Souza", None)
        .unwrap();
    assert_eq!(
        m.cofre.ler(&referencia).unwrap().as_deref(),
        Some("Maria Souza")
    );
}

#[test]
fn c4_relacao_pessoal_so_aceita_referencia_do_cofre() {
    let mut m = Mundo::novo();
    let Decisao::Recusada(recusa) = m.escrever("cadastro", TITULAR, "nome", "Maria Souza") else {
        panic!("aceita")
    };
    assert_eq!(recusa.regra, "conteudo_pessoal_fora_do_cofre");
    let referencia = m
        .cofre
        .guardar(TITULAR, "execucao_de_contrato", "Maria Souza", None)
        .unwrap();
    assert!(
        m.escrever("cadastro", TITULAR, "nome", &referencia)
            .aceita()
    );
    for disfarce in [
        "cofre:Maria Souza",
        "cofre:titular:t-91af/Maria",
        "cofre:/1",
        "cofre:t/01",
    ] {
        let Decisao::Recusada(recusa) = m.escrever("cadastro", TITULAR, "nome", disfarce) else {
            panic!("aceita: {disfarce}")
        };
        assert_eq!(recusa.regra, "conteudo_pessoal_fora_do_cofre");
    }
}

#[test]
fn c5_esquecer_uma_finalidade_nao_afeta_outra() {
    let m = Mundo::novo();
    let marketing = m
        .cofre
        .guardar(TITULAR, "marketing", "gosta de fones", None)
        .unwrap();
    let fiscal = m
        .cofre
        .guardar(TITULAR, "obrigacao_fiscal", "nota 123", None)
        .unwrap();
    m.cofre.esquecer(TITULAR, &["marketing".into()]).unwrap();
    assert_eq!(m.cofre.ler(&marketing).unwrap(), None);
    assert_eq!(m.cofre.ler(&fiscal).unwrap().as_deref(), Some("nota 123"));
}

#[test]
fn c6_esquecer_nao_apaga_o_registro() {
    let mut m = Mundo::novo();
    let referencia = m
        .cofre
        .guardar(TITULAR, "execucao_de_contrato", "Maria Souza", None)
        .unwrap();
    m.escrever("cadastro", TITULAR, "nome", &referencia);
    let antes = m.todas().len();
    m.cofre
        .esquecer(TITULAR, &["execucao_de_contrato".into()])
        .unwrap();
    assert_eq!(m.todas().len(), antes);
    assert_eq!(
        m.eco.ler(TITULAR, "nome_do_cliente"),
        Some(Valor::Texto {
            v: referencia.clone()
        })
    );
    assert_eq!(m.cofre.ler(&referencia).unwrap(), None);
}

#[test]
fn c7_chave_destruida_continua_destruida_e_some_do_arquivo() {
    let m = Mundo::novo();
    let referencia = m
        .cofre
        .guardar(TITULAR, "marketing", "gosta de fones", None)
        .unwrap();
    let guardiao = m.diretorio.join("cofre/titular_3at-91af/chaves.json");
    let antes: Value = serde_json::from_slice(&fs::read(&guardiao).unwrap()).unwrap();
    let chave = antes["chaves"]["marketing"]["chave"]
        .as_str()
        .unwrap()
        .to_string();
    m.cofre.esquecer(TITULAR, &["marketing".into()]).unwrap();
    let reaberto = Cofre::abrir(&m.diretorio).unwrap();
    assert_eq!(reaberto.ler(&referencia).unwrap(), None);
    assert!(!fs::read_to_string(&guardiao).unwrap().contains(&chave));
}

#[test]
fn c8_cifrado_adulterado_falha_a_autenticacao() {
    let m = Mundo::novo();
    let referencia = m
        .cofre
        .guardar(TITULAR, "marketing", "gosta de fones", None)
        .unwrap();
    let conteudo = m.diretorio.join("cofre/titular_3at-91af/conteudo.jsonl");
    let mut linha: Value =
        serde_json::from_str(fs::read_to_string(&conteudo).unwrap().trim()).unwrap();
    let mut cifrado = linha["cifrado"].as_str().unwrap().to_string();
    let primeiro = if cifrado.starts_with('0') { "1" } else { "0" };
    cifrado.replace_range(0..1, primeiro);
    linha["cifrado"] = json!(cifrado);
    fs::write(&conteudo, format!("{linha}\n")).unwrap();
    assert_eq!(
        m.cofre.ler(&referencia).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
}

#[test]
fn c9_esquecimento_sem_conteudo() {
    let mut m = Mundo::novo();
    let tipo = &m.eco.dominio.tipos["titular_esquecido"];
    assert_eq!(tipo.papeis, vec!["titular".to_string()]);
    assert_eq!(
        tipo.dados_permitidos,
        Some(BTreeSet::from([
            "finalidades".to_string(),
            "base".to_string()
        ]))
    );
    let mut a = titular_esquecido(
        TITULAR,
        &["marketing".into()],
        "solicitacao_do_titular",
        None,
    );
    a.dados.insert(
        "nome".into(),
        Valor::Texto {
            v: "Maria Souza".into(),
        },
    );
    let Decisao::Recusada(recusa) = m.eco.escrever(&a).unwrap() else {
        panic!("aceita")
    };
    assert_eq!(recusa.regra, "dado_nao_permitido");
}

#[test]
fn c10_o_leitor_de_esquecimento_destroi_as_chaves() {
    let mut m = Mundo::novo();
    let marketing = m
        .cofre
        .guardar(TITULAR, "marketing", "gosta de fones", None)
        .unwrap();
    m.esquecer(TITULAR, &["marketing"]);
    let mut esquecedor = Esquecedor::abrir(&m.eco).unwrap();
    esquecedor
        .processar_pendentes(&m.eco, &m.cofre, usize::MAX)
        .unwrap();
    assert_eq!(m.cofre.ler(&marketing).unwrap(), None);
}

#[test]
fn c11_retencao_vencida_esquece_sozinha_e_fica_registrada() {
    let mut m = Mundo::novo();
    let fiscal = m
        .cofre
        .guardar(TITULAR, "obrigacao_fiscal", "nota 123", Some(100))
        .unwrap();
    Esquecedor::vencer(&mut m.eco, &m.cofre, 200).unwrap();
    assert_eq!(m.cofre.ler(&fiscal).unwrap(), None);
    let esquecimentos: Vec<Entrada> = m
        .todas()
        .into_iter()
        .filter(|e| e.tipo == "titular_esquecido")
        .collect();
    assert_eq!(esquecimentos.len(), 1);
    assert_eq!(
        esquecimentos[0].dados["base"],
        Valor::Texto {
            v: "retencao_vencida".into()
        }
    );
}

#[test]
fn c12_entendimentos_sobre_o_titular_sao_descartados() {
    let mut m = Mundo::novo();
    let outro = "titular:t-2";
    m.escrever("codigo_cliente", TITULAR, "codigo", "X");
    m.escrever("codigo_cliente", outro, "codigo", "X");
    let mut inferidor = Inferidor::abrir(&m.eco).unwrap();
    inferidor
        .processar_pendentes(&mut m.eco, usize::MAX)
        .unwrap();
    let par = entidade_do_par(TITULAR, outro).0;
    assert!(
        m.eco
            .escrever(&promocao(&par, "sistema:cadastro"))
            .unwrap()
            .aceita()
    );
    inferidor
        .processar_pendentes(&mut m.eco, usize::MAX)
        .unwrap();
    assert!(inferidor.mesma_que(TITULAR).contains(outro));
    m.esquecer(TITULAR, &["execucao_de_contrato"]);
    inferidor
        .processar_pendentes(&mut m.eco, usize::MAX)
        .unwrap();
    assert_eq!(
        inferidor.entendimentos_de(TITULAR)[0].situacao,
        "descartado"
    );
    assert_eq!(
        inferidor.mesma_que(TITULAR),
        BTreeSet::from([TITULAR.to_string()])
    );
}

fn crm(m: &Mundo) -> Avisos {
    let mut avisos = Avisos::abrir(&m.eco).unwrap();
    let inscricao = Inscricao {
        relacao: "nome_do_cliente".into(),
        entidade: None,
        proposito: "atendimento".into(),
    };
    avisos.inscrever(&m.eco, "crm", inscricao).unwrap();
    avisos
}

#[test]
fn c13_quem_foi_avisado_recebe_o_esquecimento() {
    let mut m = Mundo::novo();
    let mut avisos = crm(&m);
    let referencia = m
        .cofre
        .guardar(TITULAR, "execucao_de_contrato", "Maria Souza", None)
        .unwrap();
    m.escrever("cadastro", TITULAR, "nome", &referencia);
    avisos.processar_pendentes(&m.eco, usize::MAX).unwrap();
    m.esquecer(TITULAR, &["execucao_de_contrato"]);
    avisos.processar_pendentes(&m.eco, usize::MAX).unwrap();
    let recebidos = avisos.receber("crm", 0, usize::MAX);
    assert_eq!(recebidos.len(), 2);
    assert_eq!(
        (
            recebidos[1].relacao.as_str(),
            recebidos[1].entidade.as_str()
        ),
        ("esquecimento", TITULAR)
    );
}

#[test]
fn c14_titular_fora_do_padrao_e_recusado() {
    let m = Mundo::novo();
    assert!(m.cofre.guardar("Titular!", "marketing", "x", None).is_err());
    assert!(m.cofre.guardar("../../x", "marketing", "x", None).is_err());
    assert!(m.cofre.ler("cofre:../x/1").is_err());
}

#[test]
fn c15_reprocessar_nao_duplica_aviso_nem_esquecimento() {
    let mut m = Mundo::novo();
    let mut avisos = crm(&m);
    let referencia = m
        .cofre
        .guardar(TITULAR, "obrigacao_fiscal", "Maria Souza", Some(100))
        .unwrap();
    m.escrever("cadastro", TITULAR, "nome", &referencia);
    avisos.processar_pendentes(&m.eco, usize::MAX).unwrap();
    Esquecedor::vencer(&mut m.eco, &m.cofre, 200).unwrap();
    Esquecedor::vencer(&mut m.eco, &m.cofre, 300).unwrap();
    avisos.processar_pendentes(&m.eco, usize::MAX).unwrap();
    drop(avisos);
    fs::remove_file(m.diretorio.join("leitores/avisos.json")).unwrap();
    let mut avisos = Avisos::abrir(&m.eco).unwrap();
    avisos.processar_pendentes(&m.eco, usize::MAX).unwrap();
    assert_eq!(avisos.receber("crm", 0, usize::MAX).len(), 2);
    assert_eq!(
        m.todas()
            .iter()
            .filter(|e| e.tipo == "titular_esquecido")
            .count(),
        1
    );
}

#[test]
fn c13_fato_e_esquecimento_no_mesmo_trecho() {
    let mut m = Mundo::novo();
    let mut avisos = crm(&m);
    let referencia = m
        .cofre
        .guardar(TITULAR, "execucao_de_contrato", "Maria Souza", None)
        .unwrap();
    m.escrever("cadastro", TITULAR, "nome", &referencia);
    m.esquecer(TITULAR, &["execucao_de_contrato"]);
    avisos.processar_pendentes(&m.eco, usize::MAX).unwrap();
    let recebidos = avisos.receber("crm", 0, usize::MAX);
    assert_eq!(
        recebidos
            .iter()
            .filter(|a| a.relacao == "esquecimento")
            .count(),
        1
    );
}

#[test]
fn c12_fato_depois_do_esquecimento_nao_reagrupa() {
    let mut m = Mundo::novo();
    let outro = "titular:t-2";
    m.escrever("codigo_cliente", outro, "codigo", "X");
    let mut inferidor = Inferidor::abrir(&m.eco).unwrap();
    m.esquecer(TITULAR, &["execucao_de_contrato"]);
    inferidor
        .processar_pendentes(&mut m.eco, usize::MAX)
        .unwrap();
    m.escrever("codigo_cliente", TITULAR, "codigo", "X");
    inferidor
        .processar_pendentes(&mut m.eco, usize::MAX)
        .unwrap();
    drop(inferidor);
    let mut inferidor = Inferidor::abrir(&m.eco).unwrap();
    m.escrever("codigo_cliente", TITULAR, "codigo", "X");
    inferidor
        .processar_pendentes(&mut m.eco, usize::MAX)
        .unwrap();
    assert!(inferidor.entendimentos_de(TITULAR).is_empty());
}

/// Spec 54: a finalidade de uma referência, sem decifrar; `None` para a que não existe.
#[test]
fn spec54_finalidade_de_uma_referencia() {
    let m = Mundo::novo();
    let referencia = m
        .cofre
        .guardar(TITULAR, "atendimento", "Ana", None)
        .unwrap();
    assert_eq!(
        m.cofre.finalidade_de(&referencia).unwrap().as_deref(),
        Some("atendimento")
    );
    assert_eq!(
        m.cofre
            .finalidade_de(&format!("cofre:{TITULAR}/99"))
            .unwrap(),
        None
    );
    assert!(m.cofre.finalidade_de("sem-prefixo").is_err());
}
