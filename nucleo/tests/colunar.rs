//! Spec 21-colunar, critérios C1 a C15.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use nucleo::{Acontecimento, Colunar, Dominio, Ecossistema, Opcoes, Valor};
use serde_json::{Value, json};

const DIA: i64 = 86_400_000;
const ANA: &str = "cliente:ana";
const BIA: &str = "cliente:bia";
const TITULAR: &str = "cliente:t-91af";
const TUDO: (i64, i64) = (i64::MIN, i64::MAX);

fn relacao(nome: &str, tipo: Value, perfil: Option<&str>) -> Value {
    let mut r = json!({"nome": nome, "significado": nome, "tipo": tipo, "dona": "loja"});
    if let Some(p) = perfil {
        r["perfil_de_uso"] = json!(p);
    }
    r
}

fn tipo(nome: &str, relacao: &str, sensibilidade: &str) -> Value {
    json!({"nome": nome, "fonte": "loja", "papeis": ["cliente"], "ancora": "cliente",
           "permissao": {"texto": "Teste.", "autores": ["sistema:loja"], "proposito": "registrar"},
           "efeitos": [{"papel": "cliente", "relacao": relacao, "operacao": "=", "campo": "v"}],
           "sensibilidade": sensibilidade})
}

fn dominio() -> Value {
    let mut nome = relacao("nome", json!("texto"), None);
    nome["pessoal"] = json!(true);
    json!({
        "relacoes": [
            relacao("valor_da_compra", json!({"quantia": "BRL"}), Some("historico_analitico")),
            relacao("gasto_medico", json!({"quantia": "BRL"}), Some("quente_pontual")),
            relacao("apelido", json!("texto"), None),
            relacao("endereco", json!("texto"), Some("ligacao")),
            relacao("reclamacao", json!("texto"), Some("textual")),
            relacao("indicado_por", json!("texto"), Some("historico_analitico")),
            nome
        ],
        "tipos": [
            tipo("compra", "valor_da_compra", "comum"),
            tipo("consulta", "gasto_medico", "saude"),
            tipo("apelidar", "apelido", "comum"),
            tipo("mudar", "endereco", "comum"),
            tipo("reclamar", "reclamacao", "comum"),
            tipo("indicar", "indicado_por", "comum")
        ],
        "propositos": {"analise": ["comum"], "medico": ["comum", "saude"]}
    })
}

struct Limpeza(PathBuf);

impl Drop for Limpeza {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Mundo {
    diretorio: PathBuf,
    agora: Rc<Cell<i64>>,
    eco: Ecossistema,
    limpeza: Limpeza,
}

fn diretorio_novo() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!(
        "nucleo-spec21-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&d);
    d
}

impl Mundo {
    fn novo() -> Mundo {
        let diretorio = diretorio_novo();
        let agora = Rc::new(Cell::new(0));
        let relogio = {
            let agora = Rc::clone(&agora);
            Box::new(move || {
                agora.set(agora.get() + 1);
                agora.get()
            })
        };
        let dominio = Dominio::de_json(&dominio().to_string()).unwrap();
        let particoes = BTreeMap::from([("loja".to_string(), 2), ("cofre".to_string(), 1)]);
        let eco =
            Ecossistema::abrir(&diretorio, dominio, particoes, relogio, Opcoes::default()).unwrap();
        let limpeza = Limpeza(diretorio.clone());
        Mundo {
            diretorio,
            agora,
            eco,
            limpeza,
        }
    }

    fn escrever(&mut self, tipo: &str, cliente: &str, v: Value) {
        let a: Acontecimento =
            serde_json::from_value(json!({"tipo": tipo, "papeis": {"cliente": cliente},
            "dados": {"v": v}, "autor": "sistema:loja", "proposito": "registrar"}))
            .unwrap();
        assert!(self.eco.escrever(&a).unwrap().aceita());
    }

    fn compra(&mut self, cliente: &str, reais: i64) {
        self.escrever(
            "compra",
            cliente,
            json!({"t": "quantia", "q": reais, "u": "BRL"}),
        );
    }

    fn esquecer(&mut self, titular: &str) {
        let a: Acontecimento = serde_json::from_value(json!({"tipo": "titular_esquecido",
            "papeis": {"titular": titular},
            "dados": {"finalidades": {"t": "texto", "v": "marketing"}, "base": {"t": "texto", "v": "pedido"}},
            "autor": "sistema:cofre", "proposito": "esquecer"}))
        .unwrap();
        assert!(self.eco.escrever(&a).unwrap().aceita());
    }

    fn colunar(&self) -> Colunar {
        Colunar::abrir(&self.eco).unwrap()
    }

    fn processar(&self, c: &mut Colunar) -> u64 {
        c.processar_pendentes(&self.eco, usize::MAX).unwrap()
    }
}

fn linhas(c: &Colunar, relacao: &str, proposito: &str) -> Vec<nucleo::Linha> {
    c.linhas(relacao, proposito, TUDO.0, TUDO.1).unwrap()
}

fn bytes(pasta: &Path) -> u64 {
    fs::read_dir(pasta)
        .unwrap()
        .map(|i| i.unwrap().metadata().unwrap().len())
        .sum()
}

fn segmentos(colunar: &Path) -> Vec<PathBuf> {
    let mut todos = Vec::new();
    for relacao in fs::read_dir(colunar).unwrap() {
        let relacao = relacao.unwrap().path();
        if relacao.is_dir() {
            todos.extend(fs::read_dir(relacao).unwrap().map(|i| i.unwrap().path()));
        }
    }
    todos
}

#[test]
fn c1_perfil_de_uso_desconhecido_falha_ao_carregar() {
    for perfil in [
        "quente_pontual",
        "ligacao",
        "historico_analitico",
        "textual",
    ] {
        let mut d = dominio();
        d["relacoes"][0]["perfil_de_uso"] = json!(perfil);
        assert!(Dominio::de_json(&d.to_string()).is_ok(), "{perfil}");
    }
    let mut d = dominio();
    d["relacoes"][0]["perfil_de_uso"] = json!("frio");
    assert!(Dominio::de_json(&d.to_string()).is_err());
}

#[test]
fn c2_linhas_trazem_cada_efeito() {
    let mut m = Mundo::novo();
    m.compra(ANA, 100);
    m.compra(BIA, 300);
    m.escrever(
        "consulta",
        ANA,
        json!({"t": "quantia", "q": 50, "u": "BRL"}),
    );
    let mut c = m.colunar();
    m.processar(&mut c);
    let compras = linhas(&c, "valor_da_compra", "analise");
    assert_eq!(compras.len(), 2);
    let ana = compras.iter().find(|l| l.entidade == ANA).unwrap();
    assert_eq!(ana.valor, Valor::quantia(100, "BRL"));
    assert_eq!(ana.instante, 1);
    assert!(ana.efeito.starts_with("loja/p") && ana.efeito.ends_with("#0"));
    assert_eq!(linhas(&c, "gasto_medico", "medico").len(), 1);
}

#[test]
fn c3_relacao_sem_perfil_colunar_nao_ganha_arquivo() {
    let mut m = Mundo::novo();
    m.escrever("apelidar", ANA, json!({"t": "texto", "v": "Aninha"}));
    m.escrever("mudar", ANA, json!({"t": "texto", "v": "Rua A"}));
    m.escrever("reclamar", ANA, json!({"t": "texto", "v": "atrasou"}));
    m.compra(ANA, 1);
    let mut c = m.colunar();
    m.processar(&mut c);
    let colunar = m.diretorio.join("colunar");
    assert!(colunar.join("valor_da_compra").exists());
    assert!(!colunar.join("apelido").exists());
    assert!(!colunar.join("endereco").exists());
    assert!(!colunar.join("reclamacao").exists());
}

#[test]
fn c4_agregar_conta_e_totaliza_por_unidade() {
    let mut m = Mundo::novo();
    for v in [100, 300, 200] {
        m.compra(ANA, v);
    }
    let mut c = m.colunar();
    m.processar(&mut c);
    let a = c
        .agregar("valor_da_compra", "analise", TUDO.0, TUDO.1)
        .unwrap();
    assert_eq!(a.contagem, 3);
    assert_eq!(
        a.por_unidade["BRL"],
        nucleo::Totais {
            soma: 600,
            minimo: 100,
            maximo: 300
        }
    );
}

#[test]
fn c5_analise_nao_toca_o_registro() {
    let mut m = Mundo::novo();
    for (i, cliente) in [ANA, BIA, ANA].into_iter().enumerate() {
        m.compra(cliente, 10 * (i as i64 + 1));
    }
    let mut c = m.colunar();
    m.processar(&mut c);
    let antes = (
        linhas(&c, "valor_da_compra", "analise"),
        c.agregar("valor_da_compra", "analise", TUDO.0, TUDO.1)
            .unwrap(),
    );
    let Mundo {
        diretorio,
        eco,
        limpeza,
        ..
    } = m;
    drop(eco);
    fs::remove_dir_all(diretorio.join("loja")).unwrap();
    fs::remove_dir_all(diretorio.join("cofre")).unwrap();
    let depois = (
        linhas(&c, "valor_da_compra", "analise"),
        c.agregar("valor_da_compra", "analise", TUDO.0, TUDO.1)
            .unwrap(),
    );
    assert_eq!(antes.0.len(), 3);
    assert_eq!(depois, antes);
    drop(limpeza);
}

#[test]
fn c6_analise_de_um_dia_abre_um_arquivo() {
    let mut m = Mundo::novo();
    for dia in 0..3 {
        m.agora.set(dia * DIA + 10);
        m.compra(ANA, 1);
    }
    let mut c = m.colunar();
    m.processar(&mut c);
    let antes = c.arquivos_lidos();
    let um_dia = c
        .linhas("valor_da_compra", "analise", DIA, 2 * DIA)
        .unwrap();
    assert_eq!(um_dia.len(), 1);
    assert_eq!(c.arquivos_lidos() - antes, 1);
}

#[test]
fn c7_colunar_ocupa_no_maximo_um_terco_do_registro() {
    let mut m = Mundo::novo();
    for i in 0..10_000 {
        m.compra(&format!("cliente:{}", i % 500), 1000 + i % 97);
    }
    let mut c = m.colunar();
    m.processar(&mut c);
    let registro: u64 = m
        .eco
        .particoes()
        .flat_map(|p| p.trecho(0, usize::MAX).unwrap())
        .filter(|e| e.tipo == "compra")
        .map(|e| serde_json::to_vec(&e).unwrap().len() as u64 + 1)
        .sum();
    let colunar = bytes(&m.diretorio.join("colunar/valor_da_compra"));
    assert!(
        colunar * 3 <= registro,
        "colunar {colunar} bytes, registro {registro} bytes"
    );
}

#[test]
fn c8_sensibilidade_nao_alcancada_fica_de_fora() {
    let mut m = Mundo::novo();
    m.escrever(
        "consulta",
        ANA,
        json!({"t": "quantia", "q": 50, "u": "BRL"}),
    );
    let mut c = m.colunar();
    m.processar(&mut c);
    assert!(linhas(&c, "gasto_medico", "analise").is_empty());
    assert_eq!(
        c.agregar("gasto_medico", "analise", TUDO.0, TUDO.1)
            .unwrap()
            .contagem,
        0
    );
    assert_eq!(linhas(&c, "gasto_medico", "medico").len(), 1);
}

#[test]
fn c9_reprocessar_nao_duplica() {
    let mut m = Mundo::novo();
    m.compra(ANA, 1);
    m.compra(BIA, 2);
    let mut c = m.colunar();
    m.processar(&mut c);
    drop(c);
    fs::remove_file(m.diretorio.join("leitores/colunar.json")).unwrap();
    let mut c = m.colunar();
    assert_eq!(m.processar(&mut c), 2);
    assert_eq!(linhas(&c, "valor_da_compra", "analise").len(), 2);
}

#[test]
fn c10_reconstruida_do_registro() {
    let mut m = Mundo::novo();
    for dia in 0..3 {
        m.agora.set(dia * DIA);
        m.compra(ANA, dia + 1);
        m.compra(BIA, dia + 10);
    }
    let mut c = m.colunar();
    m.processar(&mut c);
    let antes = linhas(&c, "valor_da_compra", "analise");
    drop(c);
    fs::remove_dir_all(m.diretorio.join("colunar")).unwrap();
    fs::remove_file(m.diretorio.join("leitores/colunar.json")).unwrap();
    let mut c = m.colunar();
    m.processar(&mut c);
    assert_eq!(linhas(&c, "valor_da_compra", "analise"), antes);
}

#[test]
fn c11_reabrir_continua_da_posicao() {
    let mut m = Mundo::novo();
    m.compra(ANA, 1);
    m.compra(BIA, 2);
    let mut c = m.colunar();
    m.processar(&mut c);
    drop(c);
    m.compra(ANA, 3);
    let mut c = m.colunar();
    assert_eq!(c.atraso(&m.eco), 1);
    assert_eq!(m.processar(&mut c), 1);
    assert_eq!(linhas(&c, "valor_da_compra", "analise").len(), 3);
}

#[test]
fn c12_escrever_nao_espera_a_projecao() {
    let mut m = Mundo::novo();
    let mut c = m.colunar();
    for v in 1..=3 {
        m.compra(ANA, v);
    }
    assert_eq!(c.atraso(&m.eco), 3);
    assert!(linhas(&c, "valor_da_compra", "analise").is_empty());
    m.processar(&mut c);
    assert_eq!(c.atraso(&m.eco), 0);
    assert_eq!(linhas(&c, "valor_da_compra", "analise").len(), 3);
}

#[test]
fn c13_esquecido_some_dos_segmentos_e_vira_anonimo() {
    let mut m = Mundo::novo();
    m.compra(TITULAR, 100);
    m.compra(ANA, 5);
    let mut c = m.colunar();
    m.processar(&mut c);
    m.esquecer(TITULAR);
    m.processar(&mut c);
    for segmento in segmentos(&m.diretorio.join("colunar")) {
        assert!(
            !fs::read_to_string(&segmento).unwrap().contains(TITULAR),
            "{}",
            segmento.display()
        );
    }
    let compras = linhas(&c, "valor_da_compra", "analise");
    let anonima = compras
        .iter()
        .find(|l| l.valor == Valor::quantia(100, "BRL"))
        .unwrap();
    assert!(
        anonima.entidade.starts_with("anonimo:"),
        "{}",
        anonima.entidade
    );
    assert!(compras.iter().any(|l| l.entidade == ANA));
}

#[test]
fn c14_totais_permanecem_depois_do_esquecimento() {
    let mut m = Mundo::novo();
    m.compra(TITULAR, 100);
    m.compra(ANA, 5);
    let mut c = m.colunar();
    m.processar(&mut c);
    let antes = c
        .agregar("valor_da_compra", "analise", TUDO.0, TUDO.1)
        .unwrap();
    m.esquecer(TITULAR);
    m.processar(&mut c);
    assert_eq!(
        c.agregar("valor_da_compra", "analise", TUDO.0, TUDO.1)
            .unwrap(),
        antes
    );
}

#[test]
fn c15_efeito_de_esquecido_entra_anonimo() {
    let mut m = Mundo::novo();
    m.esquecer(TITULAR);
    let mut c = m.colunar();
    m.processar(&mut c);
    m.compra(TITULAR, 7);
    m.processar(&mut c);
    drop(c);
    // Reprocessar do zero, trecho a trecho, com o fato antes do esquecimento na ordem de entrega.
    fs::remove_dir_all(m.diretorio.join("colunar/valor_da_compra")).unwrap();
    fs::remove_file(m.diretorio.join("leitores/colunar.json")).unwrap();
    let mut c = m.colunar();
    while c.processar_pendentes(&m.eco, 1).unwrap() > 0 {}
    let compras = linhas(&c, "valor_da_compra", "analise");
    assert_eq!(compras.len(), 1);
    assert!(compras[0].entidade.starts_with("anonimo:"));
    for segmento in segmentos(&m.diretorio.join("colunar")) {
        assert!(!fs::read_to_string(&segmento).unwrap().contains(TITULAR));
    }
}

fn sem_titular_nos_segmentos(m: &Mundo) {
    for segmento in segmentos(&m.diretorio.join("colunar")) {
        assert!(
            !fs::read_to_string(&segmento).unwrap().contains(TITULAR),
            "{}",
            segmento.display()
        );
    }
}

#[test]
fn c13_fato_e_esquecimento_no_mesmo_trecho() {
    let mut m = Mundo::novo();
    m.compra(TITULAR, 100);
    m.esquecer(TITULAR);
    let mut c = m.colunar();
    m.processar(&mut c);
    sem_titular_nos_segmentos(&m);
    assert!(
        linhas(&c, "valor_da_compra", "analise")[0]
            .entidade
            .starts_with("anonimo:")
    );
}

#[test]
fn c10_reconstruir_do_zero_mantem_o_esquecimento() {
    let mut m = Mundo::novo();
    m.compra(TITULAR, 100);
    m.compra(ANA, 5);
    let mut c = m.colunar();
    m.processar(&mut c);
    m.esquecer(TITULAR);
    m.processar(&mut c);
    let antes = c
        .agregar("valor_da_compra", "analise", TUDO.0, TUDO.1)
        .unwrap();
    drop(c);
    fs::remove_dir_all(m.diretorio.join("colunar")).unwrap();
    fs::remove_file(m.diretorio.join("leitores/colunar.json")).unwrap();
    let mut c = m.colunar();
    m.processar(&mut c);
    sem_titular_nos_segmentos(&m);
    assert_eq!(
        c.agregar("valor_da_compra", "analise", TUDO.0, TUDO.1)
            .unwrap(),
        antes
    );
}

#[test]
fn c15_reprocessar_do_zero_sem_estado_entra_anonimo() {
    let mut m = Mundo::novo();
    m.compra(TITULAR, 100);
    m.esquecer(TITULAR);
    m.compra(TITULAR, 7);
    let mut c = m.colunar();
    m.processar(&mut c);
    drop(c);
    fs::remove_dir_all(m.diretorio.join("colunar")).unwrap();
    fs::remove_file(m.diretorio.join("leitores/colunar.json")).unwrap();
    let mut c = m.colunar();
    while c.processar_pendentes(&m.eco, 1).unwrap() > 0 {}
    sem_titular_nos_segmentos(&m);
    let compras = linhas(&c, "valor_da_compra", "analise");
    assert_eq!(compras.len(), 2);
    assert!(compras.iter().all(|l| l.entidade.starts_with("anonimo:")));
}

#[test]
fn c13_valor_que_cita_esquecido_depois_do_esquecimento() {
    let mut m = Mundo::novo();
    m.escrever("indicar", ANA, json!({"t": "texto", "v": TITULAR}));
    m.esquecer(TITULAR);
    let mut c = m.colunar();
    m.processar(&mut c);
    m.escrever("indicar", BIA, json!({"t": "texto", "v": TITULAR}));
    m.processar(&mut c);
    sem_titular_nos_segmentos(&m);
    assert_eq!(linhas(&c, "indicado_por", "analise").len(), 2);
}

// ---------- spec 46: agregado por entidade ----------

fn por_entidade(
    c: &Colunar,
    relacao: &str,
    ajustar: impl FnOnce(&mut nucleo::PorEntidade),
) -> nucleo::Ranking {
    let mut pedido = nucleo::PorEntidade {
        relacao: relacao.into(),
        proposito: "analise".into(),
        maximo: 50,
        ..nucleo::PorEntidade::default()
    };
    ajustar(&mut pedido);
    c.por_entidade(&pedido).unwrap()
}

fn nomes(r: &nucleo::Ranking) -> Vec<&str> {
    r.entidades.iter().map(|v| v.entidade.as_str()).collect()
}

const CIA: &str = "cliente:cia";

fn tres_clientes() -> (Mundo, Colunar) {
    let mut m = Mundo::novo();
    m.compra(ANA, 10);
    m.compra(BIA, 20);
    m.compra(ANA, 30);
    m.compra(CIA, 25);
    let mut c = m.colunar();
    m.processar(&mut c);
    (m, c)
}

#[test]
fn spec46_c3_ultimo_contagem_e_instante_por_entidade() {
    let (_m, c) = tres_clientes();
    let r = por_entidade(&c, "valor_da_compra", |_| {});
    assert_eq!(nomes(&r), [ANA, BIA, CIA]);
    let ana = &r.entidades[0];
    assert_eq!(
        (ana.ultimo.clone(), ana.contagem),
        (Valor::quantia(30, "BRL"), 2)
    );
    assert!(ana.instante > r.entidades[1].instante);
}

#[test]
fn spec46_c4_total_conta_tambem_quem_ficou_fora_do_maximo() {
    let (_m, c) = tres_clientes();
    let r = por_entidade(&c, "valor_da_compra", |p| p.maximo = 1);
    assert_eq!(r.entidades.len(), 1);
    assert!(r.cortado);
    assert_eq!(r.total_de_entidades, 3);
    assert_eq!(r.soma["BRL"], 30 + 20 + 25);
}

#[test]
fn spec46_c5_ordem_pelo_valor() {
    let (_m, c) = tres_clientes();
    let r = por_entidade(&c, "valor_da_compra", |p| p.ordem = nucleo::Ordem::Valor);
    assert_eq!(nomes(&r), [ANA, CIA, BIA]);
}

#[test]
fn spec46_c6_ordem_pela_contagem_empate_pela_entidade() {
    let (mut m, mut c) = tres_clientes();
    // CIA passa a ter mais afirmações que ANA: a ordem por contagem deixa de ser a da entidade.
    m.compra(CIA, 1);
    m.compra(CIA, 2);
    m.processar(&mut c);
    let r = por_entidade(&c, "valor_da_compra", |p| p.ordem = nucleo::Ordem::Contagem);
    assert_eq!(nomes(&r), [CIA, ANA, BIA]);
    let contagens: Vec<u64> = r.entidades.iter().map(|v| v.contagem).collect();
    assert_eq!(contagens, [3, 2, 1]);
    m.compra(BIA, 3);
    m.processar(&mut c);
    let r = por_entidade(&c, "valor_da_compra", |p| p.ordem = nucleo::Ordem::Contagem);
    assert_eq!(
        nomes(&r),
        [CIA, ANA, BIA],
        "empate de ANA e BIA (2 e 2) pela entidade"
    );
    assert_eq!(
        nomes(&por_entidade(&c, "valor_da_compra", |_| {})),
        [ANA, BIA, CIA]
    );
}

#[test]
fn spec46_c7_filtro_pelo_ultimo_valor() {
    let mut m = Mundo::novo();
    m.escrever("indicar", ANA, json!({"t": "texto", "v": BIA}));
    m.escrever("indicar", CIA, json!({"t": "texto", "v": ANA}));
    m.escrever("indicar", CIA, json!({"t": "texto", "v": BIA}));
    let mut c = m.colunar();
    m.processar(&mut c);
    let r = por_entidade(&c, "indicado_por", |p| p.valor = Some(BIA.into()));
    assert_eq!(nomes(&r), [ANA, CIA]);
    let r = por_entidade(&c, "indicado_por", |p| p.valor = Some(ANA.into()));
    assert!(r.entidades.is_empty());
}

#[test]
fn spec46_c8_so_as_entidades_pedidas() {
    let (_m, c) = tres_clientes();
    let r = por_entidade(&c, "valor_da_compra", |p| {
        p.entidades = Some([BIA.to_string(), CIA.to_string()].into());
    });
    assert_eq!(nomes(&r), [BIA, CIA]);
    assert_eq!(r.soma["BRL"], 45);
}

#[test]
fn spec46_c10_sensibilidade_fora_do_proposito_nao_entra() {
    let mut m = Mundo::novo();
    m.escrever(
        "consulta",
        ANA,
        json!({"t": "quantia", "q": 900, "u": "BRL"}),
    );
    let mut c = m.colunar();
    m.processar(&mut c);
    let r = por_entidade(&c, "gasto_medico", |_| {});
    assert!(r.entidades.is_empty() && r.soma.is_empty() && r.total_de_entidades == 0);
    let r = por_entidade(&c, "gasto_medico", |p| p.proposito = "medico".into());
    assert_eq!(nomes(&r), [ANA]);
}

#[test]
fn spec46_c11_esquecido_nao_aparece() {
    let mut m = Mundo::novo();
    m.compra(TITULAR, 100);
    m.compra(ANA, 5);
    let mut c = m.colunar();
    m.processar(&mut c);
    m.esquecer(TITULAR);
    m.processar(&mut c);
    let r = por_entidade(&c, "valor_da_compra", |_| {});
    assert_eq!(nomes(&r), [ANA]);
    assert!(
        r.entidades
            .iter()
            .all(|v| !v.entidade.starts_with("anonimo:"))
    );
}
