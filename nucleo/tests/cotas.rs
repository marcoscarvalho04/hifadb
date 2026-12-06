//! Spec 16-cotas, critérios C1 a C15.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use nucleo::{
    Acontecimento, Decisao, Dominio, Ecossistema, Encaminhador, Opcoes, Valor, cotas,
    indice_da_particao,
};
use serde_json::{Value, json};

const FONE: &str = "produto:fone";
const PARTICOES: u32 = 4;

fn un(q: i64) -> Value {
    json!({"t": "quantia", "q": q, "u": "un"})
}

fn dominio() -> Value {
    let permissao = |autor: &str, proposito: &str| json!({"texto": "Teste.", "autores": [autor], "proposito": proposito});
    json!({
        "relacoes": [{"nome": "estoque", "significado": "Unidades disponíveis", "tipo": {"quantia": "un"},
                      "dona": "loja", "cotas": 4,
                      "invariantes": [{"nome": "estoque_nunca_negativo", "texto": "Estoque não fica negativo.",
                                       "comparacao": ">=", "limite": un(0)}]}],
        "tipos": [
            {"nome": "abastecimento", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
             "permissao": permissao("sistema:estoque", "abastecer"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "+=", "campo": "quantidade"}]},
            {"nome": "venda", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
             "permissao": permissao("sistema:checkout", "vender"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "-=", "campo": "quantidade"}]}
        ]
    })
}

struct Loja {
    diretorio: PathBuf,
    eco: Ecossistema,
}

impl Loja {
    fn nova() -> Loja {
        static N: AtomicU32 = AtomicU32::new(0);
        let diretorio = std::env::temp_dir().join(format!(
            "nucleo-spec16-{}-{}",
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
        let particoes = BTreeMap::from([("loja".to_string(), PARTICOES)]);
        let eco =
            Ecossistema::abrir(&diretorio, dominio, particoes, relogio, Opcoes::default()).unwrap();
        Loja { diretorio, eco }
    }

    /// Uma loja com `q` unidades divididas em cotas, já encaminhadas.
    fn dividida(q: i64) -> Loja {
        let mut loja = Loja::nova();
        loja.abastecer(FONE, q);
        cotas::dividir(&mut loja.eco, FONE, "estoque").unwrap();
        loja.encaminhar();
        loja
    }

    fn abastecer(&mut self, produto: &str, q: i64) {
        assert!(
            self.eco
                .escrever(&evento("abastecimento", produto, q, None))
                .unwrap()
                .aceita()
        );
    }

    fn encaminhar(&mut self) {
        let mut e = Encaminhador::abrir(&self.eco).unwrap();
        e.processar_pendentes(&mut self.eco, usize::MAX).unwrap();
    }

    fn nomes(&self) -> Vec<String> {
        cotas::nomes(&self.eco, FONE, "estoque").unwrap()
    }

    fn saldos(&self) -> Vec<i64> {
        self.nomes()
            .iter()
            .map(|c| match self.eco.ler(c, "estoque") {
                Some(Valor::Quantia { q, .. }) => q,
                _ => 0,
            })
            .collect()
    }

    fn total(&self) -> i64 {
        match cotas::total(&self.eco, FONE, "estoque").unwrap() {
            Some(Valor::Quantia { q, .. }) => q,
            outro => panic!("{outro:?}"),
        }
    }
}

impl Drop for Loja {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.diretorio);
    }
}

fn evento(tipo: &str, produto: &str, q: i64, chave: Option<&str>) -> Acontecimento {
    let (autor, proposito) = if tipo == "venda" {
        ("sistema:checkout", "vender")
    } else {
        ("sistema:estoque", "abastecer")
    };
    serde_json::from_value(
        json!({"tipo": tipo, "papeis": {"produto": produto}, "dados": {"quantidade": un(q)},
        "autor": autor, "proposito": proposito, "chave": chave}),
    )
    .unwrap()
}

fn carregar(d: Value) -> Result<Dominio, String> {
    Dominio::de_json(&d.to_string())
}

#[test]
fn c1_cotas_so_em_quantia_com_invariante_maior_ou_igual_a_zero() {
    let mut d = dominio();
    d["relacoes"][0]["invariantes"][0]["comparacao"] = json!("<=");
    assert!(carregar(d).unwrap_err().contains("cotas"));
    let mut d = dominio();
    d["relacoes"][0]["invariantes"][0]["limite"] = un(5);
    assert!(carregar(d).unwrap_err().contains("cotas"));
    let mut d = dominio();
    d["relacoes"][0]["tipo"] = json!("texto");
    d["relacoes"][0]["invariantes"] = json!([]);
    d["tipos"] = json!([]);
    assert!(carregar(d).unwrap_err().contains("cotas"));
}

#[test]
fn c2_repasse_e_recebimento_ligados_por_pedido() {
    let d = carregar(dominio()).unwrap();
    let repasse = &d.tipos["repasse_de_estoque"];
    assert!(d.tipos.contains_key("recebimento_de_estoque"));
    assert_eq!(repasse.pedidos[0].tipo, "recebimento_de_estoque");
}

#[test]
fn c3_cotas_em_particoes_diferentes_e_a_primeira_e_a_entidade() {
    let loja = Loja::nova();
    let nomes = loja.nomes();
    assert_eq!(nomes.len(), 4);
    assert_eq!(nomes[0], FONE);
    let mut particoes: Vec<u32> = nomes
        .iter()
        .map(|c| indice_da_particao(c, PARTICOES))
        .collect();
    particoes.sort();
    particoes.dedup();
    assert_eq!(particoes.len(), 4);
}

#[test]
fn c4_sem_divisao_total_e_ler() {
    let mut loja = Loja::nova();
    loja.abastecer(FONE, 10);
    assert_eq!(
        cotas::total(&loja.eco, FONE, "estoque").unwrap(),
        loja.eco.ler(FONE, "estoque")
    );
}

#[test]
fn c5_dividir_preserva_o_total() {
    let loja = Loja::dividida(10_003);
    assert_eq!(loja.total(), 10_003);
}

#[test]
fn c6_cotas_quase_iguais() {
    let loja = Loja::dividida(10_003);
    let s = loja.saldos();
    assert!(
        s.iter().max().unwrap() - s.iter().min().unwrap() <= 3,
        "{s:?}"
    );
}

#[test]
fn c7_no_meio_do_repasse_o_total_nunca_e_maior() {
    let mut loja = Loja::nova();
    loja.abastecer(FONE, 10_003);
    cotas::dividir(&mut loja.eco, FONE, "estoque").unwrap();
    assert!(loja.total() <= 10_003);
    assert_eq!(loja.total(), 10_003 - 3 * 2_500);
}

#[test]
fn c8_escrita_com_saldo_muda_so_a_cota_tentada() {
    let mut loja = Loja::dividida(10_003);
    let antes = loja.saldos();
    assert!(
        cotas::escrever(
            &mut loja.eco,
            &evento("venda", FONE, 1, None),
            "produto",
            "estoque"
        )
        .unwrap()
        .aceita()
    );
    let depois = loja.saldos();
    assert_eq!(depois[0], antes[0] - 1);
    assert_eq!(depois[1..], antes[1..]);
}

#[test]
fn c9_cota_esgotada_passa_para_outra() {
    let mut loja = Loja::dividida(10_003);
    let na_primeira = loja.saldos()[0];
    assert!(
        loja.eco
            .escrever(&evento("venda", FONE, na_primeira, None))
            .unwrap()
            .aceita()
    );
    assert!(
        cotas::escrever(
            &mut loja.eco,
            &evento("venda", FONE, 1, None),
            "produto",
            "estoque"
        )
        .unwrap()
        .aceita()
    );
    assert_eq!(loja.saldos()[0], 0);
    assert_eq!(loja.total(), 10_003 - na_primeira - 1);
}

#[test]
fn c10_sem_cota_suficiente_volta_a_recusa_do_invariante() {
    let mut loja = Loja::dividida(10_003);
    let antes = loja.saldos();
    let decisao = cotas::escrever(
        &mut loja.eco,
        &evento("venda", FONE, 3_000, None),
        "produto",
        "estoque",
    )
    .unwrap();
    let Decisao::Recusada(recusa) = decisao else {
        panic!("aceita")
    };
    assert_eq!(recusa.regra, "estoque_nunca_negativo");
    assert_eq!(loja.saldos(), antes);
    assert!(loja.saldos().iter().all(|q| *q >= 0));
}

#[test]
fn c11_repasse_maior_que_o_saldo_e_recusado_e_nada_chega() {
    let mut loja = Loja::dividida(10_003);
    let nomes = loja.nomes();
    let antes = loja.saldos();
    let repasse: Acontecimento = serde_json::from_value(json!({"tipo": "repasse_de_estoque",
        "papeis": {"de": nomes[1], "para": nomes[2]}, "dados": {"quantidade": un(antes[1] + 1)},
        "autor": "sistema:cotas", "proposito": "repassar_cota"}))
    .unwrap();
    assert!(!loja.eco.escrever(&repasse).unwrap().aceita());
    loja.encaminhar();
    assert_eq!(loja.saldos(), antes);
}

#[test]
fn c12_repor_tira_da_mais_cheia_e_preserva_o_total() {
    let mut loja = Loja::dividida(10_003);
    let nomes = loja.nomes();
    let na_segunda = loja.saldos()[1];
    assert!(
        loja.eco
            .escrever(&evento("venda", &nomes[1], na_segunda, None))
            .unwrap()
            .aceita()
    );
    let total = loja.total();
    let antes = loja.saldos();
    let cheia = (0..4).max_by_key(|&k| antes[k]).unwrap();
    cotas::repor(&mut loja.eco, FONE, "estoque", 1_000).unwrap();
    loja.encaminhar();
    let depois = loja.saldos();
    assert_eq!(depois[1], 1_000);
    assert_eq!(depois[cheia], antes[cheia] - 1_000);
    assert_eq!(loja.total(), total);
}

#[test]
fn c13_juntar_devolve_tudo_a_entidade() {
    let mut loja = Loja::dividida(10_003);
    cotas::juntar(&mut loja.eco, FONE, "estoque").unwrap();
    loja.encaminhar();
    assert_eq!(loja.saldos(), vec![10_003, 0, 0, 0]);
}

#[test]
fn c14_lote_distribuido_sincroniza_uma_vez_por_particao() {
    let mut loja = Loja::dividida(10_000);
    let nomes = loja.nomes();
    let antes: Vec<u64> = (0..PARTICOES)
        .map(|i| loja.eco.particao("loja", i).sincronizacoes())
        .collect();
    let lote: Vec<Acontecimento> = (0..4_000)
        .map(|i| evento("venda", &nomes[i % 4], 1, None))
        .collect();
    assert!(
        loja.eco
            .escrever_lote(&lote)
            .unwrap()
            .iter()
            .all(Decisao::aceita)
    );
    for i in 0..PARTICOES {
        assert_eq!(
            loja.eco.particao("loja", i).sincronizacoes() - antes[i as usize],
            1,
            "partição {i}"
        );
    }
    assert_eq!(loja.total(), 6_000);
}

#[test]
fn c15_mesma_chave_nao_debita_outra_cota() {
    let mut loja = Loja::dividida(10_003);
    let venda = evento("venda", FONE, 1, Some("venda-1"));
    let primeira = cotas::escrever(&mut loja.eco, &venda, "produto", "estoque").unwrap();
    let segunda = cotas::escrever(&mut loja.eco, &venda, "produto", "estoque").unwrap();
    assert!(primeira.aceita());
    assert_eq!(primeira, segunda);
    assert_eq!(loja.total(), 10_002);
}
