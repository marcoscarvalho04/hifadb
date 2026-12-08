//! Spec 40-cotas-pela-porta: dividir, juntar e repor pela porta; escrita nas cotas; entidades quentes no `/saude`.

mod comum;
mod varios_nos;

use std::thread;
use std::time::{Duration, Instant};

use comum::*;
use nucleo::cotas::nomes_em;
use nucleo::indice_da_particao;
use porta::Participante;
use serde_json::{Value, json};
use varios_nos::*;

const PRODUTO: &str = "produto:1";

/// A loja com o estoque em 2 cotas, uma retirada (débito na âncora) e as vendas, contadas sem cotas.
fn dominio() -> Value {
    let mut d = dominio_da_loja();
    for r in d["relacoes"].as_array_mut().unwrap() {
        if r["nome"] == "estoque" {
            r["cotas"] = json!(2);
        }
    }
    d["relacoes"].as_array_mut().unwrap().push(json!(
        {"nome": "vendas", "significado": "Unidades vendidas", "tipo": {"quantia": "un"}, "dona": "loja"}
    ));
    let tipos = d["tipos"].as_array_mut().unwrap();
    tipos.push(json!(
        {"nome": "retirada", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
         "permissao": permissao("sistema:estoque", "abastecer"),
         "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "-=", "campo": "quantidade"}]}
    ));
    tipos.push(json!(
        {"nome": "venda", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
         "permissao": permissao("sistema:estoque", "abastecer"),
         "efeitos": [{"papel": "produto", "relacao": "vendas", "operacao": "+=", "campo": "quantidade"}]}
    ));
    d
}

/// As cotas do produto: a dele e a outra.
fn nomes() -> Vec<String> {
    nomes_em(PRODUTO, 2, 2)
}

fn particao(entidade: &str) -> String {
    format!("loja/p{}", indice_da_particao(entidade, 2))
}

fn com_operador(limiar: u64) -> impl FnOnce(&mut porta::Configuracao) {
    move |c| {
        c.participantes.insert(
            "t-operador".into(),
            Participante {
                nome: "agente:operador".into(),
                propositos: ["repassar_cota".to_string()].into(),
                replica: false,
            },
        );
        c.limiar_de_cotas = limiar;
    }
}

/// Um nó com as duas partições da loja.
fn um_no(limiar: u64) -> Ambiente {
    no_com(
        "a",
        &dominio(),
        &[("loja", 2)],
        &[("a", &endereco_livre(), &["loja/p0", "loja/p1"])],
        &[],
        com_operador(limiar),
    )
}

fn escrita(tipo: &str, q: i64, chave: Option<&str>) -> Value {
    let mut a = json!({"tipo": tipo, "papeis": {"produto": PRODUTO}, "dados": {"quantidade": un(q)},
                       "autor": "sistema:estoque", "proposito": "abastecer"});
    if let Some(chave) = chave {
        a["chave"] = json!(chave);
    }
    a
}

fn abastecer(no: &Ambiente, q: i64) {
    let (status, corpo) = escrever(no, "t-estoque", &escrita("abastecimento", q, None));
    assert_eq!(status, 200, "{corpo}");
}

fn retirar(no: &Ambiente, q: i64, chave: Option<&str>) -> (u16, Value) {
    escrever(no, "t-estoque", &escrita("retirada", q, chave))
}

fn mexer(no: &Ambiente, token: &str, consulta: &str) -> (u16, Value) {
    no.cliente().pedir(
        "POST",
        &format!("/cotas?entidade={PRODUTO}&relacao=estoque&{consulta}"),
        Some(token),
        None,
    )
}

fn ler_cotas(no: &Ambiente) -> Value {
    let (status, corpo) = no.cliente().pedir(
        "GET",
        &format!("/cotas?entidade={PRODUTO}&relacao=estoque&proposito=atendimento"),
        Some("t-risco"),
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    corpo
}

/// O saldo de cada cota, em unidades; cota sem valor é `None`.
fn saldos(no: &Ambiente) -> Vec<Option<i64>> {
    ler_cotas(no)["cotas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["valor"]["q"].as_i64())
        .collect()
}

fn esperar_saldos(no: &Ambiente, esperados: &[Option<i64>]) {
    esperar(&format!("as cotas em {esperados:?}"), || {
        saldos(no) == esperados
    });
}

/// Dez unidades divididas em duas cotas de cinco.
fn dividido(no: &Ambiente) {
    abastecer(no, 10);
    let (status, corpo) = mexer(no, "t-operador", "acao=dividir");
    assert_eq!(status, 200, "{corpo}");
    esperar_saldos(no, &[Some(5), Some(5)]);
}

fn quentes(no: &Ambiente) -> Vec<Value> {
    saude(no)["cotas"]["quentes"].as_array().unwrap().clone()
}

#[test]
fn c1_sem_o_proposito_e_403() {
    let a = um_no(500);
    abastecer(&a, 10);
    let (status, corpo) = mexer(&a, "t-estoque", "acao=dividir");
    assert_eq!(status, 403, "{corpo}");
    thread::sleep(Duration::from_millis(300));
    assert_eq!(saldos(&a), [Some(10), None]);
}

#[test]
fn c2_dividir_conserva_o_total() {
    let a = um_no(500);
    assert_ne!(particao(&nomes()[0]), particao(&nomes()[1]));
    dividido(&a);
    let cotas = ler_cotas(&a);
    assert_eq!(cotas["total"], un(10), "{cotas}");
    let nomes_lidos: Vec<&str> = cotas["cotas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["entidade"].as_str().unwrap())
        .collect();
    assert_eq!(nomes_lidos, nomes());
}

#[test]
fn c3_juntar_devolve_tudo_a_entidade() {
    let a = um_no(500);
    dividido(&a);
    let (status, corpo) = mexer(&a, "t-operador", "acao=juntar");
    assert_eq!(status, 200, "{corpo}");
    esperar_saldos(&a, &[Some(10), Some(0)]);
}

#[test]
fn c4_repor_leva_a_cota_ao_minimo_sem_mudar_o_total() {
    let a = um_no(500);
    dividido(&a);
    // Sem chave, a retirada começa pela cota 0.
    let (status, corpo) = retirar(&a, 4, None);
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(saldos(&a), [Some(1), Some(5)]);
    let (status, corpo) = mexer(&a, "t-operador", "acao=repor&minimo=3");
    assert_eq!(status, 200, "{corpo}");
    esperar_saldos(&a, &[Some(3), Some(3)]);
    assert_eq!(ler_cotas(&a)["total"], un(6));
}

#[test]
fn c5_debito_maior_que_a_cota_0_e_aceito_por_outra() {
    let a = um_no(500);
    dividido(&a);
    let (status, corpo) = retirar(&a, 4, None);
    assert_eq!(status, 200, "{corpo}");
    let (status, corpo) = retirar(&a, 3, None);
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(saldos(&a), [Some(1), Some(2)]);
}

#[test]
fn c6_debito_maior_que_cada_cota_e_recusado() {
    let a = um_no(500);
    dividido(&a);
    let (status, corpo) = retirar(&a, 6, None);
    assert_eq!(status, 422, "{corpo}");
    assert_eq!(corpo["regra"], "estoque_nunca_negativo", "{corpo}");
    assert_eq!(saldos(&a), [Some(5), Some(5)]);
}

#[test]
fn c7_repetir_com_a_chave_nao_debita_de_novo() {
    let a = um_no(500);
    dividido(&a);
    let (status, corpo) = retirar(&a, 4, None);
    assert_eq!(status, 200, "{corpo}");
    let (status, primeira) = retirar(&a, 3, Some("retirada-1"));
    assert_eq!(status, 200, "{primeira}");
    assert_eq!(saldos(&a), [Some(1), Some(2)], "a cota 1 aceitou");
    let (status, segunda) = retirar(&a, 3, Some("retirada-1"));
    assert_eq!(status, 200, "{segunda}");
    assert_eq!(segunda["id"], primeira["id"]);
    assert_eq!(saldos(&a), [Some(1), Some(2)]);
}

#[test]
fn c8_sem_divisao_a_escrita_muda_so_a_entidade() {
    let a = um_no(500);
    abastecer(&a, 10);
    for k in 0..4 {
        let (status, corpo) = retirar(&a, 1, Some(&format!("r{k}")));
        assert_eq!(status, 200, "{corpo}");
    }
    assert_eq!(saldos(&a), [Some(6), None]);
}

#[test]
fn c9_relacao_sem_cotas_e_400() {
    let a = um_no(500);
    let (status, corpo) = a.cliente().pedir(
        "POST",
        &format!("/cotas?entidade={PRODUTO}&relacao=vendas&acao=dividir"),
        Some("t-operador"),
        None,
    );
    assert_eq!(status, 400, "{corpo}");
}

#[test]
fn c10_cota_em_outro_no_e_409() {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    let (da_entidade, da_outra) = (particao(&nomes()[0]), particao(&nomes()[1]));
    let mapa: [(&str, &str, &[&str]); 2] = [
        ("a", &ea, &[da_entidade.as_str()]),
        ("b", &eb, &[da_outra.as_str()]),
    ];
    let a = no_com(
        "a",
        &dominio(),
        &[("loja", 2)],
        &mapa,
        &[],
        com_operador(500),
    );
    let _b = no_com(
        "b",
        &dominio(),
        &[("loja", 2)],
        &mapa,
        &[],
        com_operador(500),
    );
    abastecer(&a, 10);
    let (status, corpo) = mexer(&a, "t-operador", "acao=dividir");
    assert_eq!(status, 409, "{corpo}");
    thread::sleep(Duration::from_millis(300));
    assert_eq!(valor(&a, PRODUTO, "estoque"), un(10));
}

#[test]
fn c11_levado_ao_no_dono() {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    let mapa: [(&str, &str, &[&str]); 2] = [("a", &ea, &["loja/p0", "loja/p1"]), ("b", &eb, &[])];
    let a = no_com(
        "a",
        &dominio(),
        &[("loja", 2)],
        &mapa,
        &[],
        com_operador(500),
    );
    let b = no_com(
        "b",
        &dominio(),
        &[("loja", 2)],
        &mapa,
        &[],
        com_operador(500),
    );
    abastecer(&b, 10);
    let (status, corpo) = mexer(&b, "t-operador", "acao=dividir");
    assert_eq!(status, 200, "{corpo}");
    esperar_saldos(&a, &[Some(5), Some(5)]);
}

#[test]
fn c12_acima_do_limiar_e_quente() {
    let a = um_no(5);
    abastecer(&a, 100);
    for _ in 0..12 {
        abastecer(&a, 1);
    }
    esperar("o produto quente", || {
        quentes(&a)
            .iter()
            .any(|q| q["entidade"] == PRODUTO && q["relacao"] == "estoque")
    });
    let q = quentes(&a);
    assert!(
        q[0]["escritas_por_segundo"].as_f64().unwrap() >= 5.0,
        "{q:?}"
    );
}

/// Nenhuma leitura do `/saude` em 2,5 s lista o produto.
fn nunca_quente(no: &Ambiente) {
    let fim = Instant::now() + Duration::from_millis(2_500);
    while Instant::now() < fim {
        let q = quentes(no);
        assert!(q.iter().all(|q| q["entidade"] != PRODUTO), "{q:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn c13_abaixo_do_limiar_nao_e_quente() {
    let a = um_no(5);
    abastecer(&a, 1);
    abastecer(&a, 1);
    nunca_quente(&a);
}

#[test]
fn c14_relacao_sem_cotas_nunca_e_quente() {
    let a = um_no(5);
    for _ in 0..12 {
        let (status, corpo) = escrever(&a, "t-estoque", &escrita("venda", 1, None));
        assert_eq!(status, 200, "{corpo}");
    }
    nunca_quente(&a);
}
