//! Um ecossistema com o domínio da compra, num diretório temporário, com relógio controlado.

#![allow(dead_code)]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use nucleo::{Acontecimento, Decisao, Dominio, Ecossistema, Opcoes, Particao, Valor};
use serde_json::{Value, json};

pub const CARTAO: &str = "cartao:4411";
pub const OUTRO: &str = "cartao:1234";

pub fn dominio_da_compra() -> Value {
    let caminho =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformidade/dominios/compra.json");
    serde_json::from_str(&fs::read_to_string(caminho).unwrap()).unwrap()
}

pub struct Mundo {
    pub diretorio: PathBuf,
    pub agora: Rc<Cell<i64>>,
    pub dominio: Value,
    pub opcoes: Opcoes,
    pub particoes_do_banco: u32,
    pub eco: Ecossistema,
}

impl Mundo {
    pub fn novo(limite_de_segmento: usize) -> Mundo {
        Mundo::com_dominio(dominio_da_compra(), limite_de_segmento)
    }

    pub fn com_dominio(dominio: Value, limite_de_segmento: usize) -> Mundo {
        Mundo::montar(dominio, limite_de_segmento, 1)
    }

    pub fn com_particoes(particoes_do_banco: u32) -> Mundo {
        Mundo::montar(dominio_da_compra(), 100_000, particoes_do_banco)
    }

    fn montar(dominio: Value, limite_de_segmento: usize, particoes_do_banco: u32) -> Mundo {
        static CONTADOR: AtomicU32 = AtomicU32::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let diretorio =
            std::env::temp_dir().join(format!("nucleo-spec04-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&diretorio);
        let agora = Rc::new(Cell::new(0));
        let opcoes = Opcoes {
            limite_de_segmento,
            ..Opcoes::default()
        };
        let eco = abrir(
            &diretorio,
            &dominio,
            &agora,
            opcoes.clone(),
            particoes_do_banco,
        );
        Mundo {
            diretorio,
            agora,
            dominio,
            opcoes,
            particoes_do_banco,
            eco,
        }
    }

    /// Descarta tudo em memória e reabre a partir do disco, com o mesmo relógio.
    pub fn reiniciar(&mut self) {
        self.eco = abrir(
            &self.diretorio,
            &self.dominio,
            &self.agora,
            self.opcoes.clone(),
            self.particoes_do_banco,
        );
    }

    pub fn reiniciar_com(&mut self, dominio: Value) {
        self.dominio = dominio;
        self.reiniciar();
    }

    pub fn avancar(&self, ms: i64) {
        self.agora.set(self.agora.get() + ms);
    }

    pub fn banco(&self) -> &Particao {
        self.eco.particao_de("banco", CARTAO)
    }

    pub fn escrever(&mut self, acontecimento: Value) -> Decisao {
        let acontecimento: Acontecimento = serde_json::from_value(acontecimento).unwrap();
        self.eco.escrever(&acontecimento).unwrap()
    }

    pub fn lote(&mut self, acontecimentos: Vec<Value>) -> Vec<Decisao> {
        let acontecimentos: Vec<Acontecimento> = acontecimentos
            .into_iter()
            .map(|a| serde_json::from_value(a).unwrap())
            .collect();
        self.eco.escrever_lote(&acontecimentos).unwrap()
    }

    pub fn ler(&self, relacao: &str) -> Option<Valor> {
        self.eco.ler(CARTAO, relacao)
    }

    pub fn fotografia(&self) -> Value {
        let caminho = self.banco().caminho_da_fotografia();
        serde_json::from_str(&fs::read_to_string(caminho).unwrap()).unwrap()
    }
}

impl Drop for Mundo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.diretorio);
    }
}

fn abrir(
    diretorio: &Path,
    dominio: &Value,
    agora: &Rc<Cell<i64>>,
    opcoes: Opcoes,
    particoes_do_banco: u32,
) -> Ecossistema {
    let dominio = Dominio::de_json(&dominio.to_string()).unwrap();
    let particoes = BTreeMap::from([
        ("banco".to_string(), particoes_do_banco),
        ("marketplace".to_string(), 1),
    ]);
    let agora = Rc::clone(agora);
    let relogio = Box::new(move || {
        agora.set(agora.get() + 1);
        agora.get()
    });
    Ecossistema::abrir(diretorio, dominio, particoes, relogio, opcoes).unwrap()
}

pub fn brl(reais: i64) -> Value {
    json!({"t": "quantia", "q": reais * 100, "u": "BRL"})
}

pub fn emissao(cartao: &str, reais: i64) -> Value {
    json!({"tipo": "emissao", "papeis": {"cartao": cartao}, "dados": {"limite": brl(reais)},
           "autor": "sistema:emissor", "proposito": "emitir_cartao"})
}

pub fn reserva(acordo: &str, reais: i64, prazo_ms: i64) -> Value {
    json!({"tipo": "reserva",
           "papeis": {"cartao": CARTAO, "reserva": format!("reserva:{acordo}@{CARTAO}"), "a_favor_de": "fonte:marketplace"},
           "dados": {"valor": brl(reais), "prazo": {"t": "quantia", "q": prazo_ms, "u": "ms"}},
           "autor": "sistema:autorizador", "proposito": "autorizar_pagamento", "chave": format!("{acordo}/reserva")})
}

pub const SETE_DIAS: i64 = 7 * 24 * 60 * 60 * 1000;
