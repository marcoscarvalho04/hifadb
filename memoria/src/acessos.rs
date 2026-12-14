//! Os acessos às páginas. Cada `memoria_ler_pagina` conta um, mas a escrita não vai a cada leitura: as leituras de
//! uma mesma página se juntam aqui e saem num `pagina_acessada` só, com quantas foram e o instante da última.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::cliente::Pedidos;
use crate::diretorio::{NOME_DO_PARTICIPANTE, PROPOSITO};

pub const TIPO: &str = "pagina_acessada";
/// De quanto em quanto tempo os acessos juntados vão à memória.
pub const INTERVALO_DO_LOTE: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq)]
struct Pendente {
    projeto: String,
    quantos: u64,
    ultimo: i64,
}

/// Os acessos que ainda não foram à memória, por página.
#[derive(Default)]
pub struct Acessos {
    pendentes: Mutex<BTreeMap<String, Pendente>>,
}

impl Acessos {
    /// Conta uma leitura da página (`pagina:<projeto>/<caminho>`) do projeto (`projeto:<id>`).
    pub fn anotar(&self, pagina: &str, projeto: &str, agora: i64) {
        let mut pendentes = self
            .pendentes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let pendente = pendentes.entry(pagina.to_string()).or_insert(Pendente {
            projeto: projeto.to_string(),
            quantos: 0,
            ultimo: agora,
        });
        pendente.quantos += 1;
        pendente.ultimo = pendente.ultimo.max(agora);
    }

    pub fn vazio(&self) -> bool {
        self.pendentes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    /// Manda os acessos juntados num lote só. Se o lote não chega à memória, eles voltam a esperar o próximo.
    pub fn descarregar(&self, memoria: &impl Pedidos) -> Result<(), String> {
        let tirados = std::mem::take(
            &mut *self
                .pendentes
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        if tirados.is_empty() {
            return Ok(());
        }
        let lote: Vec<Value> = tirados
            .iter()
            .map(|(pagina, p)| acesso(pagina, &p.projeto, p.quantos, p.ultimo))
            .collect();
        if let Err(e) = memoria.pedir_json("POST", "/lote", Some(&Value::Array(lote))) {
            let mut pendentes = self
                .pendentes
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for (pagina, tirado) in tirados {
                let pendente = pendentes.entry(pagina).or_insert(Pendente {
                    quantos: 0,
                    ..tirado.clone()
                });
                pendente.quantos += tirado.quantos;
                pendente.ultimo = pendente.ultimo.max(tirado.ultimo);
            }
            return Err(e);
        }
        Ok(())
    }
}

/// O acontecimento de `quantos` leituras da página, a última em `acessado_em`.
pub fn acesso(pagina: &str, projeto: &str, quantos: u64, acessado_em: i64) -> Value {
    json!({
        "tipo": TIPO,
        "papeis": {"pagina": pagina, "projeto": projeto},
        "dados": {
            "quantos": {"t": "quantia", "q": quantos, "u": "acessos"},
            "acessado_em": {"t": "instante", "v": acessado_em},
        },
        "autor": NOME_DO_PARTICIPANTE,
        "proposito": PROPOSITO,
    })
}

#[cfg(test)]
mod testes {
    use std::cell::RefCell;

    use super::*;

    struct Gravador {
        lotes: RefCell<Vec<Value>>,
        falhar: bool,
    }

    impl Pedidos for Gravador {
        fn pedir_json(&self, _: &str, _: &str, corpo: Option<&Value>) -> Result<Value, String> {
            if self.falhar {
                return Err("fora do ar".into());
            }
            self.lotes
                .borrow_mut()
                .push(corpo.cloned().unwrap_or_default());
            Ok(json!([]))
        }
    }

    /// C1 e contrato técnico: as leituras de uma página se juntam num acontecimento, que soma quantas foram e leva o
    /// instante da última.
    #[test]
    fn c1_leituras_juntadas_em_lote() {
        let acessos = Acessos::default();
        acessos.anotar("pagina:p/a", "projeto:p", 10);
        acessos.anotar("pagina:p/a", "projeto:p", 30);
        acessos.anotar("pagina:p/a", "projeto:p", 20);
        acessos.anotar("pagina:p/b", "projeto:p", 15);
        let gravador = Gravador {
            lotes: RefCell::new(Vec::new()),
            falhar: false,
        };
        acessos.descarregar(&gravador).unwrap();
        let lotes = gravador.lotes.borrow();
        assert_eq!(lotes.len(), 1);
        let lote = lotes[0].as_array().unwrap();
        assert_eq!(lote.len(), 2);
        assert_eq!(lote[0]["papeis"]["pagina"], "pagina:p/a");
        assert_eq!(lote[0]["dados"]["quantos"]["q"], 3);
        assert_eq!(lote[0]["dados"]["acessado_em"]["v"], 30);
        assert_eq!(lote[1]["dados"]["quantos"]["q"], 1);
        assert!(acessos.vazio());
        drop(lotes);
        acessos.descarregar(&gravador).unwrap();
        assert_eq!(gravador.lotes.borrow().len(), 1, "sem acesso, sem lote");
    }

    /// Um lote que não chega à memória não perde os acessos.
    #[test]
    fn lote_que_falha_volta_a_esperar() {
        let acessos = Acessos::default();
        acessos.anotar("pagina:p/a", "projeto:p", 10);
        let fora = Gravador {
            lotes: RefCell::new(Vec::new()),
            falhar: true,
        };
        assert!(acessos.descarregar(&fora).is_err());
        acessos.anotar("pagina:p/a", "projeto:p", 40);
        let gravador = Gravador {
            lotes: RefCell::new(Vec::new()),
            falhar: false,
        };
        acessos.descarregar(&gravador).unwrap();
        let lote = &gravador.lotes.borrow()[0];
        assert_eq!(lote[0]["dados"]["quantos"]["q"], 2);
        assert_eq!(lote[0]["dados"]["acessado_em"]["v"], 40);
    }
}
