//! A fotografia de uma partição (ARQUITETURA.md, 4.1): só o que é quente, nunca o histórico.
//!
//! O registro continua sendo a verdade. Uma fotografia ausente, truncada ou de outra partição é descartada, e a
//! partição relê o registro inteiro: perde tempo, nunca dado.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::acontecimento::{Acontecimento, Efeito};
use crate::segmentos::gravar_atomicamente;
use crate::valor::Valor;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ValorVigente {
    pub entidade: String,
    pub relacao: String,
    pub valor: Valor,
    pub instante: i64,
    pub acontecimento: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrazoPendente {
    pub vence_em: i64,
    pub ordem: u64,
    pub acontecimento: Acontecimento,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChaveAceita {
    pub chave: String,
    pub acontecimento: String,
    pub instante: i64,
    pub efeitos: Vec<Efeito>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fotografia {
    pub fonte: String,
    pub indice: u32,
    /// A fotografia vale até esta posição do registro, inclusive.
    pub posicao: u64,
    pub ultimo_instante: i64,
    pub estado: Vec<ValorVigente>,
    pub prazos: Vec<PrazoPendente>,
    pub proximo_prazo: u64,
    pub chaves: Vec<ChaveAceita>,
}

impl Fotografia {
    pub fn gravar(&self, caminho: &Path) -> io::Result<()> {
        gravar_atomicamente(
            caminho,
            &serde_json::to_vec(self).map_err(io::Error::other)?,
        )
    }

    /// `None` se não há fotografia válida desta partição, que alcance no máximo `total` entradas.
    pub fn ler(caminho: &Path, fonte: &str, indice: u32, total: u64) -> Option<Fotografia> {
        let texto = fs::read_to_string(caminho).ok()?;
        let fotografia: Fotografia = serde_json::from_str(&texto).ok()?;
        (fotografia.fonte == fonte && fotografia.indice == indice && fotografia.posicao <= total)
            .then_some(fotografia)
    }
}
