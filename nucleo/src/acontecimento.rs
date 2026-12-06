//! O que um participante pede, o que o núcleo decide e o que fica no registro.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::valor::Valor;

/// O que um participante pede para registrar. A partição completa id, fonte e instante.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acontecimento {
    pub tipo: String,
    pub papeis: BTreeMap<String, String>,
    #[serde(default)]
    pub dados: BTreeMap<String, Valor>,
    pub autor: String,
    pub proposito: String,
    #[serde(default)]
    pub chave: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recusa {
    pub regra: String,
    pub versao: u32,
    pub motivo: String,
    pub detalhes: Map<String, Value>,
}

/// (entidade, relação, valor novo)
pub type Efeito = (String, String, Valor);

#[derive(Clone, Debug, PartialEq)]
pub enum Decisao {
    /// `id` é `None` numa simulação: nada foi gravado.
    Aceita {
        id: Option<String>,
        efeitos: Vec<Efeito>,
    },
    Recusada(Recusa),
}

impl Decisao {
    pub fn aceita(&self) -> bool {
        matches!(self, Decisao::Aceita { .. })
    }

    pub fn id(&self) -> Option<&str> {
        match self {
            Decisao::Aceita { id, .. } => id.as_deref(),
            Decisao::Recusada(_) => None,
        }
    }
}

/// Uma linha do registro (docs/formato-do-registro.md, seção "Entrada").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entrada {
    pub id: String,
    pub tipo: String,
    pub versao_tipo: u32,
    pub fonte: String,
    pub papeis: BTreeMap<String, String>,
    pub dados: BTreeMap<String, Valor>,
    pub autor: String,
    pub proposito: String,
    pub chave: Option<String>,
    pub instante: i64,
    pub sensibilidade: String,
    pub efeitos: Vec<Efeito>,
}

impl Entrada {
    /// Papel -> entidade: os papéis do acontecimento e as referências nos seus dados.
    pub fn ligacoes(&self) -> BTreeMap<String, String> {
        let mut ligacoes = self.papeis.clone();
        ligacoes.extend(crate::valor::referencias(&self.dados));
        ligacoes
    }
}
