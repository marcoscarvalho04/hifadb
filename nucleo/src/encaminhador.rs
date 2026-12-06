//! Pedidos ao dono (MODELO 12.2, 12.5; ARQUITETURA 3.5): o leitor que entrega a outras partições o que um
//! acontecimento aceito pediu, e devolve a quem pediu o aceite ou a recusa como acontecimento seu.
//!
//! Ninguém escreve no estado do outro. O dono decide pelas próprias regras; a chave `<id de origem>/pedido/<i>` faz a
//! entrega repetida devolver a mesma decisão, sem segundo efeito.

use std::collections::BTreeMap;
use std::io;

use crate::acontecimento::{Acontecimento, Decisao, Entrada};
use crate::dominio::Pedido;
use crate::ecossistema::Ecossistema;
use crate::fluxo::Leitor;
use crate::valor::Valor;

pub const PROPOSITO_DA_RESPOSTA: &str = "responder_pedido";

pub struct Encaminhador {
    leitor: Leitor,
}

fn texto(v: &str) -> Valor {
    Valor::Texto { v: v.into() }
}

fn autor_de(origem: &Entrada) -> String {
    format!("fonte:{}", origem.fonte)
}

/// O acontecimento do dono, montado a partir do de origem pelo mapeamento declarado.
fn pedido_ao_dono(origem: &Entrada, i: usize, pedido: &Pedido) -> Acontecimento {
    let papeis = pedido
        .papeis
        .iter()
        .filter_map(|(no_dono, na_origem)| {
            origem
                .papeis
                .get(na_origem)
                .map(|e| (no_dono.clone(), e.clone()))
        })
        .collect();
    let mut dados: BTreeMap<String, Valor> = pedido
        .dados
        .iter()
        .filter_map(|(no_dono, na_origem)| {
            origem
                .dados
                .get(na_origem)
                .map(|v| (no_dono.clone(), v.clone()))
        })
        .collect();
    dados.insert("origem".into(), texto(&origem.id));
    Acontecimento {
        tipo: pedido.tipo.clone(),
        papeis,
        dados,
        autor: autor_de(origem),
        proposito: pedido.proposito.clone(),
        chave: Some(format!("{}/pedido/{i}", origem.id)),
    }
}

/// A resposta, na partição de quem pediu: aceite ou recusa, com os papéis do acontecimento de origem.
fn resposta(
    origem: &Entrada,
    i: usize,
    pedido: &Pedido,
    decisao: &Decisao,
) -> Option<Acontecimento> {
    let mut dados = BTreeMap::from([("origem".to_string(), texto(&origem.id))]);
    let tipo = match decisao {
        Decisao::Recusada(recusa) => {
            dados.insert("regra".into(), texto(&recusa.regra));
            pedido.ao_recusar.clone()?
        }
        Decisao::Aceita { id, .. } => {
            if let Some(id) = id {
                dados.insert("aceito".into(), texto(id));
            }
            pedido.ao_aceitar.clone()?
        }
    };
    Some(Acontecimento {
        tipo,
        papeis: origem.papeis.clone(),
        dados,
        autor: autor_de(origem),
        proposito: PROPOSITO_DA_RESPOSTA.into(),
        chave: Some(format!("{}/resposta/{i}", origem.id)),
    })
}

impl Encaminhador {
    pub fn abrir(eco: &Ecossistema) -> io::Result<Encaminhador> {
        Ok(Encaminhador {
            leitor: Leitor::abrir(eco, "encaminhador")?,
        })
    }

    /// Lê até `maximo` entradas por partição, entrega os pedidos aos donos em lote, grava as respostas em lote e só
    /// então confirma a posição. Em erro, a posição volta à última confirmada e o trecho é entregue de novo.
    /// Devolve quantos pedidos foram entregues.
    pub fn processar_pendentes(&mut self, eco: &mut Ecossistema, maximo: usize) -> io::Result<u64> {
        let mut origens = Vec::new();
        let entregues = self.leitor.entregar(eco, maximo, |entrada| {
            if eco
                .dominio
                .tipos
                .get(&entrada.tipo)
                .is_some_and(|t| !t.pedidos.is_empty())
            {
                origens.push(entrada.clone());
            }
            Ok(())
        });
        let resultado = entregues.and_then(|_| encaminhar(eco, &origens));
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
}

fn encaminhar(eco: &mut Ecossistema, origens: &[Entrada]) -> io::Result<u64> {
    let mut declarados = Vec::new();
    let mut pedidos = Vec::new();
    for origem in origens {
        for (i, pedido) in eco.dominio.tipos[&origem.tipo].pedidos.iter().enumerate() {
            pedidos.push(pedido_ao_dono(origem, i, pedido));
            declarados.push((origem, i, pedido.clone()));
        }
    }
    let decisoes = eco.escrever_lote(&pedidos)?;
    let respostas: Vec<Acontecimento> = declarados
        .iter()
        .zip(&decisoes)
        .filter_map(|((origem, i, pedido), decisao)| resposta(origem, *i, pedido, decisao))
        .collect();
    eco.escrever_lote(&respostas)?;
    Ok(pedidos.len() as u64)
}
