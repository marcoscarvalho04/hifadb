//! Profundidade (ARQUITETURA.md, 7; MODELO 10.2 e 10.3): travessia pelas ligações, sempre com orçamento.
//!
//! O propósito é testado antes de atravessar cada ligação: o que só é alcançável por uma ligação fora dele nunca
//! aparece. Quando o orçamento acaba, a resposta diz até onde chegou.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::time::{Duration, Instant};

use crate::acontecimento::Entrada;
use crate::fluxo::Marca;
use crate::valor::Valor;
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
    /// Mais origens, além de `origem` (spec 48); todas no salto 0.
    pub origens: Vec<String>,
    pub proposito: String,
    pub orcamento: Orcamento,
    /// Só ligações com instante dentro do período, limites incluídos.
    pub desde: Option<i64>,
    pub ate: Option<i64>,
    /// Trazer as entradas dos acontecimentos atravessados (o degrau do detalhe bruto).
    pub detalhe: bool,
    /// Só acontecimentos destes tipos (vazio é todos).
    pub tipos: Vec<String>,
    /// Só acontecimentos que também citam esta entidade.
    pub com: Option<String>,
    /// Quantos atravessados a lista pula: a página começa depois deles.
    pub pular: usize,
    pub agrupar: Option<Agrupamento>,
    /// Só acontecimentos em que cada dado tem a chave pedida (spec 49).
    pub onde: BTreeMap<String, String>,
    /// Só acontecimentos em que cada dado existe e tem outra chave.
    pub exceto: BTreeMap<String, String>,
    /// Quantos grupos vêm, no máximo (0 é o padrão, 100).
    pub maximo_de_grupos: usize,
}

/// Pelo que agrupar os atravessados (spec 45).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chave {
    /// A entidade no papel (ou na referência dos dados) com esse nome.
    Papel(String),
    /// O valor do dado com esse nome.
    Dado(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agrupamento {
    pub por: Chave,
    /// O dado quantia a somar em cada grupo.
    pub somar: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grupo {
    pub chave: String,
    pub contagem: u64,
    /// Unidade -> soma.
    pub soma: BTreeMap<String, i64>,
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
    /// As origens que nenhum acontecimento alcançável pelo propósito cita.
    pub origens_sem_ligacoes: Vec<String>,
    /// Quantos acontecimentos passaram pelos filtros, também os fora da página.
    pub atravessados: usize,
    /// O `pular` da página seguinte, quando há mais atravessados que a página.
    pub proximo: Option<usize>,
    /// Com `agrupar`: os grupos em ordem, até `maximo_de_grupos`.
    pub grupos: Vec<Grupo>,
    pub grupos_cortados: bool,
    /// Até onde a vizinhança usada tinha lido o fluxo.
    pub frescor: BTreeMap<(String, u32), Marca>,
}

fn agrupar(grupos: &mut BTreeMap<String, Grupo>, agrupamento: &Agrupamento, entrada: &Entrada) {
    let chave = match &agrupamento.por {
        Chave::Papel(p) => entrada.ligacoes().remove(p),
        Chave::Dado(d) => entrada.dados.get(d).and_then(Valor::chave),
    };
    let Some(chave) = chave else {
        return;
    };
    let grupo = grupos.entry(chave.clone()).or_insert_with(|| Grupo {
        chave,
        ..Grupo::default()
    });
    grupo.contagem += 1;
    if let Some(d) = &agrupamento.somar
        && let Some(Valor::Quantia { q, u }) = entrada.dados.get(d)
    {
        *grupo.soma.entry(u.clone()).or_default() += q;
    }
}

/// Os grupos em ordem: pela maior soma (com `somar`) ou pela maior contagem; empate pela chave.
fn ordenar(grupos: BTreeMap<String, Grupo>, somar: bool, maximo: usize) -> (Vec<Grupo>, bool) {
    let mut lista: Vec<Grupo> = grupos.into_values().collect();
    let maior = |g: &Grupo| g.soma.values().copied().max().unwrap_or(0);
    lista.sort_by(|a, b| {
        let peso = if somar {
            maior(b).cmp(&maior(a))
        } else {
            b.contagem.cmp(&a.contagem)
        };
        peso.then(a.chave.cmp(&b.chave))
    });
    let cortados = lista.len() > maximo;
    lista.truncate(maximo);
    (lista, cortados)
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
    let mut origens: Vec<String> = Vec::new();
    for o in std::iter::once(&pedido.origem).chain(&pedido.origens) {
        if !o.is_empty() && !origens.contains(o) {
            origens.push(o.clone());
        }
    }
    for o in &origens {
        resultado.entidades.insert(o.clone(), 0);
        let citada = vizinhanca
            .ligacoes_de(o, &Filtro::default())
            .iter()
            .any(|l| permitidas.is_some_and(|p| p.contains(&l.sensibilidade)));
        if !citada {
            resultado.origens_sem_ligacoes.push(o.clone());
        }
    }
    resultado.origem_sem_ligacoes = resultado.origens_sem_ligacoes.len() == origens.len();
    let filtro = Filtro {
        tipo: None,
        desde: pedido.desde,
        ate: pedido.ate,
    };
    // `com`: os acontecimentos que citam a entidade, pela vizinhança, antes de ler qualquer entrada.
    let citam_com: Option<HashSet<String>> = pedido.com.as_ref().map(|com| {
        vizinhanca
            .ligacoes_de(com, &filtro)
            .into_iter()
            .map(|l| l.acontecimento)
            .collect()
    });
    let mut tipos = pedido.tipos.clone();
    tipos.sort();
    tipos.dedup();
    let ligacoes_de = |entidade: &str| -> Vec<crate::vizinhanca::Ligacao> {
        if tipos.is_empty() {
            return vizinhanca.ligacoes_de(entidade, &filtro);
        }
        tipos
            .iter()
            .flat_map(|t| {
                let f = Filtro {
                    tipo: Some(t.clone()),
                    ..filtro.clone()
                };
                vizinhanca.ligacoes_de(entidade, &f)
            })
            .collect()
    };
    let mut grupos: BTreeMap<String, Grupo> = BTreeMap::new();
    let mut vistos = 0usize;
    let maximo_de_grupos = if pedido.maximo_de_grupos == 0 {
        100
    } else {
        pedido.maximo_de_grupos
    };
    let fechar = |resultado: &mut Resultado, grupos: BTreeMap<String, Grupo>, vistos: usize| {
        resultado.atravessados = vistos;
        let fim_da_pagina = pedido.pular + orcamento.acontecimentos;
        if vistos > fim_da_pagina {
            resultado.proximo = Some(fim_da_pagina);
        }
        if let Some(a) = &pedido.agrupar {
            (resultado.grupos, resultado.grupos_cortados) =
                ordenar(grupos, a.somar.is_some(), maximo_de_grupos);
        }
    };
    let mut atravessados = HashSet::new();
    let mut fronteira = origens;
    for salto in 1..=orcamento.saltos {
        if inicio.elapsed() >= orcamento.tempo {
            resultado.interrompida = Some(Interrupcao::Tempo);
            fechar(&mut resultado, grupos, vistos);
            return Ok(resultado);
        }
        let mut proxima = Vec::new();
        for entidade in &fronteira {
            for ligacao in ligacoes_de(entidade) {
                if inicio.elapsed() >= orcamento.tempo {
                    resultado.interrompida = Some(Interrupcao::Tempo);
                    fechar(&mut resultado, grupos, vistos);
                    return Ok(resultado);
                }
                if !permitidas.is_some_and(|p| p.contains(&ligacao.sensibilidade)) {
                    continue;
                }
                if citam_com
                    .as_ref()
                    .is_some_and(|c| !c.contains(&ligacao.acontecimento))
                {
                    continue;
                }
                if !atravessados.insert(ligacao.acontecimento.clone()) {
                    continue;
                }
                let Some(entrada) = eco.entrada(&ligacao.acontecimento)? else {
                    continue;
                };
                let chave = |d: &String| entrada.dados.get(d).and_then(Valor::chave);
                let passa = pedido
                    .onde
                    .iter()
                    .all(|(d, v)| chave(d).as_ref() == Some(v))
                    && pedido
                        .exceto
                        .iter()
                        .all(|(d, v)| chave(d).is_some_and(|c| &c != v));
                if !passa {
                    continue;
                }
                vistos += 1;
                if let Some(a) = &pedido.agrupar {
                    agrupar(&mut grupos, a, &entrada);
                }
                // A página: depois dos `pular` primeiros, até `acontecimentos`. O detalhe acompanha a lista, e entra
                // antes de qualquer interrupção.
                if vistos > pedido.pular {
                    if resultado.acontecimentos.len() < orcamento.acontecimentos {
                        resultado.acontecimentos.push(entrada.id.clone());
                        if pedido.detalhe {
                            resultado.detalhe.push(entrada.clone());
                        }
                    } else {
                        resultado.acontecimentos_cortados = true;
                    }
                }
                for vizinha in entrada.ligacoes().into_values() {
                    if resultado.entidades.contains_key(&vizinha) {
                        continue;
                    }
                    if resultado.entidades.len() >= orcamento.entidades {
                        resultado.interrompida = Some(Interrupcao::Entidades);
                        fechar(&mut resultado, grupos, vistos);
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
    fechar(&mut resultado, grupos, vistos);
    Ok(resultado)
}
