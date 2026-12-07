//! Que partição fica em que nó (spec 25). Todos os nós recebem o mesmo mapa; cada um decide só as suas partições e
//! leva o resto ao nó dono.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use nucleo::gravar_atomicamente;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct No {
    pub endereco: String,
    /// `"<fonte>/p<i>"`.
    pub particoes: Vec<String>,
    /// Endereços das réplicas do nó, tentados depois de `endereco`: depois de uma troca de decisor, é numa delas que
    /// o nó decide (spec 29).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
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
    /// 0 é o da configuração; cada partição movida soma um (spec 38).
    versao: u64,
    /// O mapa como veio, para gravar e mandar a outros nós.
    nos: BTreeMap<String, No>,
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
                versao: 0,
                nos: BTreeMap::new(),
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
            versao: 0,
            nos: nos.mapa.clone(),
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

    /// O mesmo nó, com outro mapa e outra versão (spec 38). O mapa passa pelas mesmas conferências da configuração.
    pub fn com(&self, versao: u64, mapa: BTreeMap<String, No>) -> io::Result<Mapa> {
        let nos = Nos {
            este: self.este.clone(),
            token: self.token.clone().unwrap_or_default(),
            mapa,
        };
        let mut novo = Mapa::novo(Some(&nos), &self.totais)?;
        novo.versao = versao;
        Ok(novo)
    }

    pub fn versao(&self) -> u64 {
        self.versao
    }

    /// O mapa como foi dado: nome do nó -> endereço, partições e réplicas.
    pub fn nos(&self) -> &BTreeMap<String, No> {
        &self.nos
    }

    /// O mapa com a partição no nó `para`, fora do dono de agora.
    pub fn movendo(&self, particao: &ParticaoId, para: &str) -> BTreeMap<String, No> {
        let texto = format!("{}/p{}", particao.0, particao.1);
        let mut nos = self.nos.clone();
        for no in nos.values_mut() {
            no.particoes.retain(|p| *p != texto);
        }
        if let Some(destino) = nos.get_mut(para) {
            destino.particoes.push(texto);
            destino.particoes.sort();
        }
        nos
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

/// O que está gravado em `<diretorio>/mapa.json` (spec 38).
#[derive(Serialize, Deserialize)]
struct Gravado {
    versao: u64,
    mapa: BTreeMap<String, No>,
}

/// O mapa vigente do nó: o da configuração, ou o último adotado, que fica gravado no diretório (spec 38).
pub struct Vigente {
    atual: RwLock<Arc<Mapa>>,
    arquivo: PathBuf,
}

impl Vigente {
    /// O mapa da configuração, trocado pelo gravado no diretório quando este é de versão maior.
    pub fn abrir(da_configuracao: Mapa, diretorio: &Path) -> io::Result<Vigente> {
        let arquivo = diretorio.join("mapa.json");
        let mut atual = da_configuracao;
        if atual.token.is_some() && arquivo.exists() {
            let gravado: Gravado = serde_json::from_slice(&std::fs::read(&arquivo)?)
                .map_err(|e| invalido(format!("{}: {e}", arquivo.display())))?;
            if gravado.versao > atual.versao {
                atual = atual.com(gravado.versao, gravado.mapa)?;
            }
        }
        Ok(Vigente {
            atual: RwLock::new(Arc::new(atual)),
            arquivo,
        })
    }

    pub fn atual(&self) -> Arc<Mapa> {
        Arc::clone(&self.atual.read().expect("o mapa não fica envenenado"))
    }

    /// Adota o mapa se a versão é maior que a vigente: grava e troca. Devolve o mapa de antes, ou `None` se a versão
    /// não é maior e nada mudou.
    pub fn adotar(&self, versao: u64, mapa: BTreeMap<String, No>) -> io::Result<Option<Arc<Mapa>>> {
        let mut atual = self.atual.write().expect("o mapa não fica envenenado");
        if versao <= atual.versao {
            return Ok(None);
        }
        let novo = atual.com(versao, mapa)?;
        if let Some(pai) = self.arquivo.parent() {
            std::fs::create_dir_all(pai)?;
        }
        let gravado = Gravado {
            versao,
            mapa: novo.nos.clone(),
        };
        gravar_atomicamente(
            &self.arquivo,
            &serde_json::to_vec_pretty(&gravado).map_err(io::Error::other)?,
        )?;
        Ok(Some(std::mem::replace(&mut *atual, Arc::new(novo))))
    }
}
