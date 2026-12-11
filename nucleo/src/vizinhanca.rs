//! Vizinhança (ARQUITETURA.md, 6 e 6.1): o sentido de volta das ligações, mantido por um leitor do fluxo.
//!
//! O acontecimento é um hiperarco: liga todas as entidades dos seus papéis e das referências nos seus dados. O sentido
//! de ida está na própria entrada; o de volta (da entidade para os acontecimentos que a citam) vive aqui, gravado na
//! parte da entidade e fatiado por tipo e por instante, para um supernó não ser lido inteiro.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::acontecimento::Entrada;
use crate::arquivos::cortar_linha_incompleta;
use crate::dominio::especie_de;
use crate::ecossistema::indice_da_particao;
use crate::fluxo::{Leitor, Marca};
use crate::vista::Vista;

/// Um acontecimento que cita a entidade, visto a partir dela.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ligacao {
    pub acontecimento: String,
    pub tipo: String,
    pub papel: String,
    pub instante: i64,
    pub sensibilidade: String,
}

/// Uma linha de `vizinhanca/v<i>.jsonl`.
#[derive(Serialize, Deserialize)]
struct Linha {
    entidade: String,
    #[serde(flatten)]
    ligacao: Ligacao,
}

/// Que fatia das ligações de uma entidade se quer. Vazio é tudo.
#[derive(Clone, Debug, Default)]
pub struct Filtro {
    pub tipo: Option<String>,
    /// Instantes de e até, inclusive.
    pub desde: Option<i64>,
    pub ate: Option<i64>,
}

pub struct Vizinhanca {
    leitor: Leitor,
    diretorio: PathBuf,
    arquivos: Vec<File>,
    /// entidade -> tipo -> ligações em ordem de instante.
    por_entidade: HashMap<String, BTreeMap<String, Vec<Ligacao>>>,
    vistas: HashSet<(String, String, String)>,
    examinadas: Cell<u64>,
}

impl Vizinhanca {
    /// Abre a vizinhança com `partes` arquivos, lendo as ligações já gravadas. Não processa o fluxo: isso é
    /// `processar_pendentes`.
    pub fn abrir(eco: &(impl Vista + ?Sized), partes: u32) -> io::Result<Vizinhanca> {
        let leitor = Leitor::abrir(eco, "vizinhanca")?;
        let diretorio = eco.diretorio().join("vizinhanca");
        fs::create_dir_all(&diretorio)?;
        let mut vizinhanca = Vizinhanca {
            leitor,
            diretorio,
            arquivos: Vec::new(),
            por_entidade: HashMap::new(),
            vistas: HashSet::new(),
            examinadas: Cell::new(0),
        };
        for parte in 0..partes {
            let caminho = vizinhanca.diretorio.join(format!("v{parte}.jsonl"));
            if caminho.exists() {
                cortar_linha_incompleta(&caminho)?;
                for linha in BufReader::new(File::open(&caminho)?).lines() {
                    let linha = linha?;
                    if linha.trim().is_empty() {
                        continue;
                    }
                    // Uma linha final cortada por queda é descartada: o leitor a entrega de novo.
                    let Ok(linha) = serde_json::from_str::<Linha>(&linha) else {
                        continue;
                    };
                    vizinhanca.indexar(linha.entidade, linha.ligacao);
                }
            }
            let arquivo = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&caminho)?;
            vizinhanca.arquivos.push(arquivo);
        }
        Ok(vizinhanca)
    }

    /// Lê o fluxo até `maximo` entradas por partição, grava as ligações de volta, sincroniza e só então grava a
    /// posição do leitor. Se gravar as ligações falha, o leitor volta à última posição confirmada, e o trecho é
    /// entregue de novo na próxima chamada.
    pub fn processar_pendentes(
        &mut self,
        eco: &(impl Vista + ?Sized),
        maximo: usize,
    ) -> io::Result<u64> {
        let resultado = self.processar(eco, maximo);
        if resultado.is_err() {
            self.leitor.desfazer();
        }
        resultado
    }

    fn processar(&mut self, eco: &(impl Vista + ?Sized), maximo: usize) -> io::Result<u64> {
        let mut novas: Vec<(String, Ligacao)> = Vec::new();
        let resultado = self.leitor.entregar(eco, maximo, |entrada: &Entrada| {
            for (papel, entidade) in entrada.ligacoes() {
                let ligacao = Ligacao {
                    acontecimento: entrada.id.clone(),
                    tipo: entrada.tipo.clone(),
                    papel,
                    instante: entrada.instante,
                    sensibilidade: entrada.sensibilidade.clone(),
                };
                novas.push((entidade, ligacao));
            }
            Ok(())
        });
        // Grava tudo, sincroniza, e só então põe em memória: o que a memória mostra está no disco.
        let partes = self.arquivos.len() as u32;
        let mut por_parte: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        let mut gravadas = Vec::new();
        for (entidade, ligacao) in novas {
            let chave = (
                entidade.clone(),
                ligacao.acontecimento.clone(),
                ligacao.papel.clone(),
            );
            if self.vistas.contains(&chave) {
                continue;
            }
            let parte = indice_da_particao(&entidade, partes) as usize;
            let linha = Linha {
                entidade: entidade.clone(),
                ligacao: ligacao.clone(),
            };
            let texto = por_parte.entry(parte).or_default();
            serde_json::to_writer(&mut *texto, &linha).map_err(io::Error::other)?;
            texto.push(b'\n');
            gravadas.push((entidade, ligacao));
        }
        for (parte, texto) in &por_parte {
            self.arquivos[*parte].write_all(texto)?;
            self.arquivos[*parte].sync_data()?;
        }
        for (entidade, ligacao) in gravadas {
            self.indexar(entidade, ligacao);
        }
        self.leitor.confirmar()?;
        resultado
    }

    fn indexar(&mut self, entidade: String, ligacao: Ligacao) {
        let chave = (
            entidade.clone(),
            ligacao.acontecimento.clone(),
            ligacao.papel.clone(),
        );
        if !self.vistas.insert(chave) {
            return;
        }
        let fatia = self
            .por_entidade
            .entry(entidade)
            .or_default()
            .entry(ligacao.tipo.clone())
            .or_default();
        // Partições diferentes podem entregar instantes fora de ordem; a fatia continua ordenada.
        let i = fatia.partition_point(|l| l.instante <= ligacao.instante);
        fatia.insert(i, ligacao);
    }

    /// As ligações de volta da entidade na fatia pedida, em ordem de tipo e instante.
    pub fn ligacoes_de(&self, entidade: &str, filtro: &Filtro) -> Vec<Ligacao> {
        let Some(tipos) = self.por_entidade.get(entidade) else {
            return Vec::new();
        };
        let fatias: Vec<&Vec<Ligacao>> = match &filtro.tipo {
            Some(tipo) => tipos.get(tipo).into_iter().collect(),
            None => tipos.values().collect(),
        };
        let mut resultado = Vec::new();
        for fatia in fatias {
            let inicio = filtro
                .desde
                .map_or(0, |d| fatia.partition_point(|l| l.instante < d));
            for ligacao in &fatia[inicio..] {
                self.examinadas.set(self.examinadas.get() + 1);
                if filtro.ate.is_some_and(|a| ligacao.instante > a) {
                    break;
                }
                resultado.push(ligacao.clone());
            }
        }
        resultado
    }

    /// Quantas ligações da entidade as sensibilidades `alcancadas` permitem (sem `alcancadas`, nenhuma).
    fn alcancaveis(&self, entidade: &str, alcancadas: Option<&HashSet<String>>) -> u64 {
        let Some(alcancadas) = alcancadas else {
            return 0;
        };
        self.por_entidade.get(entidade).map_or(0, |tipos| {
            tipos
                .values()
                .flatten()
                .filter(|l| alcancadas.contains(&l.sensibilidade))
                .count() as u64
        })
    }

    /// Espécie -> quantas entidades têm ao menos uma ligação que as sensibilidades `alcancadas` permitem (spec 56).
    pub fn especies(&self, alcancadas: Option<&HashSet<String>>) -> BTreeMap<String, u64> {
        let mut contagem = BTreeMap::new();
        for entidade in self.por_entidade.keys() {
            if self.alcancaveis(entidade, alcancadas) > 0 {
                *contagem
                    .entry(especie_de(entidade).to_string())
                    .or_insert(0) += 1;
            }
        }
        contagem
    }

    /// As entidades da espécie depois de `depois`, em ordem de identificador, com as ligações alcançáveis de cada uma;
    /// e a última da página, se há mais (spec 56).
    pub fn entidades(
        &self,
        especie: &str,
        alcancadas: Option<&HashSet<String>>,
        depois: Option<&str>,
        maximo: usize,
    ) -> (Vec<(String, u64)>, Option<String>) {
        let mut todas: Vec<(&String, u64)> = self
            .por_entidade
            .keys()
            .filter(|e| especie_de(e) == especie && depois.is_none_or(|d| e.as_str() > d))
            .map(|e| (e, self.alcancaveis(e, alcancadas)))
            .filter(|(_, n)| *n > 0)
            .collect();
        todas.sort();
        let mais = todas.len() > maximo;
        let pagina: Vec<(String, u64)> = todas
            .into_iter()
            .take(maximo)
            .map(|(e, n)| (e.clone(), n))
            .collect();
        let proximo = if mais {
            pagina.last().map(|(e, _)| e.clone())
        } else {
            None
        };
        (pagina, proximo)
    }

    /// O predicado "aparece num acontecimento junto de `com`", pelas ligações que as sensibilidades `alcancadas`
    /// permitem, sem ler entrada nenhuma (spec 48).
    pub fn junto_de<'a>(
        &'a self,
        com: &str,
        alcancadas: Option<&'a HashSet<String>>,
    ) -> impl Fn(&str) -> bool + 'a {
        let permitida = move |l: &Ligacao| alcancadas.is_some_and(|a| a.contains(&l.sensibilidade));
        let de_com: HashSet<String> = self
            .ligacoes_de(com, &Filtro::default())
            .into_iter()
            .filter(|l| permitida(l))
            .map(|l| l.acontecimento)
            .collect();
        move |entidade: &str| {
            !de_com.is_empty()
                && self
                    .ligacoes_de(entidade, &Filtro::default())
                    .iter()
                    .any(|l| permitida(l) && de_com.contains(&l.acontecimento))
        }
    }

    /// Quantas ligações as consultas examinaram (spec 12, C10).
    pub fn ligacoes_examinadas(&self) -> u64 {
        self.examinadas.get()
    }

    pub fn frescor(&self) -> &BTreeMap<(String, u32), Marca> {
        self.leitor.frescor()
    }

    pub fn atraso(&self, eco: &(impl Vista + ?Sized)) -> u64 {
        self.leitor.atraso(eco)
    }
}
