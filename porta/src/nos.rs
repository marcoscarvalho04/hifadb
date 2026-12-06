//! Que partição fica em que nó (spec 25). Todos os nós recebem o mesmo mapa; cada um decide só as suas partições e
//! leva o resto ao nó dono.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct No {
    pub endereco: String,
    /// `"<fonte>/p<i>"`.
    pub particoes: Vec<String>,
    /// Endereços das réplicas do nó, tentados depois de `endereco`: depois de uma troca de decisor, é numa delas que
    /// o nó decide (spec 29).
    #[serde(default)]
    pub replicas: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Nos {
    /// O nome deste nó no mapa.
    pub este: String,
    /// O segredo com que um nó leva pedidos a outro.
    pub token: String,
    pub mapa: BTreeMap<String, No>,
}

pub type ParticaoId = (String, u32);

/// O mapa validado: o dono de cada partição e o endereço de cada nó.
pub struct Mapa {
    este: String,
    token: Option<String>,
    totais: BTreeMap<String, u32>,
    donos: BTreeMap<ParticaoId, String>,
    enderecos: BTreeMap<String, Vec<String>>,
}

fn invalido(motivo: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, motivo)
}

fn ler_particao(texto: &str) -> Option<ParticaoId> {
    let (fonte, indice) = texto.split_once("/p")?;
    Some((fonte.to_string(), indice.parse().ok()?))
}

impl Mapa {
    /// Sem `nos`, um nó só com todas as partições. Com `nos`, cada partição de cada fonte está em exatamente um nó.
    pub fn novo(nos: Option<&Nos>, totais: &BTreeMap<String, u32>) -> io::Result<Mapa> {
        let todas = totais
            .iter()
            .flat_map(|(fonte, &total)| (0..total).map(move |i| (fonte.clone(), i)));
        let Some(nos) = nos else {
            return Ok(Mapa {
                este: String::new(),
                token: None,
                totais: totais.clone(),
                donos: todas.map(|p| (p, String::new())).collect(),
                enderecos: BTreeMap::from([(String::new(), Vec::new())]),
            });
        };
        if !nos.mapa.contains_key(&nos.este) {
            return Err(invalido(format!("o nó {} não está no mapa", nos.este)));
        }
        if nos.token.is_empty() {
            return Err(invalido("o token dos nós está vazio".into()));
        }
        let mut donos = BTreeMap::new();
        for (nome, no) in &nos.mapa {
            for texto in &no.particoes {
                let particao = ler_particao(texto)
                    .filter(|(fonte, i)| totais.get(fonte).is_some_and(|t| i < t))
                    .ok_or_else(|| invalido(format!("partição desconhecida no mapa: {texto}")))?;
                if let Some(outro) = donos.insert(particao, nome.clone()) {
                    return Err(invalido(format!(
                        "a partição {texto} está em dois nós: {outro} e {nome}"
                    )));
                }
            }
        }
        if let Some((fonte, i)) = todas.into_iter().find(|p| !donos.contains_key(p)) {
            return Err(invalido(format!(
                "a partição {fonte}/p{i} não está em nenhum nó"
            )));
        }
        Ok(Mapa {
            este: nos.este.clone(),
            token: Some(nos.token.clone()),
            totais: totais.clone(),
            donos,
            enderecos: nos
                .mapa
                .iter()
                .map(|(nome, no)| {
                    let enderecos = std::iter::once(&no.endereco).chain(&no.replicas);
                    (nome.clone(), enderecos.cloned().collect())
                })
                .collect(),
        })
    }

    /// O nome deste nó; vazio sem `nos`.
    pub fn este(&self) -> &str {
        &self.este
    }

    /// Se `token` é o dos nós.
    pub fn e_token_dos_nos(&self, token: &str) -> bool {
        self.token.as_deref() == Some(token)
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn totais(&self) -> &BTreeMap<String, u32> {
        &self.totais
    }

    /// Todas as partições do ecossistema, em ordem de (fonte, índice).
    pub fn todas(&self) -> Vec<ParticaoId> {
        self.donos.keys().cloned().collect()
    }

    pub fn locais(&self) -> BTreeSet<ParticaoId> {
        self.donos
            .iter()
            .filter(|(_, dono)| **dono == self.este)
            .map(|(p, _)| p.clone())
            .collect()
    }

    /// O nó dono da partição.
    pub fn dono(&self, particao: &ParticaoId) -> &str {
        &self.donos[particao]
    }

    pub fn local(&self, particao: &ParticaoId) -> bool {
        self.dono(particao) == self.este
    }

    /// O endereço do nó e os das réplicas dele, na ordem em que se tentam.
    pub fn enderecos(&self, no: &str) -> &[String] {
        &self.enderecos[no]
    }
}
