//! Inferência barata (MANIFESTO P21, P22, P25; MODELO 8, 9.2, 9.3; ARQUITETURA 8): descobre que duas identidades são
//! a mesma pelos degraus baratos da escada (identificador exato, depois estrutura normalizada), comparando só
//! candidatos que compartilham a chave, e só a partir do que mudou.
//!
//! O resultado é um entendimento: um acontecimento do agente, na fonte `inferencia`, com certeza e evidência. Ele não
//! muda o estado de ninguém. Vira estado só por promoção, que tem autor e pode ser compensada.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::acontecimento::{Acontecimento, Entrada};
use crate::dominio::{
    AUTOR_DA_INFERENCIA, ChaveDeIdentidade, DeclaracaoDeInferencia, Degrau, FONTE_DA_INFERENCIA,
};
use crate::ecossistema::Ecossistema;
use crate::fluxo::{Leitor, Marca};
use crate::segmentos::gravar_atomicamente;
use crate::valor::Valor;

pub const VIGENTE: &str = "vigente";
pub const A_REAVALIAR: &str = "a_reavaliar";
pub const PROMOVIDO: &str = "promovido";
pub const DESFEITO: &str = "desfeito";
/// O titular foi esquecido: o entendimento perde a evidência e não volta (MODELO 11.4).
pub const DESCARTADO: &str = "descartado";

/// Um entendimento que ainda se sustenta.
fn vivo(situacao: &str) -> bool {
    situacao != A_REAVALIAR && situacao != DESFEITO && situacao != DESCARTADO
}

/// O valor de uma relação de chave numa entidade, e de onde ele veio.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Fato {
    valor: String,
    origem: String,
    sensibilidade: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entendimento {
    pub a: String,
    pub b: String,
    pub chave: String,
    pub degrau: Degrau,
    pub certeza: i64,
    pub evidencia: Vec<String>,
    pub geracao: u32,
    pub situacao: String,
    pub promovido: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Estado {
    /// entidade -> relação de chave -> fato.
    fatos: BTreeMap<String, BTreeMap<String, Fato>>,
    /// `entendimento:<a>|<b>` -> o entendimento mais recente do par.
    entendimentos: BTreeMap<String, Entendimento>,
    /// Titulares esquecidos: um fato que chegue depois sobre eles não volta ao índice (MODELO 11.4).
    #[serde(default)]
    esquecidos: BTreeSet<String>,
}

/// O que um trecho mudou, com o valor final de cada coisa: uma linha do diário (spec 36). Aplicar a mesma linha duas
/// vezes dá o mesmo estado.
#[derive(Default, Serialize, Deserialize)]
struct Mudanca {
    /// entidade -> os fatos dela; `None` quando ela saiu (esquecida).
    fatos: BTreeMap<String, Option<BTreeMap<String, Fato>>>,
    entendimentos: BTreeMap<String, Entendimento>,
    esquecidos: BTreeSet<String>,
}

/// O que mudou no trecho em curso, por nome.
#[derive(Default)]
struct Sujos {
    fatos: BTreeSet<String>,
    entendimentos: BTreeSet<String>,
    esquecidos: BTreeSet<String>,
}

impl Sujos {
    fn vazio(&self) -> bool {
        self.fatos.is_empty() && self.entendimentos.is_empty() && self.esquecidos.is_empty()
    }
}

/// O diário passa a ser regravado no estado quando cresce além do estado e deste tamanho.
const DIARIO_MINIMO_PARA_REGRAVAR: u64 = 1 << 20;

impl Estado {
    fn aplicar(&mut self, mudanca: Mudanca) {
        for (entidade, fatos) in mudanca.fatos {
            match fatos {
                Some(fatos) => self.fatos.insert(entidade, fatos),
                None => self.fatos.remove(&entidade),
            };
        }
        self.entendimentos.extend(mudanca.entendimentos);
        self.esquecidos.extend(mudanca.esquecidos);
    }

    fn mudanca(&self, sujos: &Sujos) -> Mudanca {
        Mudanca {
            fatos: sujos
                .fatos
                .iter()
                .map(|e| (e.clone(), self.fatos.get(e).cloned()))
                .collect(),
            entendimentos: sujos
                .entendimentos
                .iter()
                .filter_map(|par| Some((par.clone(), self.entendimentos.get(par)?.clone())))
                .collect(),
            esquecidos: sujos.esquecidos.clone(),
        }
    }
}

/// Aplica as linhas do diário ao estado. Uma última linha incompleta (a gravação cortada no meio) é tirada do
/// arquivo: o trecho dela não foi confirmado e será entregue de novo.
fn aplicar_diario(caminho: &Path, estado: &mut Estado) -> io::Result<u64> {
    let Ok(arquivo) = File::open(caminho) else {
        return Ok(0);
    };
    let mut leitor = BufReader::new(arquivo);
    let mut inteiro = 0u64;
    let mut linha = Vec::new();
    loop {
        linha.clear();
        let lidos = leitor.read_until(b'\n', &mut linha)?;
        if lidos == 0 {
            break;
        }
        let completa = linha.ends_with(b"\n");
        match serde_json::from_slice::<Mudanca>(&linha) {
            Ok(mudanca) if completa => {
                estado.aplicar(mudanca);
                inteiro += lidos as u64;
            }
            _ => break,
        }
    }
    let tamanho = std::fs::metadata(caminho)?.len();
    if tamanho > inteiro {
        let arquivo = OpenOptions::new().write(true).open(caminho)?;
        arquivo.set_len(inteiro)?;
        arquivo.sync_all()?;
    }
    Ok(inteiro)
}

pub struct Inferidor {
    leitor: Leitor,
    caminho: PathBuf,
    /// O diário: uma linha por trecho, com o que ele mudou (spec 36).
    diario: PathBuf,
    tamanho_do_diario: u64,
    sujos: Sujos,
    declaracao: DeclaracaoDeInferencia,
    estado: Estado,
    /// (chave, valor) -> entidades com esse valor: o índice de candidatos.
    indice: HashMap<(String, String), BTreeSet<String>>,
    relacoes_de_chave: HashSet<String>,
    comparacoes: u64,
}

/// A entidade do entendimento de um par, com `a < b`.
pub fn entidade_do_par(x: &str, y: &str) -> (String, String, String) {
    let (a, b) = if x < y { (x, y) } else { (y, x) };
    (
        format!("entendimento:{a}|{b}"),
        a.to_string(),
        b.to_string(),
    )
}

fn texto_de(valor: &Valor) -> String {
    match valor {
        Valor::Texto { v } | Valor::Referencia { v } => v.clone(),
        Valor::Quantia { q, u } => format!("{q} {u}"),
        Valor::Instante { v } => v.to_string(),
        Valor::Booleano { v } => v.to_string(),
        Valor::Registro { .. } => serde_json::to_string(valor).unwrap_or_default(),
    }
}

/// Degrau `estrutura`: minúsculas, só letras e dígitos.
fn normalizar(valor: &str) -> String {
    valor
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn texto(v: &str) -> Valor {
    Valor::Texto { v: v.into() }
}

impl Estado {
    /// O valor da entidade para a chave, se cada componente tem valor; com a evidência que o sustenta.
    fn valor(&self, entidade: &str, chave: &ChaveDeIdentidade) -> Option<(String, Vec<&Fato>)> {
        let fatos = self.fatos.get(entidade)?;
        let mut partes = Vec::new();
        let mut evidencia = Vec::new();
        for componente in &chave.componentes {
            let fato = componente.iter().find_map(|r| fatos.get(r))?;
            partes.push(match chave.degrau {
                Degrau::Identificador => fato.valor.clone(),
                Degrau::Estrutura => normalizar(&fato.valor),
            });
            evidencia.push(fato);
        }
        Some((partes.join("\u{1f}"), evidencia))
    }
}

impl Inferidor {
    pub fn abrir(eco: &Ecossistema) -> io::Result<Inferidor> {
        let declaracao = eco.dominio.inferencia.clone().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "o domínio não declara inferência",
            )
        })?;
        let diretorio = eco.diretorio().join("inferencia");
        std::fs::create_dir_all(&diretorio)?;
        let caminho = diretorio.join("estado.json");
        let diario = diretorio.join("diario.jsonl");
        let mut estado = if caminho.exists() {
            serde_json::from_slice(&std::fs::read(&caminho)?).map_err(io::Error::other)?
        } else {
            Estado::default()
        };
        let tamanho_do_diario = aplicar_diario(&diario, &mut estado)?;
        let relacoes_de_chave = declaracao
            .chaves
            .iter()
            .flat_map(|c| c.componentes.iter().flatten().cloned())
            .collect();
        let mut inferidor = Inferidor {
            leitor: Leitor::abrir(eco, "inferencia")?,
            caminho,
            diario,
            tamanho_do_diario,
            sujos: Sujos::default(),
            declaracao,
            estado,
            indice: HashMap::new(),
            relacoes_de_chave,
            comparacoes: 0,
        };
        let entidades: Vec<String> = inferidor.estado.fatos.keys().cloned().collect();
        for entidade in entidades {
            inferidor.indexar(&entidade);
        }
        Ok(inferidor)
    }

    /// Quantos candidatos foram comparados desde que o inferidor abriu.
    pub fn comparacoes(&self) -> u64 {
        self.comparacoes
    }

    pub fn frescor(&self) -> &BTreeMap<(String, u32), Marca> {
        self.leitor.frescor()
    }

    pub fn atraso(&self, eco: &Ecossistema) -> u64 {
        self.leitor.atraso(eco)
    }

    pub fn entendimentos_de(&self, entidade: &str) -> Vec<&Entendimento> {
        self.estado
            .entendimentos
            .values()
            .filter(|e| e.a == entidade || e.b == entidade)
            .collect()
    }

    /// A identidade canônica (MODELO 8): o grupo ligado por entendimentos promovidos, com a própria entidade.
    pub fn mesma_que(&self, entidade: &str) -> BTreeSet<String> {
        let mut grupo = BTreeSet::from([entidade.to_string()]);
        let mut fila = vec![entidade.to_string()];
        while let Some(atual) = fila.pop() {
            for e in self.estado.entendimentos.values().filter(|e| e.promovido) {
                let outra = if e.a == atual {
                    &e.b
                } else if e.b == atual {
                    &e.a
                } else {
                    continue;
                };
                if grupo.insert(outra.clone()) {
                    fila.push(outra.clone());
                }
            }
        }
        grupo
    }

    fn indexar(&mut self, entidade: &str) {
        for chave in &self.declaracao.chaves {
            if let Some((valor, _)) = self.estado.valor(entidade, chave) {
                self.indice
                    .entry((chave.nome.clone(), valor))
                    .or_default()
                    .insert(entidade.to_string());
            }
        }
    }

    fn desindexar(&mut self, entidade: &str) {
        for chave in &self.declaracao.chaves {
            if let Some((valor, _)) = self.estado.valor(entidade, chave)
                && let Some(entidades) = self.indice.get_mut(&(chave.nome.clone(), valor))
            {
                entidades.remove(entidade);
            }
        }
    }

    /// Lê o fluxo, grava entendimentos, reavaliações e promoções automáticas, grava o estado e só então confirma a
    /// posição. Devolve quantas entradas foram lidas.
    pub fn processar_pendentes(&mut self, eco: &mut Ecossistema, maximo: usize) -> io::Result<u64> {
        let mut entradas = Vec::new();
        let lidas = self.leitor.entregar(eco, maximo, |entrada| {
            entradas.push(entrada.clone());
            Ok(())
        });
        let resultado = lidas.and_then(|lidas| {
            let mut escritas = Vec::new();
            // Todos os fatos do trecho entram antes de inferir: a ordem de chegada dentro do trecho não muda o degrau.
            let mut mudadas = BTreeSet::new();
            for entrada in &entradas {
                self.tratar(entrada, &mut mudadas, &mut escritas);
            }
            for entidade in mudadas {
                self.reavaliar(&entidade, &mut escritas);
                self.inferir(&entidade, &mut escritas);
            }
            eco.escrever_lote(&escritas)?;
            self.gravar()?;
            Ok(lidas)
        });
        match resultado {
            Ok(lidas) => {
                self.leitor.confirmar()?;
                Ok(lidas)
            }
            Err(e) => {
                // A memória volta ao que está gravado; o trecho será entregue de novo.
                self.leitor.desfazer();
                let reaberto = Inferidor::abrir(eco)?;
                let comparacoes = self.comparacoes;
                *self = reaberto;
                self.comparacoes = comparacoes;
                Err(e)
            }
        }
    }

    /// Anexa ao diário o que o trecho mudou, e regrava o estado inteiro quando o diário cresce demais (spec 36).
    fn gravar(&mut self) -> io::Result<()> {
        let sujos = std::mem::take(&mut self.sujos);
        if sujos.vazio() {
            return Ok(());
        }
        let mut linha =
            serde_json::to_vec(&self.estado.mudanca(&sujos)).map_err(io::Error::other)?;
        linha.push(b'\n');
        let mut arquivo = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.diario)?;
        arquivo.write_all(&linha)?;
        arquivo.sync_data()?;
        self.tamanho_do_diario += linha.len() as u64;
        let tamanho_do_estado = std::fs::metadata(&self.caminho).map_or(0, |m| m.len());
        if self.tamanho_do_diario > tamanho_do_estado.max(DIARIO_MINIMO_PARA_REGRAVAR) {
            self.regravar_estado()?;
        }
        Ok(())
    }

    /// Regrava o estado inteiro e depois esvazia o diário. Parar entre os dois deixa no diário linhas que já estão no
    /// estado; aplicá-las de novo ao abrir não muda nada, porque cada linha traz o valor final do que mudou.
    pub fn regravar_estado(&mut self) -> io::Result<()> {
        let conteudo = serde_json::to_vec(&self.estado).map_err(io::Error::other)?;
        gravar_atomicamente(&self.caminho, &conteudo)?;
        let diario = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.diario)?;
        diario.sync_all()?;
        self.tamanho_do_diario = 0;
        Ok(())
    }

    fn tratar(
        &mut self,
        entrada: &Entrada,
        mudadas: &mut BTreeSet<String>,
        escritas: &mut Vec<Acontecimento>,
    ) {
        if entrada.tipo == "titular_esquecido"
            && let Some(titular) = entrada.papeis.get("titular")
        {
            self.descartar(titular, escritas);
            mudadas.remove(titular);
            return;
        }
        if entrada.fonte == FONTE_DA_INFERENCIA {
            self.acompanhar_promocao(entrada);
            return;
        }
        for (entidade, relacao, valor) in &entrada.efeitos {
            if !self.relacoes_de_chave.contains(relacao)
                || self.estado.esquecidos.contains(entidade)
            {
                continue;
            }
            self.desindexar(entidade);
            let fato = Fato {
                valor: texto_de(valor),
                origem: entrada.id.clone(),
                sensibilidade: entrada.sensibilidade.clone(),
            };
            self.estado
                .fatos
                .entry(entidade.clone())
                .or_default()
                .insert(relacao.clone(), fato);
            self.sujos.fatos.insert(entidade.clone());
            self.indexar(entidade);
            mudadas.insert(entidade.clone());
        }
    }

    /// A promoção e a compensação são escritas por autoridades: o inferidor só acompanha, para manter os grupos.
    fn acompanhar_promocao(&mut self, entrada: &Entrada) {
        let Some(par) = entrada.papeis.get("entendimento") else {
            return;
        };
        let Some(e) = self.estado.entendimentos.get_mut(par) else {
            return;
        };
        self.sujos.entendimentos.insert(par.clone());
        match entrada.tipo.as_str() {
            "promocao" => {
                e.promovido = true;
                e.situacao = PROMOVIDO.into();
            }
            "compensacao_de_promocao" => {
                e.promovido = false;
                e.situacao = DESFEITO.into();
            }
            _ => {}
        }
    }

    /// O titular esquecido sai do índice, e todo entendimento sobre ele é descartado: o grupo se separa (MODELO 11.4).
    fn descartar(&mut self, titular: &str, escritas: &mut Vec<Acontecimento>) {
        self.estado.esquecidos.insert(titular.to_string());
        self.desindexar(titular);
        self.estado.fatos.remove(titular);
        self.sujos.esquecidos.insert(titular.to_string());
        self.sujos.fatos.insert(titular.to_string());
        for (par, e) in self.estado.entendimentos.iter_mut() {
            if (e.a != titular && e.b != titular) || e.situacao == DESCARTADO {
                continue;
            }
            e.situacao = DESCARTADO.into();
            e.promovido = false;
            self.sujos.entendimentos.insert(par.clone());
            escritas.push(Acontecimento {
                tipo: "reavaliacao".into(),
                papeis: BTreeMap::from([("entendimento".into(), par.clone())]),
                dados: BTreeMap::from([("situacao".into(), texto(DESCARTADO))]),
                autor: AUTOR_DA_INFERENCIA.into(),
                proposito: "reavaliar".into(),
                chave: Some(format!("{par}/descarte/{}", e.geracao)),
            });
        }
    }

    /// Quando o valor que sustentou um entendimento muda e o par não casa mais, ele é marcado para reavaliação (P22).
    fn reavaliar(&mut self, entidade: &str, escritas: &mut Vec<Acontecimento>) {
        let afetados: Vec<String> = self
            .estado
            .entendimentos
            .iter()
            .filter(|(_, e)| (e.a == entidade || e.b == entidade) && vivo(&e.situacao))
            .map(|(par, _)| par.clone())
            .collect();
        for par in afetados {
            let e = &self.estado.entendimentos[&par];
            let Some(chave) = self.declaracao.chaves.iter().find(|c| c.nome == e.chave) else {
                continue;
            };
            let casa = match (
                self.estado.valor(&e.a, chave),
                self.estado.valor(&e.b, chave),
            ) {
                (Some((x, _)), Some((y, _))) => x == y,
                _ => false,
            };
            if casa {
                continue;
            }
            let e = self
                .estado
                .entendimentos
                .get_mut(&par)
                .expect("par listado acima");
            e.situacao = A_REAVALIAR.into();
            self.sujos.entendimentos.insert(par.clone());
            escritas.push(Acontecimento {
                tipo: "reavaliacao".into(),
                papeis: BTreeMap::from([("entendimento".into(), par.clone())]),
                dados: BTreeMap::from([("situacao".into(), texto(A_REAVALIAR))]),
                autor: AUTOR_DA_INFERENCIA.into(),
                proposito: "reavaliar".into(),
                chave: Some(format!("{par}/reavaliacao/{}", e.geracao)),
            });
        }
    }

    /// Sobe a escada: identificador antes de estrutura; um par já entendido não é entendido de novo por um degrau
    /// mais caro. Só os candidatos do índice são comparados.
    fn inferir(&mut self, entidade: &str, escritas: &mut Vec<Acontecimento>) {
        let mut chaves = self.declaracao.chaves.clone();
        chaves.sort_by_key(|c| c.degrau);
        for chave in &chaves {
            let Some((valor, evidencia_propria)) = self.estado.valor(entidade, chave) else {
                continue;
            };
            let evidencia_propria: Vec<Fato> = evidencia_propria.into_iter().cloned().collect();
            let candidatas: Vec<String> = self
                .indice
                .get(&(chave.nome.clone(), valor))
                .map(|c| c.iter().filter(|o| *o != entidade).cloned().collect())
                .unwrap_or_default();
            for outra in candidatas {
                self.comparacoes += 1;
                let (par, a, b) = entidade_do_par(entidade, &outra);
                // Um par já entendido só ganha nova geração se perdeu a sustentação ou se um degrau mais barato o
                // confirma agora; a promoção, se houve, continua valendo.
                let anterior = self.estado.entendimentos.get(&par);
                let vivo = anterior.is_some_and(|e| vivo(&e.situacao));
                if anterior.is_some_and(|e| vivo && e.degrau <= chave.degrau) {
                    continue;
                }
                let geracao = anterior.map_or(0, |e| e.geracao + 1);
                let mut promovido = anterior.is_some_and(|e| vivo && e.promovido);
                let Some((_, evidencia_outra)) = self.estado.valor(&outra, chave) else {
                    continue;
                };
                let fatos: Vec<&Fato> = evidencia_propria.iter().chain(evidencia_outra).collect();
                // Herda a sensibilidade da evidência; com duas sensibilidades especiais, não há variante que caiba.
                let especiais: BTreeSet<&str> = fatos
                    .iter()
                    .map(|f| f.sensibilidade.as_str())
                    .filter(|s| *s != "comum")
                    .collect();
                let tipo = match especiais.len() {
                    0 => "entendimento".to_string(),
                    1 => format!("entendimento_{}", especiais.first().unwrap()),
                    _ => continue,
                };
                let evidencia: Vec<String> = fatos
                    .iter()
                    .map(|f| f.origem.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                let entendimento = Entendimento {
                    a: a.clone(),
                    b: b.clone(),
                    chave: chave.nome.clone(),
                    degrau: chave.degrau,
                    certeza: chave.certeza,
                    evidencia: evidencia.clone(),
                    geracao,
                    situacao: VIGENTE.into(),
                    promovido,
                };
                escritas.push(Acontecimento {
                    tipo,
                    papeis: BTreeMap::from([
                        ("entendimento".into(), par.clone()),
                        ("a".into(), a),
                        ("b".into(), b),
                    ]),
                    dados: BTreeMap::from([
                        (
                            "situacao".into(),
                            texto(if promovido { PROMOVIDO } else { VIGENTE }),
                        ),
                        ("relacao".into(), texto("mesma_que")),
                        ("certeza".into(), Valor::quantia(chave.certeza, "milesimos")),
                        (
                            "degrau".into(),
                            texto(&format!("{:?}", chave.degrau).to_lowercase()),
                        ),
                        ("chave".into(), texto(&chave.nome)),
                        ("evidencia".into(), texto(&evidencia.join(","))),
                    ]),
                    autor: AUTOR_DA_INFERENCIA.into(),
                    proposito: "inferir".into(),
                    chave: Some(format!("{par}/{geracao}")),
                });
                // Regra de alta confiança: o próprio agente promove (P22), e a promoção fica no registro.
                if self
                    .declaracao
                    .promover_a_partir_de
                    .is_some_and(|limite| chave.certeza >= limite)
                {
                    escritas.push(Acontecimento {
                        tipo: "promocao".into(),
                        papeis: BTreeMap::from([("entendimento".into(), par.clone())]),
                        dados: BTreeMap::from([("situacao".into(), texto(PROMOVIDO))]),
                        autor: AUTOR_DA_INFERENCIA.into(),
                        proposito: "promover".into(),
                        chave: Some(format!("{par}/{geracao}/promocao")),
                    });
                    promovido = true;
                }
                let mut entendimento = entendimento;
                entendimento.promovido = promovido;
                if promovido {
                    entendimento.situacao = PROMOVIDO.into();
                }
                self.sujos.entendimentos.insert(par.clone());
                self.estado.entendimentos.insert(par, entendimento);
            }
        }
    }
}

/// A promoção escrita por uma autoridade: o entendimento vira estado (MODELO 9.3).
pub fn promocao(par: &str, autor: &str) -> Acontecimento {
    Acontecimento {
        tipo: "promocao".into(),
        papeis: BTreeMap::from([("entendimento".into(), par.into())]),
        dados: BTreeMap::from([("situacao".into(), texto(PROMOVIDO))]),
        autor: autor.into(),
        proposito: "promover".into(),
        chave: None,
    }
}

/// A compensação de uma promoção: o grupo se separa, e nada do que veio antes se perde (MODELO 8).
pub fn compensacao_de_promocao(par: &str, autor: &str) -> Acontecimento {
    Acontecimento {
        tipo: "compensacao_de_promocao".into(),
        papeis: BTreeMap::from([("entendimento".into(), par.into())]),
        dados: BTreeMap::from([("situacao".into(), texto(DESFEITO))]),
        autor: autor.into(),
        proposito: "compensar_promocao".into(),
        chave: None,
    }
}
