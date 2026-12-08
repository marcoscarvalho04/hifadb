//! Um ecossistema de compra atrás de uma porta, e um cliente HTTP mínimo.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use porta::{Configuracao, Participante, Porta};
use serde_json::{Value, json};

pub const CARTAO: &str = "cartao:4411";

pub struct Ambiente {
    pub diretorio: PathBuf,
    pub configuracao: Configuracao,
    pub porta: Option<Porta>,
}

fn participante(nome: &str, propositos: &[&str]) -> Participante {
    Participante {
        nome: nome.into(),
        propositos: propositos.iter().map(|p| p.to_string()).collect(),
        replica: false,
    }
}

impl Ambiente {
    pub fn novo() -> Ambiente {
        Ambiente::com(|_| {})
    }

    /// Um ambiente cuja configuração é ajustada antes de a porta subir.
    pub fn com(ajustar: impl FnOnce(&mut Configuracao)) -> Ambiente {
        static N: AtomicU32 = AtomicU32::new(0);
        let diretorio = std::env::temp_dir().join(format!(
            "porta-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&diretorio);
        fs::create_dir_all(&diretorio).unwrap();
        let origem =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformidade/dominios/compra.json");
        let mut dominio: Value =
            serde_json::from_str(&fs::read_to_string(origem).unwrap()).unwrap();
        dominio["propositos"] = json!({"atendimento": ["comum"], "medico": ["comum", "saude"]});
        let arquivo_do_dominio = diretorio.join("dominio.json");
        fs::write(&arquivo_do_dominio, dominio.to_string()).unwrap();
        let mut configuracao = Configuracao {
            endereco: "127.0.0.1:0".into(),
            diretorio: diretorio.join("dados"),
            dominio: arquivo_do_dominio,
            particoes: BTreeMap::from([("banco".into(), 1), ("marketplace".into(), 1)]),
            participantes: BTreeMap::from([
                (
                    "t-emissor".into(),
                    participante("sistema:emissor", &["atendimento"]),
                ),
                (
                    "t-autorizador".into(),
                    participante("sistema:autorizador", &["atendimento"]),
                ),
                (
                    "t-risco".into(),
                    participante("agente:risco", &["atendimento"]),
                ),
            ]),
            replica_de: None,
            replicas_exigidas: 0,
            arrendamento: None,
            nos: None,
            limiar_de_cotas: 500,
            regiao: None,
            residencia: BTreeMap::new(),
        };
        ajustar(&mut configuracao);
        let porta = Porta::iniciar(configuracao.clone()).unwrap();
        Ambiente {
            diretorio,
            configuracao,
            porta: Some(porta),
        }
    }

    pub fn endereco(&self) -> SocketAddr {
        self.porta.as_ref().unwrap().endereco()
    }

    pub fn cliente(&self) -> Cliente {
        Cliente::novo(self.endereco())
    }

    pub fn reabrir(&mut self) {
        self.porta.take().unwrap().parar();
        self.porta = Some(Porta::iniciar(self.configuracao.clone()).unwrap());
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        if let Some(porta) = self.porta.take() {
            porta.parar();
        }
        let _ = fs::remove_dir_all(&self.diretorio);
    }
}

pub struct Cliente {
    leitor: BufReader<TcpStream>,
    escrita: TcpStream,
}

impl Cliente {
    pub fn novo(endereco: SocketAddr) -> Cliente {
        let escrita = TcpStream::connect(endereco).unwrap();
        escrita.set_nodelay(true).unwrap();
        Cliente {
            leitor: BufReader::new(escrita.try_clone().unwrap()),
            escrita,
        }
    }

    /// Manda bytes crus e lê uma resposta.
    pub fn cru(&mut self, bytes: &[u8]) -> (u16, Value) {
        self.escrita.write_all(bytes).unwrap();
        self.ler_resposta()
    }

    pub fn pedir(
        &mut self,
        metodo: &str,
        alvo: &str,
        token: Option<&str>,
        corpo: Option<&Value>,
    ) -> (u16, Value) {
        let corpo = corpo.map(|c| c.to_string()).unwrap_or_default();
        let autorizacao = token
            .map(|t| format!("Authorization: Bearer {t}\r\n"))
            .unwrap_or_default();
        let pedido = format!(
            "{metodo} {alvo} HTTP/1.1\r\nHost: teste\r\n{autorizacao}Content-Length: {}\r\n\r\n{corpo}",
            corpo.len()
        );
        self.cru(pedido.as_bytes())
    }

    pub fn ler_resposta(&mut self) -> (u16, Value) {
        let mut linha = String::new();
        self.leitor.read_line(&mut linha).unwrap();
        let status: u16 = linha.split(' ').nth(1).unwrap().parse().unwrap();
        let mut tamanho = 0;
        loop {
            linha.clear();
            self.leitor.read_line(&mut linha).unwrap();
            let l = linha.trim_end();
            if l.is_empty() {
                break;
            }
            if let Some((nome, valor)) = l.split_once(':')
                && nome.eq_ignore_ascii_case("content-length")
            {
                tamanho = valor.trim().parse().unwrap();
            }
        }
        let mut corpo = vec![0; tamanho];
        self.leitor.read_exact(&mut corpo).unwrap();
        (
            status,
            serde_json::from_slice(&corpo).unwrap_or(Value::Null),
        )
    }
}

pub fn brl(reais: i64) -> Value {
    json!({"t": "quantia", "q": reais * 100, "u": "BRL"})
}

pub fn emissao(cartao: &str, reais: i64) -> Value {
    json!({"tipo": "emissao", "papeis": {"cartao": cartao}, "dados": {"limite": brl(reais)},
           "autor": "sistema:emissor", "proposito": "emitir_cartao"})
}

pub fn reserva(acordo: &str, reais: i64) -> Value {
    json!({"tipo": "reserva",
           "papeis": {"cartao": CARTAO, "reserva": format!("reserva:{acordo}@{CARTAO}"), "a_favor_de": "fonte:marketplace"},
           "dados": {"valor": brl(reais), "prazo": {"t": "quantia", "q": 604_800_000, "u": "ms"}},
           "autor": "sistema:autorizador", "proposito": "autorizar_pagamento", "chave": format!("{acordo}/reserva")})
}

pub fn ler(cliente: &mut Cliente, entidade: &str, relacao: &str) -> Value {
    let (status, corpo) = cliente.pedir(
        "GET",
        &format!("/ler?entidade={entidade}&relacao={relacao}&proposito=atendimento"),
        Some("t-risco"),
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["valor"].clone()
}
