//! Spec 44-achar-pelo-nome, critérios C7 a C11, pela porta.

mod comum;

use std::fs;
use std::time::{Duration, Instant};

use comum::*;
use porta::Participante;
use serde_json::{Value, json};

fn dominio() -> Value {
    let rel =
        |nome: &str| json!({"nome": nome, "significado": nome, "tipo": "texto", "dona": "banco"});
    let tipo = |nome: &str, relacao: &str| {
        json!({"nome": nome, "fonte": "banco", "papeis": ["cliente"], "ancora": "cliente",
               "permissao": {"texto": "Teste.", "autores": ["sistema:banco"], "proposito": "registrar"},
               "efeitos": [{"papel": "cliente", "relacao": relacao, "operacao": "=", "campo": "v"}]})
    };
    json!({"relacoes": [rel("nome"), rel("apelido")],
           "tipos": [tipo("nomear", "nome"), tipo("apelidar", "apelido")],
           "propositos": {"consultar": ["comum"], "outro": ["comum"]}})
}

fn ambiente() -> Ambiente {
    Ambiente::com(|c| {
        let arquivo = c.dominio.with_file_name("dominio-busca.json");
        fs::write(&arquivo, dominio().to_string()).unwrap();
        c.dominio = arquivo;
        c.participantes.insert(
            "t-banco".into(),
            Participante {
                nome: "sistema:banco".into(),
                propositos: ["consultar".to_string()].into(),
                replica: false,
            },
        );
    })
}

fn escrever(c: &mut Cliente, tipo: &str, cliente: &str, texto: &str) {
    let corpo = json!({"tipo": tipo, "papeis": {"cliente": cliente},
        "dados": {"v": {"t": "texto", "v": texto}}, "autor": "sistema:banco", "proposito": "registrar"});
    let (status, r) = c.pedir("POST", "/escrever", Some("t-banco"), Some(&corpo));
    assert_eq!(status, 200, "{r}");
}

fn atraso_da_busca(c: &mut Cliente) -> u64 {
    let (_, saude) = c.pedir("GET", "/saude", Some("t-banco"), None);
    saude["atraso"]["busca"].as_u64().expect("atraso.busca")
}

/// Espera a busca ler tudo: C10.
fn em_dia(c: &mut Cliente) {
    let prazo = Instant::now() + Duration::from_secs(10);
    while atraso_da_busca(c) > 0 {
        assert!(Instant::now() < prazo, "a busca não alcançou o fluxo");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn buscar(c: &mut Cliente, consulta: &str) -> (u16, Value) {
    c.pedir(
        "GET",
        &format!("/buscar?proposito=consultar&{consulta}"),
        Some("t-banco"),
        None,
    )
}

fn povoar() -> (Ambiente, Cliente) {
    let a = ambiente();
    let mut c = a.cliente();
    escrever(&mut c, "nomear", "cliente:1", "Acácio Favacho");
    escrever(&mut c, "nomear", "cliente:2", "Acácio Lima");
    escrever(&mut c, "apelidar", "cliente:3", "Acácio");
    em_dia(&mut c);
    (a, c)
}

#[test]
fn c7_achados_maximo_e_cortado() {
    let (_a, mut c) = povoar();
    let (status, r) = buscar(&mut c, "texto=acacio+favacho");
    assert_eq!(status, 200, "{r}");
    assert_eq!(
        r,
        json!({"achados": [{"entidade": "cliente:1", "relacao": "nome", "valor": "Acácio Favacho"}], "cortado": false,
               "parcial": false})
    );
    let (_, r) = buscar(&mut c, "texto=ac%C3%A1cio&maximo=2");
    assert_eq!(r["achados"].as_array().unwrap().len(), 2);
    assert_eq!(r["cortado"], json!(true));
    let (_, r) = buscar(&mut c, "texto=acacio");
    assert_eq!(r["achados"].as_array().unwrap().len(), 3);
    assert_eq!(r["cortado"], json!(false));
}

#[test]
fn c8_so_pela_relacao_pedida() {
    let (_a, mut c) = povoar();
    let (_, r) = buscar(&mut c, "texto=acacio&relacao=apelido");
    assert_eq!(
        r["achados"],
        json!([{"entidade": "cliente:3", "relacao": "apelido", "valor": "Acácio"}])
    );
}

#[test]
fn c9_sem_token_ou_sem_proposito_e_recusado() {
    let (_a, mut c) = povoar();
    let (status, _) = c.pedir(
        "GET",
        "/buscar?proposito=consultar&texto=acacio",
        None,
        None,
    );
    assert_eq!(status, 401);
    let (status, _) = c.pedir(
        "GET",
        "/buscar?proposito=outro&texto=acacio",
        Some("t-banco"),
        None,
    );
    assert_eq!(status, 403);
}

#[test]
fn c10_atraso_da_busca_chega_a_zero() {
    let a = ambiente();
    let mut c = a.cliente();
    for i in 0..50 {
        escrever(
            &mut c,
            "nomear",
            &format!("cliente:{i}"),
            &format!("Nome {i}"),
        );
    }
    em_dia(&mut c);
    assert_eq!(atraso_da_busca(&mut c), 0);
    let (_, r) = buscar(&mut c, "texto=nome+49");
    assert_eq!(r["achados"][0]["entidade"], json!("cliente:49"));
}

#[test]
fn c11_travessia_diz_quando_a_origem_nao_tem_ligacoes() {
    let (_a, mut c) = povoar();
    let prazo = Instant::now() + Duration::from_secs(10);
    let travessia = |c: &mut Cliente, origem: &str| {
        let corpo = json!({"origem": origem, "proposito": "consultar", "saltos": 1});
        let (status, r) = c.pedir("POST", "/atravessar", Some("t-banco"), Some(&corpo));
        assert_eq!(status, 200, "{r}");
        r["origem_sem_ligacoes"].clone()
    };
    while travessia(&mut c, "cliente:1") != json!(false) {
        assert!(Instant::now() < prazo, "a vizinhança não alcançou o fluxo");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(travessia(&mut c, "cliente:Acácio Favacho"), json!(true));
}

/// Spec 45, C12: os campos novos da travessia pela porta, e o 400 de `agrupar_por` sem forma.
#[test]
fn spec45_c12_travessia_seletiva_pela_porta() {
    let (_a, mut c) = povoar();
    let prazo = Instant::now() + Duration::from_secs(10);
    let pedir = |c: &mut Cliente, corpo: Value| {
        c.pedir("POST", "/atravessar", Some("t-banco"), Some(&corpo))
    };
    let corpo = json!({"origem": "cliente:1", "proposito": "consultar", "saltos": 1, "tipos": ["nomear"],
                       "com": "cliente:1", "pular": 0, "agrupar_por": "papel:cliente", "maximo_de_grupos": 5,
                       "acontecimentos": 10});
    loop {
        let (status, r) = pedir(&mut c, corpo.clone());
        assert_eq!(status, 200, "{r}");
        if r["grupos"] == json!([{"chave": "cliente:1", "contagem": 1, "soma": {}}]) {
            assert_eq!(r["proximo"], Value::Null);
            assert_eq!(r["grupos_cortados"], json!(false));
            break;
        }
        assert!(Instant::now() < prazo, "{r}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let (status, r) = pedir(
        &mut c,
        json!({"origem": "cliente:1", "proposito": "consultar", "agrupar_por": "cliente"}),
    );
    assert_eq!(status, 400);
    assert!(
        r["erro"]
            .as_str()
            .unwrap()
            .contains("papel:<papel> ou dado:<dado>"),
        "{r}"
    );
}

/// Spec 48, C5 e C9: `com` na busca e `origens` na travessia, pela porta.
#[test]
fn spec48_c5_c9_com_na_busca_e_origens_na_travessia() {
    let (_a, mut c) = povoar();
    // Cada acontecimento só cita um cliente: nenhum outro aparece junto de cliente:1.
    let (status, r) = buscar(&mut c, "texto=acacio&com=cliente:1");
    assert_eq!(status, 200, "{r}");
    assert_eq!(
        r["achados"],
        json!([{"entidade": "cliente:1", "relacao": "nome", "valor": "Acácio Favacho"}])
    );
    let pedir = |c: &mut Cliente, corpo: Value| {
        c.pedir("POST", "/atravessar", Some("t-banco"), Some(&corpo))
    };
    // A vizinhança lê o fluxo na volta dela: espera os dois acontecimentos.
    let corpo = json!({"origens": ["cliente:1", "cliente:2", "cliente:9"], "proposito": "consultar", "saltos": 1});
    let prazo = Instant::now() + Duration::from_secs(10);
    let r = loop {
        let (status, r) = pedir(&mut c, corpo.clone());
        assert_eq!(status, 200, "{r}");
        if r["acontecimentos"].as_array().unwrap().len() == 2 {
            break r;
        }
        assert!(Instant::now() < prazo, "{r}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(r["origens_sem_ligacoes"], json!(["cliente:9"]));
    let (status, _) = pedir(&mut c, json!({"proposito": "consultar"}));
    assert_eq!(status, 400);
}

/// Spec 48, C9: `origem` e `origens` juntas valem como uma lista só, sem repetir.
#[test]
fn spec48_c9_origem_e_origens_juntas() {
    let (_a, mut c) = povoar();
    let corpo = json!({"origem": "cliente:1", "origens": ["cliente:1", "cliente:3"], "proposito": "consultar",
                       "saltos": 1});
    let prazo = Instant::now() + Duration::from_secs(10);
    loop {
        let (status, r) = c.pedir("POST", "/atravessar", Some("t-banco"), Some(&corpo));
        assert_eq!(status, 200, "{r}");
        if r["acontecimentos"].as_array().unwrap().len() == 2 {
            assert_eq!(r["entidades"], json!({"cliente:1": 0, "cliente:3": 0}));
            break;
        }
        assert!(Instant::now() < prazo, "{r}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Spec 49, C5 a C8: grupos primeiro, listas só com `listar`, e `onde`/`exceto` mal formados.
#[test]
fn spec49_c5_a_c8_grupos_primeiro_listar_e_filtro_por_dado() {
    let (_a, mut c) = povoar();
    let pedir = |c: &mut Cliente, corpo: Value| {
        c.pedir("POST", "/atravessar", Some("t-banco"), Some(&corpo))
    };
    let base = json!({"origens": ["cliente:1", "cliente:2"], "proposito": "consultar", "saltos": 1,
                      "agrupar_por": "papel:cliente"});
    let prazo = Instant::now() + Duration::from_secs(10);
    let r = loop {
        let (status, r) = pedir(&mut c, base.clone());
        assert_eq!(status, 200, "{r}");
        if r["atravessados"] == json!(2) {
            break r;
        }
        assert!(Instant::now() < prazo, "{r}");
        std::thread::sleep(Duration::from_millis(20));
    };
    let chaves: Vec<&String> = r.as_object().unwrap().keys().collect();
    assert_eq!(chaves[0], "grupos", "{chaves:?}");
    for lista in ["entidades", "acontecimentos", "detalhe"] {
        assert!(r.get(lista).is_none(), "{lista} veio sem listar");
    }
    let mut com_listas = base.clone();
    com_listas["listar"] = json!(true);
    let (_, r) = pedir(&mut c, com_listas);
    let chaves: Vec<&String> = r.as_object().unwrap().keys().collect();
    let posicao = |k: &str| chaves.iter().position(|c| *c == k).unwrap();
    assert!(posicao("grupos") < posicao("entidades") && posicao("grupos") < posicao("detalhe"));
    assert_eq!(r["acontecimentos"].as_array().unwrap().len(), 2);
    // O dado `v` dos acontecimentos: só o de "Acácio Favacho" passa.
    let mut filtro = base.clone();
    filtro["onde"] = json!({"v": "Acácio Favacho"});
    let (_, r) = pedir(&mut c, filtro);
    assert_eq!(
        r["grupos"],
        json!([{"chave": "cliente:1", "contagem": 1, "soma": {}}])
    );
    let mut ruim = base.clone();
    ruim["exceto"] = json!({"v": 3});
    let (status, _) = pedir(&mut c, ruim);
    assert_eq!(status, 400);
    let mut ruim = base;
    ruim["onde"] = json!(["v"]);
    let (status, _) = pedir(&mut c, ruim);
    assert_eq!(status, 400);
}

/// Spec 51, C5 e C6: `parcial` e `faltaram` no JSON de `/buscar`.
#[test]
fn spec51_c5_c6_parcial_e_faltaram_no_json() {
    let (_a, mut c) = povoar();
    let (_, r) = buscar(&mut c, "texto=acacio+favacho");
    assert_eq!(r["parcial"], json!(false));
    assert!(r["achados"][0].get("faltaram").is_none());
    let (status, r) = buscar(&mut c, "texto=acacio+souza");
    assert_eq!(status, 200, "{r}");
    assert_eq!(r["parcial"], json!(true));
    let achados = r["achados"].as_array().unwrap();
    assert!(!achados.is_empty());
    assert!(
        achados.iter().all(|a| a["faltaram"] == json!(["souza"])),
        "{r}"
    );
}
