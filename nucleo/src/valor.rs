//! Valores e tipos de valor (docs/formato-do-registro.md, seção "Valor").

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Todo valor carrega o tipo no campo `t`. Dinheiro é quantia em centavos inteiros.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Valor {
    Quantia { q: i64, u: String },
    Texto { v: String },
    Instante { v: i64 },
    Booleano { v: bool },
    Referencia { v: String },
    Registro { v: BTreeMap<String, Valor> },
}

impl Valor {
    pub fn quantia(q: i64, unidade: &str) -> Valor {
        Valor::Quantia {
            q,
            u: unidade.to_string(),
        }
    }

    /// O valor como chave de grupo ou de filtro: texto e referência como estão, booleano `true`/`false`, instante como
    /// número, quantia como número e unidade (`1500 BRL`). Registro não tem chave.
    pub fn chave(&self) -> Option<String> {
        Some(match self {
            Valor::Texto { v } | Valor::Referencia { v } => v.clone(),
            Valor::Booleano { v } => v.to_string(),
            Valor::Instante { v } => v.to_string(),
            Valor::Quantia { q, u } => format!("{q} {u}"),
            Valor::Registro { .. } => return None,
        })
    }

    pub fn nome_do_tipo(&self) -> String {
        match self {
            Valor::Quantia { u, .. } => format!("quantia({u})"),
            Valor::Referencia { v } => format!("referencia({})", especie_de(v)),
            Valor::Texto { .. } => "texto".into(),
            Valor::Instante { .. } => "instante".into(),
            Valor::Booleano { .. } => "booleano".into(),
            Valor::Registro { .. } => "registro".into(),
        }
    }
}

/// `pessoa:Maria` é da espécie `pessoa`.
pub fn especie_de(entidade: &str) -> &str {
    entidade.split(':').next().unwrap_or(entidade)
}

/// As entidades referidas nos dados, inclusive dentro de registros, por caminho do campo.
pub fn referencias(dados: &BTreeMap<String, Valor>) -> BTreeMap<String, String> {
    let mut encontradas = BTreeMap::new();
    coletar_referencias(dados, "", &mut encontradas);
    encontradas
}

fn coletar_referencias(
    dados: &BTreeMap<String, Valor>,
    prefixo: &str,
    saida: &mut BTreeMap<String, String>,
) {
    for (nome, valor) in dados {
        let caminho = format!("{prefixo}{nome}");
        match valor {
            Valor::Referencia { v } => {
                saida.insert(caminho, v.clone());
            }
            Valor::Registro { v } => coletar_referencias(v, &format!("{caminho}."), saida),
            _ => {}
        }
    }
}

/// Um problema de tipo: a regra violada (`tipo` ou `unidade`) e os detalhes da recusa.
pub type Problema = (&'static str, Map<String, Value>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TipoDeValor {
    Quantia(String),
    Texto,
    Instante,
    Booleano,
    Referencia(String),
    Registro(BTreeMap<String, TipoDeValor>),
}

fn detalhes(pares: &[(&str, Value)]) -> Map<String, Value> {
    pares
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

fn tipo_errado(esperado: String, valor: &Valor) -> Option<Problema> {
    Some((
        "tipo",
        detalhes(&[
            ("esperado", json!(esperado)),
            ("recebido", json!(valor.nome_do_tipo())),
        ]),
    ))
}

impl TipoDeValor {
    pub fn nome(&self) -> String {
        match self {
            TipoDeValor::Quantia(u) => format!("quantia({u})"),
            TipoDeValor::Texto => "texto".into(),
            TipoDeValor::Instante => "instante".into(),
            TipoDeValor::Booleano => "booleano".into(),
            TipoDeValor::Referencia(e) => format!("referencia({e})"),
            TipoDeValor::Registro(_) => "registro".into(),
        }
    }

    pub fn e_quantia(&self) -> bool {
        matches!(self, TipoDeValor::Quantia(_))
    }

    /// `None` quando o valor serve para este tipo.
    pub fn problema(&self, valor: &Valor) -> Option<Problema> {
        match (self, valor) {
            (TipoDeValor::Quantia(esperada), Valor::Quantia { u, .. }) => {
                (esperada != u).then(|| {
                    (
                        "unidade",
                        detalhes(&[("esperada", json!(esperada)), ("recebida", json!(u))]),
                    )
                })
            }
            (TipoDeValor::Texto, Valor::Texto { .. })
            | (TipoDeValor::Instante, Valor::Instante { .. })
            | (TipoDeValor::Booleano, Valor::Booleano { .. }) => None,
            (TipoDeValor::Referencia(especie), Valor::Referencia { v })
                if especie_de(v) == especie =>
            {
                None
            }
            (TipoDeValor::Registro(campos), Valor::Registro { v }) => {
                problema_de_registro(campos, v)
            }
            _ => tipo_errado(self.nome(), valor),
        }
    }

    /// `"texto"`, `{"quantia": "BRL"}`, `{"referencia": "endereco"}`, `{"registro": {campo: tipo}}`.
    pub fn de_json(declarado: &Value) -> Result<TipoDeValor, String> {
        if let Some(nome) = declarado.as_str() {
            return match nome {
                "texto" => Ok(TipoDeValor::Texto),
                "instante" => Ok(TipoDeValor::Instante),
                "booleano" => Ok(TipoDeValor::Booleano),
                _ => Err(format!("tipo de valor desconhecido: {nome}")),
            };
        }
        let forma = declarado.as_object().filter(|o| o.len() == 1);
        let Some((nome, argumento)) = forma.and_then(|o| o.iter().next()) else {
            return Err(format!("tipo de valor inválido: {declarado}"));
        };
        let texto = || {
            argumento
                .as_str()
                .map(str::to_string)
                .ok_or(format!("{nome} pede um texto"))
        };
        match nome.as_str() {
            "quantia" => Ok(TipoDeValor::Quantia(texto()?)),
            "referencia" => Ok(TipoDeValor::Referencia(texto()?)),
            "registro" => {
                let campos = argumento
                    .as_object()
                    .ok_or("registro pede um objeto de campos")?;
                let campos = campos
                    .iter()
                    .map(|(campo, tipo)| Ok((campo.clone(), TipoDeValor::de_json(tipo)?)))
                    .collect::<Result<_, String>>()?;
                Ok(TipoDeValor::Registro(campos))
            }
            _ => Err(format!("tipo de valor desconhecido: {nome}")),
        }
    }
}

fn problema_de_registro(
    campos: &BTreeMap<String, TipoDeValor>,
    recebidos: &BTreeMap<String, Valor>,
) -> Option<Problema> {
    for (nome, tipo) in campos {
        let Some(valor) = recebidos.get(nome) else {
            return Some((
                "tipo",
                detalhes(&[("campo", json!(nome)), ("problema", json!("campo ausente"))]),
            ));
        };
        if let Some((_, interno)) = tipo.problema(valor) {
            let mut completo = detalhes(&[("campo", json!(nome))]);
            completo.extend(interno);
            return Some(("tipo", completo));
        }
    }
    recebidos
        .keys()
        .find(|nome| !campos.contains_key(*nome))
        .map(|nome| {
            (
                "tipo",
                detalhes(&[
                    ("campo", json!(nome)),
                    ("problema", json!("campo não declarado")),
                ]),
            )
        })
}
