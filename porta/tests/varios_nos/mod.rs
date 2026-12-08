//! Vários nós da porta no mesmo processo de teste, falando por TCP (specs 25 a 28).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use porta::nos::{No, Nos};
use porta::{Configuracao, Participante};
use serde_json::{Value, json};

use crate::comum::*;

pub const TOKEN_DOS_NOS: &str = "t-nos";

/// Um endereço para um nó subir depois. A porta vem de uma faixa fora das efêmeras: uma porta efêmera solta aqui
/// podia ser tomada pela conexão de saída de outro teste antes de o nó subir (AddrInUse). Cada processo de teste começa
/// num ponto da faixa tirado do seu pid, e a porta só é dada se ainda dá para abri-la.
pub fn endereco_livre() -> String {
    static PROXIMA: AtomicU32 = AtomicU32::new(0);
    let inicio = 20_000 + (std::process::id() % 400) * 50;
    loop {
        let porta = 20_000 + (inicio - 20_000 + PROXIMA.fetch_add(1, Ordering::SeqCst)) % 20_000;
        let endereco = format!("127.0.0.1:{porta}");
        if TcpListener::bind(&endereco).is_ok() {
            return endereco;
        }
    }
}

pub fn participante(nome: &str) -> Participante {
    Participante {
        nome: nome.into(),
        propositos: ["atendimento".to_string()].into(),
        replica: false,
    }
}

/// Um nó do mapa `mapa` (nome -> (endereço, partições)), com o domínio e as partições dados.
pub fn no(
    este: &str,
    dominio: &Value,
    totais: &[(&str, u32)],
    mapa: &[(&str, &str, &[&str])],
) -> Ambiente {
    no_com(este, dominio, totais, mapa, &[], |_| {})
}

/// Como `no`, com os endereços das réplicas de cada nó (nome -> endereço) e um ajuste feito na configuração por
/// último.
pub fn no_com(
    este: &str,
    dominio: &Value,
    totais: &[(&str, u32)],
    mapa: &[(&str, &str, &[&str])],
    replicas: &[(&str, &str)],
    ajustar: impl FnOnce(&mut Configuracao),
) -> Ambiente {
    let mapa: BTreeMap<String, No> = mapa
        .iter()
        .map(|(nome, endereco, particoes)| {
            (
                nome.to_string(),
                No {
                    endereco: endereco.to_string(),
                    particoes: particoes.iter().map(|p| p.to_string()).collect(),
                    replicas: replicas
                        .iter()
                        .filter(|(dono, _)| dono == nome)
                        .map(|(_, endereco)| endereco.to_string())
                        .collect(),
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
        ajustar(c);
    })
}

pub fn esperar(o_que: &str, condicao: impl Fn() -> bool) {
    let fim = Instant::now() + Duration::from_secs(10);
    while !condicao() {
        assert!(Instant::now() < fim, "não chegou em 10 s: {o_que}");
        thread::sleep(Duration::from_millis(20));
    }
}

pub fn escrever(no: &Ambiente, token: &str, acontecimento: &Value) -> (u16, Value) {
    no.cliente()
        .pedir("POST", "/escrever", Some(token), Some(acontecimento))
}

pub fn valor(no: &Ambiente, entidade: &str, relacao: &str) -> Value {
    ler(&mut no.cliente(), entidade, relacao)
}

pub fn saude(no: &Ambiente) -> Value {
    let (status, corpo) = no.cliente().pedir("GET", "/saude", Some("t-risco"), None);
    assert_eq!(status, 200, "{corpo}");
    corpo
}

pub fn entradas(no: &Ambiente, fonte: &str, indice: u32) -> u64 {
    saude(no)["particoes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["fonte"] == fonte && p["indice"] == indice)
        .map(|p| p["entradas"].as_u64().unwrap())
        .unwrap()
}

/// Um nó que aceita conexão e nunca responde, até ser solto.
pub struct Mudo {
    pub endereco: String,
    soltar: Arc<AtomicBool>,
    fio: Option<JoinHandle<()>>,
}

impl Mudo {
    pub fn novo() -> Mudo {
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

pub const ACORDO: &str = "acordo:compra:1";
pub const RESERVA: &str = "reserva:1@cartao:4411";
pub const PEDIDO_DA_COMPRA: &str = "pedido:1";

pub fn dominio_da_compra() -> Value {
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

pub fn reserva_da_compra(prazo_ms: i64) -> Value {
    json!({"tipo": "reserva", "papeis": {"cartao": CARTAO, "reserva": RESERVA, "a_favor_de": "fonte:marketplace"},
           "dados": {"valor": brl(1800), "prazo": {"t": "quantia", "q": prazo_ms, "u": "ms"}},
           "autor": "sistema:autorizador", "proposito": "autorizar_pagamento", "chave": "compra:1/reserva"})
}

pub fn pedido_da_compra() -> Value {
    json!({"tipo": "pedido_criado",
           "papeis": {"pedido": PEDIDO_DA_COMPRA, "comprador": "pessoa:Maria", "loja": "loja:1", "reserva": RESERVA},
           "dados": {"vigente": {"t": "booleano", "v": true}},
           "autor": "sistema:checkout", "proposito": "concluir_compra", "chave": "compra:1/pedido"})
}

pub fn captura_da_compra() -> Value {
    json!({"tipo": "captura", "papeis": {"cartao": CARTAO, "reserva": RESERVA}, "dados": {"valor": brl(1800)},
           "autor": "sistema:autorizador", "proposito": "capturar_pagamento", "chave": "compra:1/captura"})
}

// ---------- a loja: o pedido pede reserva de estoque ao produto ----------

pub fn un(q: i64) -> Value {
    json!({"t": "quantia", "q": q, "u": "un"})
}

pub fn permissao(autor: &str, proposito: &str) -> Value {
    json!({"texto": "Declarada no teste.", "autores": [autor], "proposito": proposito})
}

/// O domínio do compromisso interno (spec 14): o pedido pede reserva de estoque ao produto.
pub fn dominio_da_loja() -> Value {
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
