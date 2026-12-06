//! Spec 14-compromisso-interno, critérios C1 a C12.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use nucleo::{
    Acontecimento, Dominio, Ecossistema, Encaminhador, Opcoes, Valor, indice_da_particao,
};
use serde_json::{Value, json};

const PARTICOES_DA_LOJA: u32 = 4;

fn un(q: i64) -> Value {
    json!({"t": "quantia", "q": q, "u": "un"})
}

fn permissao(autor: &str, proposito: &str) -> Value {
    json!({"texto": "Declarada no teste.", "autores": [autor], "proposito": proposito})
}

/// Loja com estoque por produto e pedidos por pedido, em partições diferentes; pagamentos noutra fonte.
fn dominio() -> Value {
    json!({
        "relacoes": [
            {"nome": "estoque", "significado": "Unidades disponíveis", "tipo": {"quantia": "un"}, "dona": "loja",
             "invariantes": [{"nome": "estoque_nunca_negativo", "texto": "Estoque não fica negativo.",
                              "comparacao": ">=", "limite": un(0)}]},
            {"nome": "recusado_por", "significado": "Regra que recusou o pedido", "tipo": "texto", "dona": "loja"},
            {"nome": "confirmado_por", "significado": "Reserva que confirmou o pedido", "tipo": "texto", "dona": "loja"},
            {"nome": "saldo", "significado": "Saldo da conta", "tipo": {"quantia": "un"}, "dona": "pagamentos"}
        ],
        "tipos": [
            {"nome": "abastecimento", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
             "permissao": permissao("sistema:estoque", "abastecer"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "+=", "campo": "quantidade"}]},
            {"nome": "pedido_feito", "fonte": "loja", "papeis": ["pedido", "produto", "comprador"], "ancora": "pedido",
             "permissao": permissao("sistema:checkout", "vender"),
             "pedidos": [
                 {"tipo": "reserva_de_estoque", "papeis": {"produto": "produto", "pedido": "pedido"},
                  "dados": {"quantidade": "quantidade", "prazo": "prazo"}, "proposito": "reservar_estoque",
                  "ao_recusar": "pedido_sem_estoque", "ao_aceitar": "pedido_confirmado"},
                 {"tipo": "debito", "papeis": {"conta": "comprador", "pedido": "pedido"},
                  "dados": {"valor": "preco"}, "proposito": "cobrar"}
             ]},
            {"nome": "reserva_de_estoque", "fonte": "loja", "papeis": ["produto", "pedido"], "ancora": "produto",
             "permissao": permissao("fonte:loja", "reservar_estoque"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "-=", "campo": "quantidade"}],
             "prazo_campo": "prazo", "ao_vencer": "devolucao_de_estoque"},
            {"nome": "devolucao_de_estoque", "fonte": "loja", "papeis": ["produto", "pedido"], "ancora": "produto",
             "permissao": permissao("fonte:loja", "vencimento_de_prazo"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "+=", "campo": "quantidade"}]},
            {"nome": "pedido_sem_estoque", "fonte": "loja", "papeis": ["pedido"], "ancora": "pedido",
             "permissao": permissao("fonte:loja", "responder_pedido"),
             "efeitos": [{"papel": "pedido", "relacao": "recusado_por", "operacao": "=", "campo": "regra"}]},
            {"nome": "pedido_confirmado", "fonte": "loja", "papeis": ["pedido"], "ancora": "pedido",
             "permissao": permissao("fonte:loja", "responder_pedido"),
             "efeitos": [{"papel": "pedido", "relacao": "confirmado_por", "operacao": "=", "campo": "aceito"}]},
            {"nome": "deposito", "fonte": "pagamentos", "papeis": ["conta"], "ancora": "conta",
             "permissao": permissao("sistema:banco", "depositar"),
             "efeitos": [{"papel": "conta", "relacao": "saldo", "operacao": "+=", "campo": "valor"}]},
            {"nome": "debito", "fonte": "pagamentos", "papeis": ["conta", "pedido"], "ancora": "conta",
             "permissao": permissao("fonte:loja", "cobrar"),
             "efeitos": [{"papel": "conta", "relacao": "saldo", "operacao": "-=", "campo": "valor"}]}
        ]
    })
}

struct Loja {
    diretorio: PathBuf,
    agora: Rc<Cell<i64>>,
    eco: Ecossistema,
}

impl Loja {
    fn nova() -> Loja {
        static N: AtomicU32 = AtomicU32::new(0);
        let diretorio = std::env::temp_dir().join(format!(
            "nucleo-spec14-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&diretorio);
        let agora = Rc::new(Cell::new(0));
        let eco = abrir(&diretorio, &agora);
        Loja {
            diretorio,
            agora,
            eco,
        }
    }

    fn reabrir(&mut self) {
        self.eco = abrir(&self.diretorio, &self.agora);
    }

    fn escrever(&mut self, a: Value) -> bool {
        let a: Acontecimento = serde_json::from_value(a).unwrap();
        self.eco.escrever(&a).unwrap().aceita()
    }

    fn ler(&self, entidade: &str, relacao: &str) -> Option<Valor> {
        self.eco.ler(entidade, relacao)
    }
}

impl Drop for Loja {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.diretorio);
    }
}

fn abrir(diretorio: &std::path::Path, agora: &Rc<Cell<i64>>) -> Ecossistema {
    let dominio = Dominio::de_json(&dominio().to_string()).unwrap();
    let particoes = BTreeMap::from([
        ("loja".to_string(), PARTICOES_DA_LOJA),
        ("pagamentos".to_string(), 1),
    ]);
    let agora = Rc::clone(agora);
    let relogio = Box::new(move || {
        agora.set(agora.get() + 1);
        agora.get()
    });
    Ecossistema::abrir(diretorio, dominio, particoes, relogio, Opcoes::default()).unwrap()
}

const PEDIDO: &str = "pedido:1";

/// Um produto noutra partição que a do pedido: o caso que o compromisso interno existe para resolver.
fn produto() -> String {
    let do_pedido = indice_da_particao(PEDIDO, PARTICOES_DA_LOJA);
    (0..)
        .map(|i| format!("produto:{i}"))
        .find(|p| indice_da_particao(p, PARTICOES_DA_LOJA) != do_pedido)
        .unwrap()
}

fn abastecer(loja: &mut Loja, produto: &str, q: i64) {
    assert!(loja.escrever(
        json!({"tipo": "abastecimento", "papeis": {"produto": produto},
        "dados": {"quantidade": un(q)}, "autor": "sistema:estoque", "proposito": "abastecer"})
    ));
}

fn pedido_feito(pedido: &str, produto: &str, q: i64) -> Value {
    json!({"tipo": "pedido_feito", "papeis": {"pedido": pedido, "produto": produto, "comprador": "conta:Maria"},
           "dados": {"quantidade": un(q), "prazo": {"t": "quantia", "q": 1000, "u": "ms"}, "preco": un(50)},
           "autor": "sistema:checkout", "proposito": "vender"})
}

fn encaminhar(loja: &mut Loja) -> u64 {
    let mut e = Encaminhador::abrir(&loja.eco).unwrap();
    e.processar_pendentes(&mut loja.eco, usize::MAX).unwrap()
}

#[test]
fn c1_pedido_a_tipo_desconhecido_falha() {
    let mut d = dominio();
    d["tipos"][1]["pedidos"][0]["tipo"] = json!("nao_existe");
    assert!(
        Dominio::de_json(&d.to_string())
            .unwrap_err()
            .contains("desconhecido")
    );
}

#[test]
fn c2_papel_inexistente_na_origem_falha() {
    let mut d = dominio();
    d["tipos"][1]["pedidos"][0]["papeis"]["produto"] = json!("fantasma");
    assert!(
        Dominio::de_json(&d.to_string())
            .unwrap_err()
            .contains("inexistente")
    );
}

#[test]
fn c3_pedido_aceito_muda_o_estado_do_dono() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 5);
    assert!(loja.escrever(pedido_feito(PEDIDO, &produto, 2)));
    encaminhar(&mut loja);
    assert_eq!(loja.ler(&produto, "estoque"), Some(Valor::quantia(3, "un")));
}

#[test]
fn c4_quem_pede_e_aceito_antes_do_encaminhamento() {
    let mut loja = Loja::nova();
    let produto = produto();
    assert!(
        loja.escrever(pedido_feito(PEDIDO, &produto, 2)),
        "sem estoque nenhum, o pedido ainda é aceito"
    );
    assert_eq!(loja.ler(&produto, "estoque"), None);
}

#[test]
fn c5_autor_proposito_e_origem_do_pedido_entregue() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 5);
    loja.escrever(pedido_feito(PEDIDO, &produto, 2));
    let origem = loja
        .eco
        .particao_de("loja", PEDIDO)
        .ultima()
        .unwrap()
        .id
        .clone();
    encaminhar(&mut loja);
    let reserva = loja.eco.por_que(&produto, "estoque").unwrap().unwrap();
    assert_eq!(reserva.tipo, "reserva_de_estoque");
    assert_eq!(
        (reserva.autor.as_str(), reserva.proposito.as_str()),
        ("fonte:loja", "reservar_estoque")
    );
    assert_eq!(reserva.dados["origem"], Valor::Texto { v: origem });
}

#[test]
fn c6_reprocessar_nao_tem_segundo_efeito() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 5);
    loja.escrever(pedido_feito(PEDIDO, &produto, 2));
    encaminhar(&mut loja);
    // Queda antes de gravar a posição: o ecossistema reabre do disco e o encaminhador recomeça do início.
    fs::remove_file(loja.diretorio.join("leitores/encaminhador.json")).unwrap();
    loja.reabrir();
    encaminhar(&mut loja);
    assert_eq!(loja.ler(&produto, "estoque"), Some(Valor::quantia(3, "un")));
    assert_eq!(
        loja.ler("conta:Maria", "saldo"),
        Some(Valor::quantia(-50, "un"))
    );
}

#[test]
fn c7_recusa_volta_como_acontecimento_de_quem_pediu() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 1);
    loja.escrever(pedido_feito(PEDIDO, &produto, 2));
    encaminhar(&mut loja);
    assert_eq!(loja.ler(&produto, "estoque"), Some(Valor::quantia(1, "un")));
    assert_eq!(
        loja.ler(PEDIDO, "recusado_por"),
        Some(Valor::Texto {
            v: "estoque_nunca_negativo".into()
        })
    );
    let resposta = loja.eco.por_que(PEDIDO, "recusado_por").unwrap().unwrap();
    assert_eq!(resposta.papeis["produto"], produto);
}

#[test]
fn c8_aceite_volta_quando_declarado() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 5);
    loja.escrever(pedido_feito(PEDIDO, &produto, 2));
    encaminhar(&mut loja);
    let reserva = loja.eco.por_que(&produto, "estoque").unwrap().unwrap();
    assert_eq!(
        loja.ler(PEDIDO, "confirmado_por"),
        Some(Valor::Texto { v: reserva.id })
    );
}

#[test]
fn c9_pedido_com_prazo_expira_e_o_estado_volta() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 5);
    loja.escrever(pedido_feito(PEDIDO, &produto, 2));
    encaminhar(&mut loja);
    assert_eq!(loja.ler(&produto, "estoque"), Some(Valor::quantia(3, "un")));
    loja.agora.set(loja.agora.get() + 2000);
    loja.eco.processar_prazos().unwrap();
    assert_eq!(loja.ler(&produto, "estoque"), Some(Valor::quantia(5, "un")));
}

#[test]
fn c10_pedidos_chegam_na_ordem_da_origem() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 2);
    // Dois pedidos na mesma partição de origem disputando 2 unidades: o primeiro leva as duas.
    let segundo = (2..)
        .map(|i| format!("pedido:{i}"))
        .find(|p| {
            indice_da_particao(p, PARTICOES_DA_LOJA)
                == indice_da_particao(PEDIDO, PARTICOES_DA_LOJA)
        })
        .unwrap();
    loja.escrever(pedido_feito(PEDIDO, &produto, 2));
    loja.escrever(pedido_feito(&segundo, &produto, 1));
    encaminhar(&mut loja);
    assert!(loja.ler(PEDIDO, "confirmado_por").is_some());
    assert!(loja.ler(&segundo, "recusado_por").is_some());
}

#[test]
fn c11_entre_fontes() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 5);
    assert!(loja.escrever(
        json!({"tipo": "deposito", "papeis": {"conta": "conta:Maria"},
        "dados": {"valor": un(100)}, "autor": "sistema:banco", "proposito": "depositar"})
    ));
    loja.escrever(pedido_feito(PEDIDO, &produto, 1));
    encaminhar(&mut loja);
    let debito = loja.eco.por_que("conta:Maria", "saldo").unwrap().unwrap();
    assert_eq!(
        (debito.tipo.as_str(), debito.fonte.as_str()),
        ("debito", "pagamentos")
    );
    assert_eq!(
        loja.ler("conta:Maria", "saldo"),
        Some(Valor::quantia(50, "un"))
    );
}

#[test]
fn c12_retoma_depois_de_reabrir() {
    let mut loja = Loja::nova();
    let produto = produto();
    abastecer(&mut loja, &produto, 5);
    loja.escrever(pedido_feito(PEDIDO, &produto, 1));
    assert_eq!(encaminhar(&mut loja), 2);
    loja.reabrir();
    assert!(loja.diretorio.join("leitores/encaminhador.json").exists());
    // O que vem depois da posição são os próprios pedidos e respostas gravados, que não pedem nada.
    assert_eq!(encaminhar(&mut loja), 0);
    assert_eq!(loja.ler(&produto, "estoque"), Some(Valor::quantia(4, "un")));
    assert_eq!(
        loja.ler("conta:Maria", "saldo"),
        Some(Valor::quantia(-50, "un"))
    );
}

/// Spec 14, C11 no caso que o critério nomeia: o marketplace pede ao banco, no domínio da compra.
#[test]
fn c11_marketplace_pede_reserva_ao_banco() {
    let caminho = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../conformidade/dominios/compra.json");
    let mut d: Value = serde_json::from_str(&fs::read_to_string(caminho).unwrap()).unwrap();
    let tipos = d["tipos"].as_array_mut().unwrap();
    let reserva = tipos.iter_mut().find(|t| t["nome"] == "reserva").unwrap();
    reserva["permissao"]["autores"]
        .as_array_mut()
        .unwrap()
        .push(json!("fonte:marketplace"));
    tipos.push(json!({
        "nome": "compra_feita", "fonte": "marketplace", "papeis": ["pedido", "cartao", "reserva", "a_favor_de"],
        "ancora": "pedido", "permissao": permissao("sistema:checkout", "concluir_compra"),
        "pedidos": [{"tipo": "reserva", "papeis": {"cartao": "cartao", "reserva": "reserva", "a_favor_de": "a_favor_de"},
                     "dados": {"valor": "valor", "prazo": "prazo"}, "proposito": "autorizar_pagamento"}]
    }));
    let dominio = Dominio::de_json(&d.to_string()).unwrap();
    let diretorio =
        std::env::temp_dir().join(format!("nucleo-spec14-compra-{}", std::process::id()));
    let _ = fs::remove_dir_all(&diretorio);
    let particoes = BTreeMap::from([("banco".to_string(), 2), ("marketplace".to_string(), 2)]);
    let mut instante = 0;
    let relogio = Box::new(move || {
        instante += 1;
        instante
    });
    let mut eco =
        Ecossistema::abrir(&diretorio, dominio, particoes, relogio, Opcoes::default()).unwrap();
    let brl = |reais: i64| json!({"t": "quantia", "q": reais * 100, "u": "BRL"});
    let escrever = |eco: &mut Ecossistema, a: Value| {
        eco.escrever(&serde_json::from_value::<Acontecimento>(a).unwrap())
            .unwrap()
    };
    assert!(
        escrever(
            &mut eco,
            json!({"tipo": "emissao", "papeis": {"cartao": "cartao:4411"},
        "dados": {"limite": brl(5000)}, "autor": "sistema:emissor", "proposito": "emitir_cartao"})
        )
        .aceita()
    );
    assert!(escrever(&mut eco, json!({"tipo": "compra_feita",
        "papeis": {"pedido": "pedido:987", "cartao": "cartao:4411", "reserva": "reserva:987@cartao:4411",
                   "a_favor_de": "fonte:marketplace"},
        "dados": {"valor": brl(1800), "prazo": {"t": "quantia", "q": 1000, "u": "ms"}},
        "autor": "sistema:checkout", "proposito": "concluir_compra"})).aceita());
    let mut e = Encaminhador::abrir(&eco).unwrap();
    e.processar_pendentes(&mut eco, usize::MAX).unwrap();
    let reserva = eco
        .por_que("cartao:4411", "limite_disponivel")
        .unwrap()
        .unwrap();
    assert_eq!(
        (reserva.tipo.as_str(), reserva.fonte.as_str()),
        ("reserva", "banco")
    );
    assert_eq!(reserva.autor, "fonte:marketplace");
    assert_eq!(
        eco.ler("cartao:4411", "limite_disponivel"),
        Some(Valor::quantia(320_000, "BRL"))
    );
    drop(eco);
    let _ = fs::remove_dir_all(&diretorio);
}
