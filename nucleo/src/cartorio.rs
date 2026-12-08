//! O cartório (MODELO 12.4, 12.6, 12.8; MANIFESTO P24): testemunha os passos de acordos entre fontes lendo o fluxo,
//! deriva a situação de cada acordo e a grava como estado da sua própria fonte.
//!
//! Ele nunca escreve no estado de uma parte: quando um acordo se desfaz, pede a compensação declarada como
//! acontecimento do dono, que decide pelas próprias regras.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::acontecimento::{Acontecimento, Entrada};
use crate::dominio::{AUTOR_DO_CARTORIO, FONTE_DO_CARTORIO, ModeloDeAcordo};
use crate::fluxo::Leitor;
use crate::segmentos::gravar_atomicamente;
use crate::valor::Valor;
use crate::vista::Vista;

pub const EM_ANDAMENTO: &str = "em_andamento";
pub const CONFIRMADO: &str = "confirmado";
pub const DESFEITO: &str = "desfeito";
pub const DIVERGENTE: &str = "divergente";

/// Um passo testemunhado: a entrada que o cumpriu, ou a recusa contada por quem tentou.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Passo {
    pub aceito: bool,
    pub entrada: Option<String>,
    pub papeis: BTreeMap<String, String>,
    pub instante: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Acordo {
    pub modelo: String,
    pub passos: BTreeMap<String, Passo>,
    pub situacao: String,
    /// A situação já gravada no registro do cartório, e quantas vezes ela foi gravada.
    pub gravada: Option<String>,
    pub gravacoes: u32,
    pub inicio: i64,
    pub compensado: bool,
    /// O instante do que desfez o acordo. Um passo de antes dele, lido depois, não diverge: é compensado.
    #[serde(default)]
    pub desfeito_em: Option<i64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Estado {
    acordos: BTreeMap<String, Acordo>,
    ultimo_instante: i64,
}

pub struct Cartorio {
    leitor: Leitor,
    caminho: PathBuf,
    estado: Estado,
    /// Entidade objeto de um passo -> (acordo, passo), para achar o que a desfaz.
    objetos: HashMap<String, Vec<(String, String)>>,
}

/// `<modelo>:<id>/<passo>` -> (`acordo:<modelo>:<id>`, modelo, passo).
fn ler_chave(chave: &str) -> Option<(String, &str, &str)> {
    let (acordo, passo) = chave.rsplit_once('/')?;
    let (modelo, _) = acordo.split_once(':')?;
    Some((format!("acordo:{acordo}"), modelo, passo))
}

fn texto(v: &str) -> Valor {
    Valor::Texto { v: v.into() }
}

impl Cartorio {
    pub fn abrir(eco: &impl Vista) -> io::Result<Cartorio> {
        let diretorio = eco.diretorio().join("cartorio");
        std::fs::create_dir_all(&diretorio)?;
        let caminho = diretorio.join("acordos.json");
        let estado = if caminho.exists() {
            serde_json::from_slice(&std::fs::read(&caminho)?).map_err(io::Error::other)?
        } else {
            Estado::default()
        };
        let mut cartorio = Cartorio {
            leitor: Leitor::abrir(eco, "cartorio")?,
            caminho,
            estado,
            objetos: HashMap::new(),
        };
        let acordos: Vec<(String, Acordo)> = cartorio
            .estado
            .acordos
            .iter()
            .map(|(k, a)| (k.clone(), a.clone()))
            .collect();
        for (chave, acordo) in acordos {
            for (nome, passo) in &acordo.passos {
                cartorio.lembrar_objeto(eco, &chave, &acordo.modelo, nome, passo);
            }
        }
        Ok(cartorio)
    }

    pub fn acordo(&self, acordo: &str) -> Option<&Acordo> {
        self.estado.acordos.get(acordo)
    }

    /// Acordos em andamento cujo primeiro passo é mais antigo que `ms` em relação ao último instante visto.
    pub fn em_andamento_ha_mais_de(&self, ms: i64) -> Vec<String> {
        self.estado
            .acordos
            .iter()
            .filter(|(_, a)| {
                a.situacao == EM_ANDAMENTO && self.estado.ultimo_instante - a.inicio > ms
            })
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn atraso(&self, eco: &impl Vista) -> u64 {
        self.leitor.atraso(eco)
    }

    /// Uma recusa não fica no registro de ninguém (spec 04): quem tentou o passo e foi recusado conta ao cartório.
    /// `chave` é a chave de idempotência do passo, `<modelo>:<id>/<passo>`.
    pub fn testemunhar_recusa(&mut self, eco: &mut impl Vista, chave: &str) -> io::Result<()> {
        let Some((acordo, modelo, passo)) = ler_chave(chave) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("chave de passo inválida: {chave}"),
            ));
        };
        if !eco
            .dominio()
            .acordos
            .get(modelo)
            .is_some_and(|m| m.passos.iter().any(|p| p.nome == passo))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("passo desconhecido: {chave}"),
            ));
        }
        let instante = self.estado.ultimo_instante;
        let a = self.acordo_ou_novo(&acordo, modelo, instante);
        if a.passos.contains_key(passo) {
            return Ok(());
        }
        a.passos.insert(
            passo.into(),
            Passo {
                aceito: false,
                entrada: None,
                papeis: BTreeMap::new(),
                instante,
            },
        );
        desfazer(a, instante);
        self.gravar(eco)
    }

    /// Testemunha o que o fluxo trouxe, grava as situações que mudaram, pede as compensações, grava o estado e só
    /// então confirma a posição do leitor. Devolve quantas entradas foram lidas.
    pub fn processar_pendentes(&mut self, eco: &mut impl Vista, maximo: usize) -> io::Result<u64> {
        let mut entradas = Vec::new();
        let lidas = self.leitor.entregar(&*eco, maximo, |entrada| {
            if entrada.fonte != FONTE_DO_CARTORIO {
                entradas.push(entrada.clone());
            }
            Ok(())
        });
        let resultado = lidas.and_then(|lidas| {
            // Partições entregam em sequência; o testemunho segue a ordem dos instantes.
            entradas.sort_by_key(|e| e.instante);
            for entrada in &entradas {
                self.testemunhar(&*eco, entrada);
            }
            self.gravar(eco)?;
            Ok(lidas)
        });
        match resultado {
            Ok(lidas) => {
                self.leitor.confirmar()?;
                Ok(lidas)
            }
            Err(e) => {
                self.leitor.desfazer();
                Err(e)
            }
        }
    }

    fn acordo_ou_novo(&mut self, acordo: &str, modelo: &str, instante: i64) -> &mut Acordo {
        self.estado
            .acordos
            .entry(acordo.into())
            .or_insert_with(|| Acordo {
                modelo: modelo.into(),
                passos: BTreeMap::new(),
                situacao: EM_ANDAMENTO.into(),
                gravada: None,
                gravacoes: 0,
                inicio: instante,
                compensado: false,
                desfeito_em: None,
            })
    }

    fn lembrar_objeto(
        &mut self,
        eco: &impl Vista,
        acordo: &str,
        modelo: &str,
        nome: &str,
        passo: &Passo,
    ) {
        let Some(declarado) = eco
            .dominio()
            .acordos
            .get(modelo)
            .and_then(|m| m.passos.iter().find(|p| p.nome == nome))
        else {
            return;
        };
        if let Some(objeto) = passo.papeis.get(&declarado.objeto) {
            self.objetos
                .entry(objeto.clone())
                .or_default()
                .push((acordo.into(), nome.into()));
        }
    }

    fn testemunhar(&mut self, eco: &impl Vista, entrada: &Entrada) {
        self.estado.ultimo_instante = self.estado.ultimo_instante.max(entrada.instante);
        if let Some((acordo, modelo, passo)) = entrada.chave.as_deref().and_then(ler_chave) {
            let cumpre = eco.dominio().acordos.get(modelo).is_some_and(|m| {
                m.passos
                    .iter()
                    .any(|p| p.nome == passo && p.tipo == entrada.tipo)
            });
            if cumpre {
                self.testemunhar_passo(eco, &acordo, modelo, passo, entrada);
            }
        }
        self.testemunhar_desfazimento(eco, entrada);
    }

    fn testemunhar_passo(
        &mut self,
        eco: &impl Vista,
        acordo: &str,
        modelo: &str,
        nome: &str,
        entrada: &Entrada,
    ) {
        let total = eco.dominio().acordos[modelo].passos.len();
        let a = self.acordo_ou_novo(acordo, modelo, entrada.instante);
        // Um passo mais antigo pode chegar num lote posterior: o início é o do passo mais antigo.
        a.inicio = a.inicio.min(entrada.instante);
        if a.passos
            .get(nome)
            .is_some_and(|p| p.entrada.as_deref() == Some(&entrada.id))
        {
            return;
        }
        let passo = Passo {
            aceito: true,
            entrada: Some(entrada.id.clone()),
            papeis: entrada.papeis.clone(),
            instante: entrada.instante,
        };
        a.passos.insert(nome.into(), passo.clone());
        // Entre nós, o passo de outra máquina pode chegar depois do que desfez o acordo, tendo acontecido antes. Pela
        // ordem dos instantes ele é um passo já feito quando o acordo se desfez: as compensações saem de novo, agora
        // com ele, e as chaves de idempotência fazem as que já saíram não terem segundo efeito.
        let anterior_ao_desfazimento = a.situacao == DESFEITO
            && a.desfeito_em
                .is_some_and(|desfeito| entrada.instante < desfeito);
        a.situacao = if anterior_ao_desfazimento {
            a.compensado = false;
            DESFEITO.into()
        } else if a.situacao == DESFEITO || a.situacao == DIVERGENTE {
            DIVERGENTE.into()
        } else if a.passos.len() == total && a.passos.values().all(|p| p.aceito) {
            CONFIRMADO.into()
        } else {
            EM_ANDAMENTO.into()
        };
        self.lembrar_objeto(eco, acordo, modelo, nome, &passo);
    }

    fn testemunhar_desfazimento(&mut self, eco: &impl Vista, entrada: &Entrada) {
        let mut desfeitos = Vec::new();
        for entidade in entrada.papeis.values() {
            for (acordo, passo) in self.objetos.get(entidade).into_iter().flatten() {
                let modelo = &self.estado.acordos[acordo].modelo;
                let desfaz = eco.dominio().acordos[modelo]
                    .passos
                    .iter()
                    .any(|p| &p.nome == passo && p.desfeito_por.contains(&entrada.tipo));
                if desfaz {
                    desfeitos.push(acordo.clone());
                }
            }
        }
        for acordo in desfeitos {
            if let Some(a) = self.estado.acordos.get_mut(&acordo) {
                desfazer(a, entrada.instante);
            }
        }
    }

    /// Grava no registro do cartório cada situação que mudou, pede as compensações devidas e grava o estado.
    fn gravar(&mut self, eco: &mut impl Vista) -> io::Result<()> {
        let mut testemunhos = Vec::new();
        let mut compensacoes = Vec::new();
        for (chave, acordo) in &mut self.estado.acordos {
            if acordo.gravada.as_deref() != Some(acordo.situacao.as_str()) {
                testemunhos.push(Acontecimento {
                    tipo: "testemunho".into(),
                    papeis: BTreeMap::from([("acordo".to_string(), chave.clone())]),
                    dados: BTreeMap::from([("situacao".to_string(), texto(&acordo.situacao))]),
                    autor: AUTOR_DO_CARTORIO.into(),
                    proposito: "testemunhar".into(),
                    chave: Some(format!("{chave}/situacao/{}", acordo.gravacoes)),
                });
                acordo.gravada = Some(acordo.situacao.clone());
                acordo.gravacoes += 1;
            }
            if acordo.situacao == DESFEITO && !acordo.compensado {
                compensacoes.extend(compensacoes_de(
                    chave,
                    acordo,
                    &eco.dominio().acordos[&acordo.modelo],
                ));
                acordo.compensado = true;
            }
        }
        eco.escrever_lote(&testemunhos)?;
        // O dono decide; uma recusa dele fica com ele e não muda a situação do acordo.
        eco.escrever_lote(&compensacoes)?;
        let conteudo = serde_json::to_vec(&self.estado).map_err(io::Error::other)?;
        gravar_atomicamente(&self.caminho, &conteudo)
    }
}

/// Recusado ou desfeito por um acontecimento da parte, no `instante`: o acordo se desfaz, a menos que já seja
/// divergente.
fn desfazer(acordo: &mut Acordo, instante: i64) {
    if acordo.situacao != DIVERGENTE {
        acordo.situacao = DESFEITO.into();
        acordo.desfeito_em = Some(acordo.desfeito_em.map_or(instante, |d| d.min(instante)));
    }
}

/// Os acontecimentos de `ao_desfazer`, com papéis tirados dos passos cumpridos; sem o passo citado, o pedido não sai.
fn compensacoes_de(chave: &str, acordo: &Acordo, modelo: &ModeloDeAcordo) -> Vec<Acontecimento> {
    modelo
        .ao_desfazer
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let mut papeis = BTreeMap::new();
            for (papel, origem) in &c.papeis {
                let (passo, papel_no_passo) = origem.split_once('.')?;
                let entidade = acordo
                    .passos
                    .get(passo)
                    .filter(|p| p.aceito)?
                    .papeis
                    .get(papel_no_passo)?;
                papeis.insert(papel.clone(), entidade.clone());
            }
            Some(Acontecimento {
                tipo: c.tipo.clone(),
                papeis,
                dados: c.dados.clone(),
                autor: format!("fonte:{FONTE_DO_CARTORIO}"),
                proposito: c.proposito.clone(),
                chave: Some(format!("{chave}/compensacao/{i}")),
            })
        })
        .collect()
}
