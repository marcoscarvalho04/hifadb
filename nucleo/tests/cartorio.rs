//! Spec 15-acordos-entre-fontes, critérios C1 a C12, com o domínio da compra.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use nucleo::{Acontecimento, Cartorio, Dominio, Ecossistema, Opcoes, Valor};
use serde_json::{Value, json};

const ACORDO: &str = "acordo:compra:1";
const CARTAO: &str = "cartao:4411";
const RESERVA: &str = "reserva:1@cartao:4411";
const PEDIDO: &str = "pedido:1";

fn dominio(cartorio_pode_cancelar: bool) -> Value {
    let caminho =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformidade/dominios/compra.json");
    let mut d: Value = serde_json::from_str(&fs::read_to_string(caminho).unwrap()).unwrap();
    if cartorio_pode_cancelar {
        let tipos = d["tipos"].as_array_mut().unwrap();
        let cancelamento = tipos
            .iter_mut()
            .find(|t| t["nome"] == "cancelamento")
            .unwrap();
        cancelamento["permissao"]["autores"]
            .as_array_mut()
            .unwrap()
            .push(json!("fonte:cartorio"));
    }
    d["acordos"] = json!({"compra": {
        "passos": [
            {"nome": "reserva", "tipo": "reserva", "objeto": "reserva", "desfeito_por": ["expiracao"]},
            {"nome": "pedido", "tipo": "pedido_criado", "objeto": "pedido"},
            {"nome": "captura", "tipo": "captura", "objeto": "reserva"}
        ],
        "ao_desfazer": [{"tipo": "cancelamento", "papeis": {"pedido": "pedido.pedido"},
                         "dados": {"vigente": {"t": "booleano", "v": false}}, "proposito": "desfazer_compra"}]
    }});
    d
}

struct Mundo {
    diretorio: PathBuf,
    agora: Rc<Cell<i64>>,
    cartorio_pode_cancelar: bool,
    eco: Ecossistema,
    cartorio: Cartorio,
}

fn abrir(diretorio: &Path, agora: &Rc<Cell<i64>>, cartorio_pode_cancelar: bool) -> Ecossistema {
    let dominio = Dominio::de_json(&dominio(cartorio_pode_cancelar).to_string()).unwrap();
    let particoes = BTreeMap::from([
        ("banco".to_string(), 2),
        ("marketplace".to_string(), 1),
        ("cartorio".to_string(), 1),
    ]);
    let agora = Rc::clone(agora);
    let relogio = Box::new(move || {
        agora.set(agora.get() + 1);
        agora.get()
    });
    Ecossistema::abrir(diretorio, dominio, particoes, relogio, Opcoes::default()).unwrap()
}

impl Mundo {
    fn novo(cartorio_pode_cancelar: bool) -> Mundo {
        static N: AtomicU32 = AtomicU32::new(0);
        let diretorio = std::env::temp_dir().join(format!(
            "nucleo-spec15-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&diretorio);
        let agora = Rc::new(Cell::new(0));
        let eco = abrir(&diretorio, &agora, cartorio_pode_cancelar);
        let cartorio = Cartorio::abrir(&eco).unwrap();
        let mut mundo = Mundo {
            diretorio,
            agora,
            cartorio_pode_cancelar,
            eco,
            cartorio,
        };
        assert!(mundo.escrever(json!({"tipo": "emissao", "papeis": {"cartao": CARTAO},
            "dados": {"limite": brl(5000)}, "autor": "sistema:emissor", "proposito": "emitir_cartao"})));
        mundo
    }

    fn reabrir(&mut self) {
        self.eco = abrir(&self.diretorio, &self.agora, self.cartorio_pode_cancelar);
        self.cartorio = Cartorio::abrir(&self.eco).unwrap();
    }

    fn escrever(&mut self, a: Value) -> bool {
        let a: Acontecimento = serde_json::from_value(a).unwrap();
        self.eco.escrever(&a).unwrap().aceita()
    }

    fn processar(&mut self) -> u64 {
        self.cartorio
            .processar_pendentes(&mut self.eco, usize::MAX)
            .unwrap()
    }

    fn situacao(&self) -> Option<Valor> {
        self.eco.ler(ACORDO, "situacao_do_acordo")
    }

    fn expirar(&mut self) {
        self.agora.set(self.agora.get() + 10_000);
        self.eco.processar_prazos().unwrap();
    }

    fn entradas(&self) -> Vec<nucleo::Entrada> {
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

fn brl(reais: i64) -> Value {
    json!({"t": "quantia", "q": reais * 100, "u": "BRL"})
}

fn texto(v: &str) -> Option<Valor> {
    Some(Valor::Texto { v: v.into() })
}

fn reserva(valor: i64) -> Value {
    json!({"tipo": "reserva", "papeis": {"cartao": CARTAO, "reserva": RESERVA, "a_favor_de": "fonte:marketplace"},
           "dados": {"valor": brl(valor), "prazo": {"t": "quantia", "q": 1000, "u": "ms"}},
           "autor": "sistema:autorizador", "proposito": "autorizar_pagamento", "chave": "compra:1/reserva"})
}

fn pedido() -> Value {
    json!({"tipo": "pedido_criado",
           "papeis": {"pedido": PEDIDO, "comprador": "pessoa:Maria", "loja": "loja:1", "reserva": RESERVA},
           "dados": {"vigente": {"t": "booleano", "v": true}},
           "autor": "sistema:checkout", "proposito": "concluir_compra", "chave": "compra:1/pedido"})
}

fn captura() -> Value {
    json!({"tipo": "captura", "papeis": {"cartao": CARTAO, "reserva": RESERVA}, "dados": {"valor": brl(1800)},
           "autor": "sistema:autorizador", "proposito": "capturar_pagamento", "chave": "compra:1/captura"})
}

#[test]
fn c1_passo_de_tipo_desconhecido_falha() {
    let mut d = dominio(true);
    d["acordos"]["compra"]["passos"][0]["tipo"] = json!("nao_existe");
    assert!(
        Dominio::de_json(&d.to_string())
            .unwrap_err()
            .contains("desconhecido")
    );
}

#[test]
fn c2_passo_testemunhado_deixa_em_andamento() {
    let mut m = Mundo::novo(true);
    assert!(m.escrever(reserva(1800)));
    m.processar();
    assert_eq!(m.situacao(), texto("em_andamento"));
    assert!(
        m.cartorio
            .acordo(ACORDO)
            .unwrap()
            .passos
            .contains_key("reserva")
    );
}

#[test]
fn c3_todos_os_passos_confirmam() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.escrever(pedido());
    assert!(m.escrever(captura()));
    m.processar();
    assert_eq!(m.situacao(), texto("confirmado"));
}

#[test]
fn c4_recusa_testemunhada_desfaz() {
    let mut m = Mundo::novo(true);
    assert!(!m.escrever(reserva(9000)), "acima do limite");
    m.cartorio
        .testemunhar_recusa(&mut m.eco, "compra:1/reserva")
        .unwrap();
    assert_eq!(m.situacao(), texto("desfeito"));
}

#[test]
fn c5_expiracao_da_reserva_desfaz() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.processar();
    m.expirar();
    m.processar();
    assert_eq!(m.situacao(), texto("desfeito"));
}

#[test]
fn c6_passo_depois_de_desfeito_diverge() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.expirar();
    m.processar();
    assert_eq!(m.situacao(), texto("desfeito"));
    assert!(m.escrever(pedido()));
    m.processar();
    assert_eq!(m.situacao(), texto("divergente"));
}

/// O pedido foi aceito antes da expiração, mas o cartório só o lê depois dela: entre nós, o passo de outra máquina chega
/// atrasado. Ele não diverge: o acordo continua desfeito, e o pedido é compensado.
#[test]
fn c6_passo_anterior_lido_depois_de_desfeito_e_compensado() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    let antes_da_expiracao = m.agora.get();
    m.expirar();
    m.processar();
    assert_eq!(m.situacao(), texto("desfeito"));
    // O relógio do outro nó: o pedido tem instante anterior ao da expiração.
    let depois = m.agora.get();
    m.agora.set(antes_da_expiracao);
    assert!(m.escrever(pedido()));
    m.agora.set(depois);
    m.processar();
    assert_eq!(m.situacao(), texto("desfeito"));
    assert_eq!(
        m.eco.ler(PEDIDO, "pedido_vigente"),
        Some(Valor::Booleano { v: false })
    );
}

#[test]
fn c7_cartorio_so_escreve_no_que_e_seu_ou_pede_ao_dono() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.escrever(pedido());
    m.expirar();
    m.processar();
    let do_cartorio: Vec<_> = m
        .entradas()
        .into_iter()
        .filter(|e| e.autor.contains("cartorio"))
        .collect();
    assert!(do_cartorio.iter().any(|e| e.fonte == "cartorio"));
    assert!(do_cartorio.iter().any(|e| e.tipo == "cancelamento"));
    for e in do_cartorio {
        let proprio = e.fonte == "cartorio" && e.autor == "sistema:cartorio";
        let pedido_ao_dono = e.autor == "fonte:cartorio" && e.tipo == "cancelamento";
        assert!(
            proprio || pedido_ao_dono,
            "{} de {} por {}",
            e.tipo,
            e.fonte,
            e.autor
        );
    }
}

#[test]
fn c8_reprocessar_nao_grava_situacao_repetida() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.escrever(pedido());
    m.expirar();
    m.processar();
    let testemunhos = |m: &Mundo| {
        m.entradas()
            .iter()
            .filter(|e| e.tipo == "testemunho")
            .count()
    };
    let antes = testemunhos(&m);
    fs::remove_file(m.diretorio.join("leitores/cartorio.json")).unwrap();
    m.reabrir();
    m.processar();
    assert_eq!(testemunhos(&m), antes);
}

#[test]
fn c9_em_andamento_ha_mais_de() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.agora.set(m.agora.get() + 5000);
    m.escrever(
        json!({"tipo": "emissao", "papeis": {"cartao": "cartao:9999"},
        "dados": {"limite": brl(10)}, "autor": "sistema:emissor", "proposito": "emitir_cartao"}),
    );
    m.processar();
    assert_eq!(
        m.cartorio.em_andamento_ha_mais_de(1000),
        vec![ACORDO.to_string()]
    );
    assert!(m.cartorio.em_andamento_ha_mais_de(10_000).is_empty());
}

#[test]
fn c10_desfeito_pede_o_cancelamento_do_pedido() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.escrever(pedido());
    m.processar();
    m.expirar();
    m.processar();
    assert_eq!(
        m.eco.ler(PEDIDO, "pedido_vigente"),
        Some(Valor::Booleano { v: false })
    );
    let cancelamento = m.eco.por_que(PEDIDO, "pedido_vigente").unwrap().unwrap();
    assert_eq!(
        (cancelamento.tipo.as_str(), cancelamento.autor.as_str()),
        ("cancelamento", "fonte:cartorio")
    );
}

#[test]
fn c11_retoma_depois_de_reabrir() {
    let mut m = Mundo::novo(true);
    m.escrever(reserva(1800));
    m.escrever(pedido());
    m.processar();
    m.reabrir();
    assert_eq!(m.cartorio.acordo(ACORDO).unwrap().passos.len(), 2);
    // Pendente só o que o próprio cartório gravou depois de ler: o testemunho da situação.
    let pendentes = m.cartorio.atraso(&m.eco);
    assert!(pendentes < m.entradas().len() as u64);
    m.escrever(captura());
    assert_eq!(
        m.processar(),
        pendentes + 1,
        "lê do ponto gravado, não do início"
    );
    assert_eq!(m.situacao(), texto("confirmado"));
}

#[test]
fn c12_compensacao_nao_permitida_e_recusada_pelo_dono() {
    let mut m = Mundo::novo(false);
    m.escrever(reserva(1800));
    m.escrever(pedido());
    m.processar();
    m.expirar();
    m.processar();
    assert_eq!(
        m.eco.ler(PEDIDO, "pedido_vigente"),
        Some(Valor::Booleano { v: true })
    );
    assert_eq!(m.situacao(), texto("desfeito"));
}

#[test]
fn c9_inicio_e_o_do_passo_mais_antigo_mesmo_lido_depois() {
    let mut m = Mundo::novo(true);
    // O pedido (marketplace) é lido primeiro, num lote de uma entrada por partição; a reserva é mais antiga.
    m.escrever(reserva(1800));
    m.agora.set(m.agora.get() + 5000);
    m.escrever(pedido());
    m.cartorio.processar_pendentes(&mut m.eco, 1).unwrap();
    m.processar();
    let reserva = m.cartorio.acordo(ACORDO).unwrap().passos["reserva"].instante;
    assert_eq!(m.cartorio.acordo(ACORDO).unwrap().inicio, reserva);
}
