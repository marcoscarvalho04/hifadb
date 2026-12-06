//! Uma partição: decisor único, estado com histórico, registro JSONL (ARQUITETURA.md, seções 3 e 4).

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

use crate::acontecimento::{Acontecimento, Decisao, Entrada};
use crate::dominio::Dominio;
use crate::ecossistema::indice_da_particao;
use crate::regras::decidir;
use crate::valor::Valor;

/// Um acontecimento de prazo agendado: vence em `vence_em`; `ordem` desempata.
struct Prazo {
    vence_em: i64,
    ordem: u64,
    acontecimento: Acontecimento,
}

/// [(instante, valor, acontecimento)], em ordem de instante.
type Historico = Vec<(i64, Valor, String)>;

pub struct Particao {
    pub fonte: String,
    pub indice: u32,
    total: u32,
    caminho: PathBuf,
    arquivo: File,
    estado: HashMap<(String, String), Historico>,
    ligacoes: HashMap<String, BTreeMap<String, String>>,
    idempotencia: HashMap<String, Decisao>,
    registro: Vec<Entrada>,
    prazos: Vec<Prazo>,
    proximo_prazo: u64,
}

impl Particao {
    /// Abre a partição e reconstrói o estado aplicando o registro, sem decidir de novo.
    pub fn abrir(
        dominio: &Dominio,
        fonte: &str,
        indice: u32,
        total: u32,
        caminho: PathBuf,
    ) -> io::Result<Self> {
        if let Some(pai) = caminho.parent() {
            fs::create_dir_all(pai)?;
        }
        let existentes = if caminho.exists() {
            ler_registro(&caminho)?
        } else {
            Vec::new()
        };
        let arquivo = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&caminho)?;
        let mut particao = Particao {
            fonte: fonte.to_string(),
            indice,
            total,
            caminho,
            arquivo,
            estado: HashMap::new(),
            ligacoes: HashMap::new(),
            idempotencia: HashMap::new(),
            registro: Vec::new(),
            prazos: Vec::new(),
            proximo_prazo: 0,
        };
        for entrada in existentes {
            particao.aplicar(dominio, entrada);
        }
        Ok(particao)
    }

    pub fn caminho(&self) -> &PathBuf {
        &self.caminho
    }

    // ---------- leitura (superfície) ----------

    pub fn ler(&self, entidade: &str, relacao: &str) -> Option<Valor> {
        self.historico(entidade, relacao)
            .last()
            .map(|(_, valor, _)| valor.clone())
    }

    pub fn ler_em(&self, entidade: &str, relacao: &str, instante: i64) -> Option<Valor> {
        self.historico(entidade, relacao)
            .iter()
            .take_while(|(momento, _, _)| *momento <= instante)
            .last()
            .map(|(_, valor, _)| valor.clone())
    }

    /// O acontecimento que produziu o valor vigente.
    pub fn origem_de(&self, entidade: &str, relacao: &str) -> Option<&str> {
        self.historico(entidade, relacao)
            .last()
            .map(|(_, _, id)| id.as_str())
    }

    pub fn ligacoes_de(&self, acontecimento_id: &str) -> BTreeMap<String, String> {
        self.ligacoes
            .get(acontecimento_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn registro(&self) -> &[Entrada] {
        &self.registro
    }

    fn historico(&self, entidade: &str, relacao: &str) -> &[(i64, Valor, String)] {
        self.estado
            .get(&(entidade.to_string(), relacao.to_string()))
            .map_or(&[], Vec::as_slice)
    }

    // ---------- escrita ----------

    pub fn simular(&self, dominio: &Dominio, acontecimento: &Acontecimento) -> Decisao {
        if let Some(decisao) = acontecimento
            .chave
            .as_ref()
            .and_then(|c| self.idempotencia.get(c))
        {
            return decisao.clone();
        }
        self.decidir(dominio, acontecimento)
    }

    /// Só devolve "aceita" depois de a entrada estar sincronizada com o disco.
    pub fn escrever(
        &mut self,
        dominio: &Dominio,
        acontecimento: &Acontecimento,
        relogio: &mut dyn FnMut() -> i64,
    ) -> io::Result<Decisao> {
        if let Some(decisao) = acontecimento
            .chave
            .as_ref()
            .and_then(|c| self.idempotencia.get(c))
        {
            return Ok(decisao.clone());
        }
        let mut decisao = self.decidir(dominio, acontecimento);
        if let Decisao::Aceita { id, efeitos } = &mut decisao {
            let tipo = &dominio.tipos[&acontecimento.tipo];
            let entrada = Entrada {
                id: format!(
                    "{}/p{}/{}",
                    self.fonte,
                    self.indice,
                    self.registro.len() + 1
                ),
                tipo: acontecimento.tipo.clone(),
                versao_tipo: tipo.versao,
                fonte: self.fonte.clone(),
                papeis: acontecimento.papeis.clone(),
                dados: acontecimento.dados.clone(),
                autor: acontecimento.autor.clone(),
                proposito: acontecimento.proposito.clone(),
                chave: acontecimento.chave.clone(),
                instante: relogio(),
                sensibilidade: tipo.sensibilidade.clone(),
                efeitos: efeitos.clone(),
            };
            self.acrescentar_ao_disco(&entrada)?;
            *id = Some(entrada.id.clone());
            self.aplicar(dominio, entrada);
        }
        if let Some(chave) = &acontecimento.chave {
            self.idempotencia.insert(chave.clone(), decisao.clone());
        }
        Ok(decisao)
    }

    /// Gera, como acontecimentos da própria fonte, os prazos vencidos até `agora`.
    pub fn processar_prazos(
        &mut self,
        dominio: &Dominio,
        agora: i64,
        relogio: &mut dyn FnMut() -> i64,
    ) -> io::Result<Vec<Decisao>> {
        let (mut vencidos, pendentes): (Vec<Prazo>, Vec<Prazo>) = std::mem::take(&mut self.prazos)
            .into_iter()
            .partition(|p| p.vence_em <= agora);
        self.prazos = pendentes;
        vencidos.sort_by_key(|p| (p.vence_em, p.ordem));
        vencidos
            .iter()
            .map(|p| self.escrever(dominio, &p.acontecimento, relogio))
            .collect()
    }

    // ---------- interno ----------

    fn decidir(&self, dominio: &Dominio, acontecimento: &Acontecimento) -> Decisao {
        let tipo = &dominio.tipos[&acontecimento.tipo];
        let (indice, total) = (self.indice, self.total);
        decidir(
            dominio,
            tipo,
            acontecimento,
            |entidade, relacao| self.ler(entidade, relacao),
            |entidade| indice_da_particao(entidade, total) == indice,
        )
    }

    fn acrescentar_ao_disco(&mut self, entrada: &Entrada) -> io::Result<()> {
        let mut linha = serde_json::to_string(entrada).map_err(io::Error::other)?;
        linha.push('\n');
        self.arquivo.write_all(linha.as_bytes())?;
        self.arquivo.sync_data()
    }

    /// Aplica os efeitos registrados. A recuperação usa o mesmo caminho, sem decidir de novo.
    fn aplicar(&mut self, dominio: &Dominio, entrada: Entrada) {
        for (entidade, relacao, valor) in &entrada.efeitos {
            self.estado
                .entry((entidade.clone(), relacao.clone()))
                .or_default()
                .push((entrada.instante, valor.clone(), entrada.id.clone()));
        }
        self.ligacoes.insert(entrada.id.clone(), entrada.ligacoes());
        if let Some(chave) = &entrada.chave {
            let decisao = Decisao::Aceita {
                id: Some(entrada.id.clone()),
                efeitos: entrada.efeitos.clone(),
            };
            self.idempotencia.insert(chave.clone(), decisao);
        }
        self.agendar_prazo(dominio, &entrada);
        self.registro.push(entrada);
    }

    fn agendar_prazo(&mut self, dominio: &Dominio, entrada: &Entrada) {
        let tipo = &dominio.tipos[&entrada.tipo];
        let (Some(campo), Some(ao_vencer)) = (&tipo.prazo_campo, &tipo.ao_vencer) else {
            return;
        };
        let Some(Valor::Quantia { q: duracao, .. }) = entrada.dados.get(campo) else {
            return;
        };
        self.prazos.push(Prazo {
            vence_em: entrada.instante + duracao,
            ordem: self.proximo_prazo,
            acontecimento: Acontecimento {
                tipo: ao_vencer.clone(),
                papeis: entrada.papeis.clone(),
                dados: entrada.dados.clone(),
                autor: format!("fonte:{}", self.fonte),
                proposito: "vencimento_de_prazo".into(),
                chave: None,
            },
        });
        self.proximo_prazo += 1;
    }
}

fn ler_registro(caminho: &PathBuf) -> io::Result<Vec<Entrada>> {
    let mut entradas = Vec::new();
    for linha in BufReader::new(File::open(caminho)?).lines() {
        let linha = linha?;
        if linha.trim().is_empty() {
            continue;
        }
        entradas.push(serde_json::from_str(&linha).map_err(io::Error::other)?);
    }
    Ok(entradas)
}
