//! Spec 26-pedidos-entre-nos: encaminhador e cartório alcançando partições de outro nó.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use comum::*;
use nucleo::indice_da_particao;
use porta::nos::{No, Nos};
use porta::{Configuracao, Participante};
use serde_json::{Value, json};

const TOKEN_DOS_NOS: &str = "t-nos";

fn endereco_livre() -> String {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string()
}

fn participante(nome: &str) -> Participante {
    Participante {
        nome: nome.into(),
        propositos: ["atendimento".to_string()].into(),
        replica: false,
    }
}

/// Um nó do mapa `mapa` (nome -> (endereço, partições)), com o domínio e as partições dados.
fn no(
    este: &str,
    dominio: &Value,
    totais: &[(&str, u32)],
    mapa: &[(&str, &str, &[&str])],
) -> Ambiente {
    let mapa: BTreeMap<String, No> = mapa
        .iter()
        .map(|(nome, endereco, particoes)| {
            (
                nome.to_string(),
                No {
                    endereco: endereco.to_string(),
                    particoes: particoes.iter().map(|p| p.to_string()).collect(),
                },
            )
        })
        .collect();
    let endereco = mapa[este].endereco.clone();
    Ambiente::com(|c: &mut Configuracao| {
        fs::write(&c.dominio, dominio.to_string()).unwrap();
        c.endereco = endereco;
        c.particoes = totais.iter().map(|(f, t)| (f.to_string(), *t)).collect();
        for (token, nome) in [
            ("t-estoque", "sistema:estoque"),
            ("t-checkout", "sistema:checkout"),
            ("t-banco", "sistema:banco"),
        ] {
            c.participantes.insert(token.into(), participante(nome));
        }
        c.nos = Some(Nos {
            este: este.into(),
            token: TOKEN_DOS_NOS.into(),
            mapa,
        });
    })
}

fn esperar(o_que: &str, condicao: impl Fn() -> bool) {
    let fim = Instant::now() + Duration::from_secs(10);
    while !condicao() {
        assert!(Instant::now() < fim, "não chegou em 10 s: {o_que}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn escrever(no: &Ambiente, token: &str, acontecimento: &Value) -> (u16, Value) {
    no.cliente()
        .pedir("POST", "/escrever", Some(token), Some(acontecimento))
}

fn valor(no: &Ambiente, entidade: &str, relacao: &str) -> Value {
    ler(&mut no.cliente(), entidade, relacao)
}

fn saude(no: &Ambiente) -> Value {
    let (status, corpo) = no.cliente().pedir("GET", "/saude", Some("t-risco"), None);
    assert_eq!(status, 200, "{corpo}");
    corpo
}

fn entradas(no: &Ambiente, fonte: &str, indice: u32) -> u64 {
    saude(no)["particoes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["fonte"] == fonte && p["indice"] == indice)
        .map(|p| p["entradas"].as_u64().unwrap())
        .unwrap()
}

// ---------- a loja: pedido em A, produto em B ----------

const PEDIDO: &str = "pedido:1";

fn un(q: i64) -> Value {
    json!({"t": "quantia", "q": q, "u": "un"})
}

fn permissao(autor: &str, proposito: &str) -> Value {
    json!({"texto": "Declarada no teste.", "autores": [autor], "proposito": proposito})
}

/// O domínio do compromisso interno (spec 14): o pedido pede reserva de estoque ao produto.
fn dominio_da_loja() -> Value {
    json!({
        "propositos": {"atendimento": ["comum"]},
        "relacoes": [
            {"nome": "estoque", "significado": "Unidades disponíveis", "tipo": {"quantia": "un"}, "dona": "loja",
             "invariantes": [{"nome": "estoque_nunca_negativo", "texto": "Estoque não fica negativo.",
                              "comparacao": ">=", "limite": un(0)}]},
            {"nome": "recusado_por", "significado": "Regra que recusou o pedido", "tipo": "texto", "dona": "loja"},
            {"nome": "confirmado_por", "significado": "Reserva que confirmou o pedido", "tipo": "texto", "dona": "loja"}
        ],
        "tipos": [
            {"nome": "abastecimento", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
             "permissao": permissao("sistema:estoque", "abastecer"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "+=", "campo": "quantidade"}]},
            {"nome": "pedido_feito", "fonte": "loja", "papeis": ["pedido", "produto"], "ancora": "pedido",
             "permissao": permissao("sistema:checkout", "vender"),
             "pedidos": [
                 {"tipo": "reserva_de_estoque", "papeis": {"produto": "produto", "pedido": "pedido"},
                  "dados": {"quantidade": "quantidade"}, "proposito": "reservar_estoque",
                  "ao_recusar": "pedido_sem_estoque", "ao_aceitar": "pedido_confirmado"}
             ]},
            {"nome": "reserva_de_estoque", "fonte": "loja", "papeis": ["produto", "pedido"], "ancora": "produto",
             "permissao": permissao("fonte:loja", "reservar_estoque"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "-=", "campo": "quantidade"}]},
            {"nome": "pedido_sem_estoque", "fonte": "loja", "papeis": ["pedido"], "ancora": "pedido",
             "permissao": permissao("fonte:loja", "responder_pedido"),
             "efeitos": [{"papel": "pedido", "relacao": "recusado_por", "operacao": "=", "campo": "regra"}]},
            {"nome": "pedido_confirmado", "fonte": "loja", "papeis": ["pedido"], "ancora": "pedido",
             "permissao": permissao("fonte:loja", "responder_pedido"),
             "efeitos": [{"papel": "pedido", "relacao": "confirmado_por", "operacao": "=", "campo": "aceito"}]}
        ]
    })
}

/// Um produto na partição da loja que não é a do pedido.
fn produto() -> String {
    let do_pedido = indice_da_particao(PEDIDO, 2);
    (0..)
        .map(|i| format!("produto:{i}"))
        .find(|p| indice_da_particao(p, 2) != do_pedido)
        .unwrap()
}

fn particao_do(entidade: &str) -> String {
    format!("loja/p{}", indice_da_particao(entidade, 2))
}

/// A tem a partição do pedido; B, a do produto.
fn loja(ea: &str, eb: &str, este: &str) -> Ambiente {
    let (do_pedido, do_produto) = (particao_do(PEDIDO), particao_do(&produto()));
    no(
        este,
        &dominio_da_loja(),
        &[("loja", 2)],
        &[
            ("a", ea, &[do_pedido.as_str()]),
            ("b", eb, &[do_produto.as_str()]),
        ],
    )
}

struct Loja {
    a: Ambiente,
    b: Ambiente,
}

fn par_da_loja() -> Loja {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    Loja {
        a: loja(&ea, &eb, "a"),
        b: loja(&ea, &eb, "b"),
    }
}

fn abastecer(no: &Ambiente, q: i64) {
    let a = json!({"tipo": "abastecimento", "papeis": {"produto": produto()},
                   "dados": {"quantidade": un(q)}, "autor": "sistema:estoque", "proposito": "abastecer"});
    let (status, corpo) = escrever(no, "t-estoque", &a);
    assert_eq!(status, 200, "{corpo}");
}

fn pedir_produto(no: &Ambiente, q: i64) -> Value {
    let a = json!({"tipo": "pedido_feito", "papeis": {"pedido": PEDIDO, "produto": produto()},
                   "dados": {"quantidade": un(q)}, "autor": "sistema:checkout", "proposito": "vender"});
    let (status, corpo) = escrever(no, "t-checkout", &a);
    assert_eq!(status, 200, "{corpo}");
    corpo
}

/// Um nó que aceita conexão e nunca responde, até ser solto.
struct Mudo {
    endereco: String,
    soltar: Arc<AtomicBool>,
    fio: Option<JoinHandle<()>>,
}

impl Mudo {
    fn novo() -> Mudo {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        ouvinte.set_nonblocking(true).unwrap();
        let endereco = ouvinte.local_addr().unwrap().to_string();
        let soltar = Arc::new(AtomicBool::new(false));
        let fio = {
            let soltar = Arc::clone(&soltar);
            thread::spawn(move || {
                let mut presas: Vec<TcpStream> = Vec::new();
                while !soltar.load(Ordering::SeqCst) {
                    if let Ok((conexao, _)) = ouvinte.accept() {
                        presas.push(conexao);
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                // Fechar as conexões presas acorda quem esperava a resposta.
                drop(presas);
            })
        };
        Mudo {
            endereco,
            soltar,
            fio: Some(fio),
        }
    }
}

impl Drop for Mudo {
    fn drop(&mut self) {
        self.soltar.store(true, Ordering::SeqCst);
        if let Some(fio) = self.fio.take() {
            let _ = fio.join();
        }
    }
}

#[test]
fn c1_no_mudo_nao_segura_as_escritas_locais() {
    let mudo = Mudo::novo();
    let a = loja(&endereco_livre(), &mudo.endereco, "a");
    pedir_produto(&a, 1);
    thread::sleep(Duration::from_millis(200));
    let inicio = Instant::now();
    let outro = json!({"tipo": "pedido_feito", "papeis": {"pedido": PEDIDO, "produto": produto()},
                       "dados": {"quantidade": un(1)}, "autor": "sistema:checkout", "proposito": "vender"});
    let (status, corpo) = escrever(&a, "t-checkout", &outro);
    assert_eq!(status, 200, "{corpo}");
    assert!(
        inicio.elapsed() < Duration::from_secs(1),
        "{:?}",
        inicio.elapsed()
    );
    // Solto o nó mudo primeiro: o expedidor de A está preso esperando a resposta dele.
    drop(mudo);
    drop(a);
}

#[test]
fn c2_pedido_chega_ao_dono_em_b() {
    let loja = par_da_loja();
    abastecer(&loja.a, 10);
    pedir_produto(&loja.a, 3);
    esperar("estoque reservado em B", || {
        valor(&loja.b, &produto(), "estoque") == un(7)
    });
}

#[test]
fn c3_aceite_volta_a_origem_em_a() {
    let loja = par_da_loja();
    abastecer(&loja.b, 10);
    pedir_produto(&loja.a, 3);
    esperar("confirmação no pedido", || {
        valor(&loja.a, PEDIDO, "confirmado_por") != Value::Null
    });
    let reserva = valor(&loja.a, PEDIDO, "confirmado_por");
    assert!(
        reserva["v"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{}/", particao_do(&produto()))),
        "{reserva}"
    );
}

#[test]
fn c4_recusa_volta_a_origem_com_a_regra() {
    let loja = par_da_loja();
    pedir_produto(&loja.a, 3);
    esperar("recusa no pedido", || {
        valor(&loja.a, PEDIDO, "recusado_por")
            == json!({"t": "texto", "v": "estoque_nunca_negativo"})
    });
}

#[test]
fn c5_pedido_espera_b_voltar() {
    let mut loja = par_da_loja();
    abastecer(&loja.b, 10);
    let configuracao_de_b = loja.b.configuracao.clone();
    loja.b.porta.take().unwrap().parar();
    pedir_produto(&loja.a, 4);
    thread::sleep(Duration::from_millis(300));
    loja.b.porta = Some(porta::Porta::iniciar(configuracao_de_b).unwrap());
    esperar("estoque reservado depois da volta de B", || {
        valor(&loja.b, &produto(), "estoque") == un(6)
    });
    esperar("confirmação no pedido", || {
        valor(&loja.a, PEDIDO, "confirmado_por") != Value::Null
    });
}

#[test]
fn c6_entrega_repetida_nao_da_segundo_efeito() {
    let mut loja = par_da_loja();
    abastecer(&loja.b, 10);
    pedir_produto(&loja.a, 4);
    esperar("confirmação no pedido", || {
        valor(&loja.a, PEDIDO, "confirmado_por") != Value::Null
    });
    let indice_do_produto = indice_da_particao(&produto(), 2);
    let antes = entradas(&loja.b, "loja", indice_do_produto);
    loja.a.porta.take().unwrap().parar();
    let posicao = loja
        .a
        .configuracao
        .diretorio
        .join("leitores")
        .join("encaminhador.json");
    fs::remove_file(&posicao).unwrap();
    loja.a.porta = Some(porta::Porta::iniciar(loja.a.configuracao.clone()).unwrap());
    esperar("o encaminhador relê o pedido", || posicao.exists());
    thread::sleep(Duration::from_millis(300));
    assert_eq!(entradas(&loja.b, "loja", indice_do_produto), antes);
    assert_eq!(valor(&loja.b, &produto(), "estoque"), un(6));
}

#[test]
fn c7_atraso_conta_o_pedido_que_espera_b() {
    let mut loja = par_da_loja();
    loja.b.porta.take().unwrap().parar();
    pedir_produto(&loja.a, 1);
    esperar("atraso do encaminhador", || {
        saude(&loja.a)["atraso"]["encaminhador"] == json!(1)
    });
}

#[test]
fn c8_fluxo_com_token_dos_nos_traz_entradas_e_total() {
    let loja = par_da_loja();
    pedir_produto(&loja.a, 1);
    let indice = indice_da_particao(PEDIDO, 2);
    let (status, corpo) = loja.a.cliente().pedir(
        "GET",
        &format!("/fluxo?fonte=loja&indice={indice}&desde=0"),
        Some(TOKEN_DOS_NOS),
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo["total"], json!(1));
    assert_eq!(corpo["entradas"][0]["tipo"], json!("pedido_feito"));
}

#[test]
fn c9_fluxo_dos_nos_nao_conta_como_replica() {
    let endereco = endereco_livre();
    let decisor = Ambiente::com(|c| {
        c.endereco = endereco.clone();
        c.replicas_exigidas = 1;
        c.nos = Some(Nos {
            este: "a".into(),
            token: TOKEN_DOS_NOS.into(),
            mapa: BTreeMap::from([(
                "a".to_string(),
                No {
                    endereco: endereco.clone(),
                    particoes: vec!["banco/p0".into(), "marketplace/p0".into()],
                },
            )]),
        });
    });
    let alvo = decisor.endereco();
    let escrita = thread::spawn(move || {
        Cliente::novo(alvo).pedir(
            "POST",
            "/escrever",
            Some("t-emissor"),
            Some(&emissao(CARTAO, 10)),
        )
    });
    thread::sleep(Duration::from_millis(300));
    let (status, _) = decisor.cliente().pedir(
        "GET",
        "/fluxo?fonte=banco&indice=0&desde=1",
        Some(TOKEN_DOS_NOS),
        None,
    );
    assert_eq!(status, 200);
    let (status, corpo) = escrita.join().unwrap();
    assert_eq!(status, 503, "{corpo}");
}

// ---------- o acordo da compra: cartão e cartório em A, pedido em B ----------

const ACORDO: &str = "acordo:compra:1";
const RESERVA: &str = "reserva:1@cartao:4411";
const PEDIDO_DA_COMPRA: &str = "pedido:1";

fn dominio_da_compra() -> Value {
    let caminho =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformidade/dominios/compra.json");
    let mut d: Value = serde_json::from_str(&fs::read_to_string(caminho).unwrap()).unwrap();
    d["propositos"] = json!({"atendimento": ["comum"]});
    let tipos = d["tipos"].as_array_mut().unwrap();
    let cancelamento = tipos
        .iter_mut()
        .find(|t| t["nome"] == "cancelamento")
        .unwrap();
    cancelamento["permissao"]["autores"]
        .as_array_mut()
        .unwrap()
        .push(json!("fonte:cartorio"));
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

struct Compra {
    a: Ambiente,
    b: Ambiente,
}

fn par_da_compra() -> Compra {
    let (ea, eb) = (endereco_livre(), endereco_livre());
    let totais = [("banco", 1), ("marketplace", 1), ("cartorio", 1)];
    let mapa: [(&str, &str, &[&str]); 2] = [
        ("a", &ea, &["banco/p0", "cartorio/p0"]),
        ("b", &eb, &["marketplace/p0"]),
    ];
    let dominio = dominio_da_compra();
    let compra = Compra {
        a: no("a", &dominio, &totais, &mapa),
        b: no("b", &dominio, &totais, &mapa),
    };
    let emissao = json!({"tipo": "emissao", "papeis": {"cartao": CARTAO}, "dados": {"limite": brl(5000)},
                         "autor": "sistema:emissor", "proposito": "emitir_cartao"});
    assert_eq!(escrever(&compra.a, "t-emissor", &emissao).0, 200);
    compra
}

fn reserva_da_compra(prazo_ms: i64) -> Value {
    json!({"tipo": "reserva", "papeis": {"cartao": CARTAO, "reserva": RESERVA, "a_favor_de": "fonte:marketplace"},
           "dados": {"valor": brl(1800), "prazo": {"t": "quantia", "q": prazo_ms, "u": "ms"}},
           "autor": "sistema:autorizador", "proposito": "autorizar_pagamento", "chave": "compra:1/reserva"})
}

fn pedido_da_compra() -> Value {
    json!({"tipo": "pedido_criado",
           "papeis": {"pedido": PEDIDO_DA_COMPRA, "comprador": "pessoa:Maria", "loja": "loja:1", "reserva": RESERVA},
           "dados": {"vigente": {"t": "booleano", "v": true}},
           "autor": "sistema:checkout", "proposito": "concluir_compra", "chave": "compra:1/pedido"})
}

fn captura_da_compra() -> Value {
    json!({"tipo": "captura", "papeis": {"cartao": CARTAO, "reserva": RESERVA}, "dados": {"valor": brl(1800)},
           "autor": "sistema:autorizador", "proposito": "capturar_pagamento", "chave": "compra:1/captura"})
}

#[test]
fn c10_so_o_dono_de_cartorio_p0_roda_o_cartorio() {
    let compra = par_da_compra();
    let acordos = |no: &Ambiente| {
        no.configuracao
            .diretorio
            .join("cartorio")
            .join("acordos.json")
    };
    esperar("acordos do cartório em A", || acordos(&compra.a).exists());
    assert!(!acordos(&compra.b).exists());
}

#[test]
fn c11_acordo_entre_nos_confirma() {
    let compra = par_da_compra();
    assert_eq!(
        escrever(&compra.a, "t-autorizador", &reserva_da_compra(600_000)).0,
        200
    );
    assert_eq!(
        escrever(&compra.b, "t-checkout", &pedido_da_compra()).0,
        200
    );
    assert_eq!(
        escrever(&compra.a, "t-autorizador", &captura_da_compra()).0,
        200
    );
    esperar("acordo confirmado", || {
        valor(&compra.b, ACORDO, "situacao_do_acordo") == json!({"t": "texto", "v": "confirmado"})
    });
}

#[test]
fn c12_compensacao_chega_ao_dono_em_outro_no() {
    let compra = par_da_compra();
    assert_eq!(
        escrever(&compra.b, "t-checkout", &pedido_da_compra()).0,
        200
    );
    assert_eq!(
        escrever(&compra.a, "t-autorizador", &reserva_da_compra(100)).0,
        200
    );
    esperar("pedido cancelado em B", || {
        valor(&compra.a, PEDIDO_DA_COMPRA, "pedido_vigente") == json!({"t": "booleano", "v": false})
    });
}
