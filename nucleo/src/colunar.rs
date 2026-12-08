//! Projeção colunar (MODELO 13; ARQUITETURA 9.1): as afirmações de cada relação juntas, por dia, comprimidas por
//! coluna. A mantém um leitor do fluxo, em segundo plano. Análises leem só ela, nunca o registro, e por isso não
//! disputam a escrita. Ela pode ser reconstruída do registro, e um titular esquecido vira anônimo: os totais
//! permanecem, a linha não diz mais de quem é (MODELO 11.4).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::acontecimento::Entrada;
use crate::fluxo::{Leitor, Marca};
use crate::segmentos::gravar_atomicamente;
use crate::valor::Valor;
use crate::vista::Vista;

const DIA: i64 = 86_400_000;

/// Uma afirmação lida da projeção.
#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub entidade: String,
    pub instante: i64,
    pub valor: Valor,
    /// `<id do acontecimento>#<posição do efeito>`.
    pub efeito: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totais {
    pub soma: i64,
    pub minimo: i64,
    pub maximo: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agregado {
    pub contagem: u64,
    pub por_unidade: BTreeMap<String, Totais>,
}

/// Em que ordem as entidades de um agregado por entidade vêm (spec 46).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ordem {
    #[default]
    Entidade,
    /// Do maior último valor quantia para o menor.
    Valor,
    /// Da maior contagem para a menor.
    Contagem,
}

/// O agregado por entidade de uma relação: o que se quer.
#[derive(Clone, Debug, Default)]
pub struct PorEntidade {
    pub relacao: String,
    pub proposito: String,
    pub desde: Option<i64>,
    pub ate: Option<i64>,
    /// Só as entidades cujo último valor tem esta chave (`Valor::chave`).
    pub valor: Option<String>,
    /// Só estas entidades.
    pub entidades: Option<BTreeSet<String>>,
    pub ordem: Ordem,
    pub maximo: usize,
}

/// Uma entidade no agregado: o último valor, quantas afirmações e o instante da última.
#[derive(Clone, Debug, PartialEq)]
pub struct Vigente {
    pub entidade: String,
    pub ultimo: Valor,
    pub contagem: u64,
    pub instante: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ranking {
    pub entidades: Vec<Vigente>,
    pub cortado: bool,
    /// Quantas entidades passaram nos filtros, também as que ficaram fora do máximo.
    pub total_de_entidades: u64,
    /// Unidade -> soma dos últimos valores quantia das entidades que passaram nos filtros.
    pub soma: BTreeMap<String, i64>,
}

/// Uma quantia vira `[q, unidade]`; o resto fica como `Valor`.
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum Celula {
    Quantia(i64, u32),
    Outro(Valor),
}

/// `colunar/<relação>/<dia>.json`: dicionários e colunas.
#[derive(Default, Serialize, Deserialize)]
struct Segmento {
    entidades: Vec<String>,
    unidades: Vec<String>,
    sensibilidades: Vec<String>,
    efeito: Vec<String>,
    entidade: Vec<u32>,
    /// Delta a partir do instante anterior; o primeiro, a partir de zero.
    instante: Vec<i64>,
    sensibilidade: Vec<u32>,
    valor: Vec<Celula>,
    #[serde(skip)]
    ultimo: i64,
    #[serde(skip)]
    vistos: HashSet<String>,
}

fn indice(dicionario: &mut Vec<String>, item: &str) -> u32 {
    match dicionario.iter().position(|d| d == item) {
        Some(i) => i as u32,
        None => {
            dicionario.push(item.to_string());
            (dicionario.len() - 1) as u32
        }
    }
}

impl Segmento {
    fn ler(caminho: &Path) -> io::Result<Segmento> {
        if !caminho.exists() {
            return Ok(Segmento::default());
        }
        let mut s: Segmento =
            serde_json::from_slice(&fs::read(caminho)?).map_err(io::Error::other)?;
        s.ultimo = s.instante.iter().sum();
        s.vistos = s.efeito.iter().cloned().collect();
        Ok(s)
    }

    fn acrescentar(
        &mut self,
        efeito: String,
        entidade: &str,
        instante: i64,
        sensibilidade: &str,
        valor: &Valor,
    ) {
        let celula = match valor {
            Valor::Quantia { q, u } => Celula::Quantia(*q, indice(&mut self.unidades, u)),
            outro => Celula::Outro(outro.clone()),
        };
        let e = indice(&mut self.entidades, entidade);
        let s = indice(&mut self.sensibilidades, sensibilidade);
        self.vistos.insert(efeito.clone());
        self.efeito.push(efeito);
        self.entidade.push(e);
        self.instante.push(instante - self.ultimo);
        self.ultimo = instante;
        self.sensibilidade.push(s);
        self.valor.push(celula);
    }

    /// Troca o titular por um nome que não diz quem é: no dicionário e em valores que o referenciam.
    fn anonimizar(&mut self, titular: &str) {
        let n = self
            .entidades
            .iter()
            .filter(|e| e.starts_with("anonimo:"))
            .count();
        let anonimo = format!("anonimo:{n}");
        let mut trocou = false;
        if let Some(i) = self.entidades.iter().position(|e| e == titular) {
            self.entidades[i] = anonimo.clone();
            trocou = true;
        }
        for celula in &mut self.valor {
            if let Celula::Outro(Valor::Referencia { v } | Valor::Texto { v }) = celula
                && v == titular
            {
                *v = anonimo.clone();
                trocou = true;
            }
        }
        if trocou && !self.entidades.contains(&anonimo) {
            self.entidades.push(anonimo);
        }
    }

    fn cita(&self, titular: &str) -> bool {
        self.entidades.iter().any(|e| e == titular)
            || self.valor.iter().any(|c| {
                matches!(c, Celula::Outro(Valor::Referencia { v } | Valor::Texto { v }) if v == titular)
            })
    }

    fn linhas(&self) -> impl Iterator<Item = (Linha, &str)> + '_ {
        let mut instante = 0;
        (0..self.efeito.len()).map(move |i| {
            instante += self.instante[i];
            let valor = match &self.valor[i] {
                Celula::Quantia(q, u) => Valor::Quantia {
                    q: *q,
                    u: self.unidades[*u as usize].clone(),
                },
                Celula::Outro(v) => v.clone(),
            };
            let linha = Linha {
                entidade: self.entidades[self.entidade[i] as usize].clone(),
                instante,
                valor,
                efeito: self.efeito[i].clone(),
            };
            (
                linha,
                self.sensibilidades[self.sensibilidade[i] as usize].as_str(),
            )
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Estado {
    esquecidos: BTreeSet<String>,
}

pub struct Colunar {
    leitor: Leitor,
    diretorio: PathBuf,
    estado: Estado,
    /// Propósito -> sensibilidades que ele alcança.
    propositos: HashMap<String, HashSet<String>>,
    colunares: BTreeSet<String>,
    lidos: Cell<u64>,
}

impl Colunar {
    pub fn abrir(eco: &(impl Vista + ?Sized)) -> io::Result<Colunar> {
        let diretorio = eco.diretorio().join("colunar");
        fs::create_dir_all(&diretorio)?;
        let caminho = diretorio.join("estado.json");
        let estado = if caminho.exists() {
            serde_json::from_slice(&fs::read(&caminho)?).map_err(io::Error::other)?
        } else {
            Estado::default()
        };
        Ok(Colunar {
            leitor: Leitor::abrir(eco, "colunar")?,
            diretorio,
            estado,
            propositos: eco.dominio().propositos.clone(),
            colunares: eco
                .dominio()
                .relacoes
                .values()
                .filter(|r| r.colunar())
                .map(|r| r.nome.clone())
                .collect(),
            lidos: Cell::new(0),
        })
    }

    pub fn frescor(&self) -> &BTreeMap<(String, u32), Marca> {
        self.leitor.frescor()
    }

    pub fn atraso(&self, eco: &(impl Vista + ?Sized)) -> u64 {
        self.leitor.atraso(eco)
    }

    /// Quantos arquivos de segmento as análises já abriram.
    pub fn arquivos_lidos(&self) -> u64 {
        self.lidos.get()
    }

    /// Lê até `maximo` entradas por partição, grava os segmentos tocados e só então confirma a posição.
    pub fn processar_pendentes(
        &mut self,
        eco: &(impl Vista + ?Sized),
        maximo: usize,
    ) -> io::Result<u64> {
        let mut entradas = Vec::new();
        let colunares = &self.colunares;
        let resultado = self
            .leitor
            .entregar(eco, maximo, |entrada| {
                let interessa = entrada.tipo == "titular_esquecido"
                    || entrada
                        .efeitos
                        .iter()
                        .any(|(_, r, _)| colunares.contains(r));
                if interessa {
                    entradas.push(entrada.clone());
                }
                Ok(())
            })
            .and_then(|lidas| self.gravar(&entradas).map(|_| lidas));
        match resultado {
            Ok(lidas) => {
                self.leitor.confirmar()?;
                Ok(lidas)
            }
            Err(e) => {
                self.leitor.desfazer();
                let caminho = self.diretorio.join("estado.json");
                if caminho.exists() {
                    self.estado =
                        serde_json::from_slice(&fs::read(&caminho)?).map_err(io::Error::other)?;
                }
                Err(e)
            }
        }
    }

    fn caminho(&self, relacao: &str, dia: i64) -> PathBuf {
        self.diretorio.join(relacao).join(format!("{dia}.json"))
    }

    fn gravar(&mut self, entradas: &[Entrada]) -> io::Result<()> {
        let mut tocados: BTreeMap<(String, i64), Segmento> = BTreeMap::new();
        // O trecho vem partição por partição: os esquecimentos vão por último, depois de todo fato do trecho.
        let (esquecimentos, fatos): (Vec<&Entrada>, Vec<&Entrada>) =
            entradas.iter().partition(|e| e.tipo == "titular_esquecido");
        for entrada in fatos {
            for (posicao, (entidade, relacao, valor)) in entrada.efeitos.iter().enumerate() {
                if !self.colunares.contains(relacao) {
                    continue;
                }
                let dia = entrada.instante.div_euclid(DIA);
                let chave = (relacao.clone(), dia);
                if !tocados.contains_key(&chave) {
                    tocados.insert(chave.clone(), Segmento::ler(&self.caminho(relacao, dia))?);
                }
                let segmento = tocados.get_mut(&chave).expect("acabou de entrar");
                let efeito = format!("{}#{posicao}", entrada.id);
                if segmento.vistos.contains(&efeito) {
                    continue;
                }
                segmento.acrescentar(
                    efeito,
                    entidade,
                    entrada.instante,
                    &entrada.sensibilidade,
                    valor,
                );
                if self.estado.esquecidos.contains(entidade) {
                    segmento.anonimizar(entidade);
                }
                // Um valor que cita um titular já esquecido também entra anônimo.
                if let Valor::Referencia { v } | Valor::Texto { v } = valor
                    && self.estado.esquecidos.contains(v)
                {
                    segmento.anonimizar(v);
                }
            }
        }
        let novos_esquecidos: Vec<String> = esquecimentos
            .iter()
            .filter_map(|e| e.papeis.get("titular").cloned())
            .collect();
        if !novos_esquecidos.is_empty() {
            // Os segmentos no disco e os abertos neste trecho, que ainda não foram gravados.
            let mut todos: BTreeSet<(String, i64)> =
                self.todos_os_segmentos()?.into_iter().collect();
            todos.extend(tocados.keys().cloned());
            for (relacao, dia) in todos {
                let chave = (relacao, dia);
                if !tocados.contains_key(&chave) {
                    let segmento = Segmento::ler(&self.caminho(&chave.0, chave.1))?;
                    if !novos_esquecidos.iter().any(|t| segmento.cita(t)) {
                        continue;
                    }
                    tocados.insert(chave.clone(), segmento);
                }
                let segmento = tocados.get_mut(&chave).expect("presente");
                for titular in &novos_esquecidos {
                    segmento.anonimizar(titular);
                }
            }
        }
        for ((relacao, dia), segmento) in &tocados {
            fs::create_dir_all(self.diretorio.join(relacao))?;
            let conteudo = serde_json::to_vec(segmento).map_err(io::Error::other)?;
            gravar_atomicamente(&self.caminho(relacao, *dia), &conteudo)?;
        }
        if !novos_esquecidos.is_empty() {
            self.estado.esquecidos.extend(novos_esquecidos);
            let conteudo = serde_json::to_vec(&self.estado).map_err(io::Error::other)?;
            gravar_atomicamente(&self.diretorio.join("estado.json"), &conteudo)?;
        }
        Ok(())
    }

    /// (relação, dia) de cada segmento no disco.
    fn todos_os_segmentos(&self) -> io::Result<Vec<(String, i64)>> {
        let mut todos = Vec::new();
        for relacao in &self.colunares {
            todos.extend(
                self.dias(relacao)?
                    .into_iter()
                    .map(|d| (relacao.clone(), d)),
            );
        }
        Ok(todos)
    }

    fn dias(&self, relacao: &str) -> io::Result<Vec<i64>> {
        let pasta = self.diretorio.join(relacao);
        if !pasta.exists() {
            return Ok(Vec::new());
        }
        let mut dias = Vec::new();
        for item in fs::read_dir(pasta)? {
            let nome = item?.file_name().to_string_lossy().into_owned();
            if let Some(dia) = nome.strip_suffix(".json").and_then(|d| d.parse().ok()) {
                dias.push(dia);
            }
        }
        dias.sort();
        Ok(dias)
    }

    /// As afirmações da relação com instante em `[desde, ate)` que o propósito alcança. Abre só os dias do período.
    pub fn linhas(
        &self,
        relacao: &str,
        proposito: &str,
        desde: i64,
        ate: i64,
    ) -> io::Result<Vec<Linha>> {
        let alcancadas = self.propositos.get(proposito);
        let mut linhas = Vec::new();
        if ate <= desde {
            return Ok(linhas);
        }
        let (primeiro, ultimo) = (desde.div_euclid(DIA), (ate - 1).div_euclid(DIA));
        for dia in self.dias(relacao)? {
            if dia < primeiro || dia > ultimo {
                continue;
            }
            let segmento = Segmento::ler(&self.caminho(relacao, dia))?;
            self.lidos.set(self.lidos.get() + 1);
            for (linha, sensibilidade) in segmento.linhas() {
                let alcanca = alcancadas.is_some_and(|s| s.contains(sensibilidade));
                if alcanca && linha.instante >= desde && linha.instante < ate {
                    linhas.push(linha);
                }
            }
        }
        Ok(linhas)
    }

    /// Se a relação está na projeção (perfil `quente_pontual` ou `historico_analitico`).
    pub fn tem(&self, relacao: &str) -> bool {
        self.colunares.contains(relacao)
    }

    /// Por entidade, o último valor da relação e quantas afirmações ela teve, filtrado, ordenado e somado. Um titular
    /// esquecido virou anônimo e não entra.
    pub fn por_entidade(&self, pedido: &PorEntidade) -> io::Result<Ranking> {
        let (desde, ate) = (
            pedido.desde.unwrap_or(i64::MIN),
            pedido.ate.unwrap_or(i64::MAX),
        );
        let mut vigentes: BTreeMap<String, Vigente> = BTreeMap::new();
        for linha in self.linhas(&pedido.relacao, &pedido.proposito, desde, ate)? {
            if linha.entidade.starts_with("anonimo:") {
                continue;
            }
            match vigentes.get_mut(&linha.entidade) {
                Some(v) => {
                    v.contagem += 1;
                    if linha.instante >= v.instante {
                        v.instante = linha.instante;
                        v.ultimo = linha.valor;
                    }
                }
                None => {
                    vigentes.insert(
                        linha.entidade.clone(),
                        Vigente {
                            entidade: linha.entidade,
                            ultimo: linha.valor,
                            contagem: 1,
                            instante: linha.instante,
                        },
                    );
                }
            }
        }
        let mut lista: Vec<Vigente> = vigentes
            .into_values()
            .filter(|v| {
                pedido
                    .entidades
                    .as_ref()
                    .is_none_or(|e| e.contains(&v.entidade))
                    && pedido
                        .valor
                        .as_ref()
                        .is_none_or(|valor| v.ultimo.chave().as_ref() == Some(valor))
            })
            .collect();
        let mut ranking = Ranking {
            total_de_entidades: lista.len() as u64,
            ..Ranking::default()
        };
        for v in &lista {
            if let Valor::Quantia { q, u } = &v.ultimo {
                *ranking.soma.entry(u.clone()).or_default() += q;
            }
        }
        let quantia = |v: &Vigente| match v.ultimo {
            Valor::Quantia { q, .. } => q,
            _ => i64::MIN,
        };
        match pedido.ordem {
            Ordem::Entidade => {}
            Ordem::Valor => lista.sort_by_key(|v| std::cmp::Reverse(quantia(v))),
            Ordem::Contagem => lista.sort_by_key(|v| std::cmp::Reverse(v.contagem)),
        }
        ranking.cortado = lista.len() > pedido.maximo;
        lista.truncate(pedido.maximo);
        ranking.entidades = lista;
        Ok(ranking)
    }

    /// Contagem do período e, por unidade, soma, mínimo e máximo das quantias.
    pub fn agregar(
        &self,
        relacao: &str,
        proposito: &str,
        desde: i64,
        ate: i64,
    ) -> io::Result<Agregado> {
        let mut agregado = Agregado::default();
        for linha in self.linhas(relacao, proposito, desde, ate)? {
            agregado.contagem += 1;
            if let Valor::Quantia { q, u } = linha.valor {
                let totais = agregado.por_unidade.entry(u).or_insert(Totais {
                    soma: 0,
                    minimo: q,
                    maximo: q,
                });
                totais.soma += q;
                totais.minimo = totais.minimo.min(q);
                totais.maximo = totais.maximo.max(q);
            }
        }
        Ok(agregado)
    }
}
