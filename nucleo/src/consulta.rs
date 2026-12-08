//! Profundidade (ARQUITETURA.md, 7; MODELO 10.2 e 10.3): travessia pelas ligações, sempre com orçamento.
//!
//! O propósito é testado antes de atravessar cada ligação: o que só é alcançável por uma ligação fora dele nunca
//! aparece. Quando o orçamento acaba, a resposta diz até onde chegou.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::time::{Duration, Instant};

use crate::acontecimento::Entrada;
use crate::fluxo::Marca;
use crate::vista::Vista;
use crate::vizinhanca::{Filtro, Vizinhanca};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orcamento {
    pub tempo: Duration,
    pub saltos: u32,
    pub entidades: usize,
    /// Quantos acontecimentos atravessados a resposta lista, no máximo.
    pub acontecimentos: usize,
}

impl Default for Orcamento {
    /// O padrão do ROTEIRO (decisão 6): 500 ms, 3 saltos, 10.000 entidades.
    fn default() -> Self {
        Orcamento {
            tempo: Duration::from_millis(500),
            saltos: 3,
            entidades: 10_000,
            acontecimentos: 1_000,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Travessia {
    pub origem: String,
    pub proposito: String,
    pub orcamento: Orcamento,
    /// Só ligações com instante dentro do período, limites incluídos.
    pub desde: Option<i64>,
    pub ate: Option<i64>,
    /// Trazer as entradas dos acontecimentos atravessados (o degrau do detalhe bruto).
    pub detalhe: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interrupcao {
    Tempo,
    Entidades,
}

#[derive(Debug, Default)]
pub struct Resultado {
    /// Entidade -> salto em que foi alcançada (a origem está no salto 0).
    pub entidades: BTreeMap<String, u32>,
    /// Acontecimentos atravessados, na ordem em que foram atravessados.
    pub acontecimentos: Vec<String>,
    /// A lista de acontecimentos foi cortada em `Orcamento::acontecimentos`.
    pub acontecimentos_cortados: bool,
    pub detalhe: Vec<Entrada>,
    pub interrompida: Option<Interrupcao>,
    pub ultimo_salto_completo: u32,
    /// Nenhum acontecimento que o propósito alcança cita a origem, em período nenhum: talvez ela não exista.
    pub origem_sem_ligacoes: bool,
    /// Até onde a vizinhança usada tinha lido o fluxo.
    pub frescor: BTreeMap<(String, u32), Marca>,
}

/// Busca em largura por hiperarcos: de uma entidade, pelos acontecimentos que a citam, às outras entidades deles.
pub fn atravessar(
    eco: &(impl Vista + ?Sized),
    vizinhanca: &Vizinhanca,
    pedido: &Travessia,
) -> io::Result<Resultado> {
    let inicio = Instant::now();
    let orcamento = pedido.orcamento;
    let permitidas = eco.dominio().propositos.get(&pedido.proposito);
    let mut resultado = Resultado {
        frescor: vizinhanca.frescor().clone(),
        ..Resultado::default()
    };
    resultado.entidades.insert(pedido.origem.clone(), 0);
    resultado.origem_sem_ligacoes = !vizinhanca
        .ligacoes_de(&pedido.origem, &Filtro::default())
        .iter()
        .any(|l| permitidas.is_some_and(|p| p.contains(&l.sensibilidade)));
    let filtro = Filtro {
        tipo: None,
        desde: pedido.desde,
        ate: pedido.ate,
    };
    let mut atravessados = HashSet::new();
    let mut fronteira = vec![pedido.origem.clone()];
    for salto in 1..=orcamento.saltos {
        if inicio.elapsed() >= orcamento.tempo {
            resultado.interrompida = Some(Interrupcao::Tempo);
            return Ok(resultado);
        }
        let mut proxima = Vec::new();
        for entidade in &fronteira {
            for ligacao in vizinhanca.ligacoes_de(entidade, &filtro) {
                if inicio.elapsed() >= orcamento.tempo {
                    resultado.interrompida = Some(Interrupcao::Tempo);
                    return Ok(resultado);
                }
                if !permitidas.is_some_and(|p| p.contains(&ligacao.sensibilidade)) {
                    continue;
                }
                if !atravessados.insert(ligacao.acontecimento.clone()) {
                    continue;
                }
                let Some(entrada) = eco.entrada(&ligacao.acontecimento)? else {
                    continue;
                };
                // O detalhe acompanha a lista: o mesmo limite, e entra antes de qualquer interrupção.
                if resultado.acontecimentos.len() < orcamento.acontecimentos {
                    resultado.acontecimentos.push(entrada.id.clone());
                    if pedido.detalhe {
                        resultado.detalhe.push(entrada.clone());
                    }
                } else {
                    resultado.acontecimentos_cortados = true;
                }
                for vizinha in entrada.ligacoes().into_values() {
                    if resultado.entidades.contains_key(&vizinha) {
                        continue;
                    }
                    if resultado.entidades.len() >= orcamento.entidades {
                        resultado.interrompida = Some(Interrupcao::Entidades);
                        return Ok(resultado);
                    }
                    resultado.entidades.insert(vizinha.clone(), salto);
                    proxima.push(vizinha);
                }
            }
        }
        resultado.ultimo_salto_completo = salto;
        if proxima.is_empty() {
            break;
        }
        fronteira = proxima;
    }
    Ok(resultado)
}
