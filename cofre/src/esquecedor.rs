//! O leitor de esquecimento (ARQUITETURA 9.2; MODELO 11.3): um `titular_esquecido` no fluxo destrói as chaves das
//! finalidades listadas. O vencimento de uma retenção esquece sozinho, e o esquecimento fica no registro como
//! acontecimento sem conteúdo: que houve, de quem e com que base, nunca o quê.

use std::collections::BTreeMap;
use std::io;

use nucleo::dominio::AUTOR_DO_COFRE;
use nucleo::{Acontecimento, Decisao, Ecossistema, Leitor, Valor};

use crate::Cofre;

pub struct Esquecedor {
    leitor: Leitor,
}

fn texto(v: &str) -> Valor {
    Valor::Texto { v: v.into() }
}

/// O acontecimento de esquecimento: as finalidades separadas por vírgula, e a base.
pub fn titular_esquecido(
    titular: &str,
    finalidades: &[String],
    base: &str,
    chave: Option<String>,
) -> Acontecimento {
    Acontecimento {
        tipo: "titular_esquecido".into(),
        papeis: BTreeMap::from([("titular".into(), titular.into())]),
        dados: BTreeMap::from([
            ("finalidades".into(), texto(&finalidades.join(","))),
            ("base".into(), texto(base)),
        ]),
        autor: AUTOR_DO_COFRE.into(),
        proposito: "esquecer".into(),
        chave,
    }
}

impl Esquecedor {
    pub fn abrir(eco: &Ecossistema) -> io::Result<Esquecedor> {
        Ok(Esquecedor {
            leitor: Leitor::abrir(eco, "esquecimento")?,
        })
    }

    /// Destrói as chaves de cada `titular_esquecido` do trecho e só então confirma a posição. Destruir de novo o que já
    /// foi destruído não faz nada: reprocessar é seguro.
    pub fn processar_pendentes(
        &mut self,
        eco: &Ecossistema,
        cofre: &Cofre,
        maximo: usize,
    ) -> io::Result<u64> {
        let resultado = self.leitor.entregar(eco, maximo, |entrada| {
            if entrada.tipo != "titular_esquecido" {
                return Ok(());
            }
            let Some(titular) = entrada.papeis.get("titular") else {
                return Ok(());
            };
            let finalidades: Vec<String> = match entrada.dados.get("finalidades") {
                Some(Valor::Texto { v }) => v
                    .split(',')
                    .filter(|f| !f.is_empty())
                    .map(String::from)
                    .collect(),
                _ => Vec::new(),
            };
            cofre.esquecer(titular, &finalidades).map(|_| ())
        });
        match resultado {
            Ok(n) => {
                self.leitor.confirmar()?;
                Ok(n)
            }
            Err(e) => {
                self.leitor.desfazer();
                Err(e)
            }
        }
    }

    pub fn atraso(&self, eco: &Ecossistema) -> u64 {
        self.leitor.atraso(eco)
    }

    /// O fim de uma retenção esquece sozinho. O acontecimento vem antes da destruição e tem chave por (titular,
    /// finalidade): uma queda entre os dois passos é refeita sem segundo registro.
    pub fn vencer(eco: &mut Ecossistema, cofre: &Cofre, agora: i64) -> io::Result<Vec<Decisao>> {
        let mut decisoes = Vec::new();
        for (titular, finalidade) in cofre.vencidas(agora)? {
            let chave = Some(format!("{titular}/vencimento/{finalidade}"));
            let decisao = eco.escrever(&titular_esquecido(
                &titular,
                std::slice::from_ref(&finalidade),
                "retencao_vencida",
                chave,
            ))?;
            if decisao.aceita() {
                cofre.esquecer(&titular, &[finalidade])?;
            }
            decisoes.push(decisao);
        }
        Ok(decisoes)
    }
}
