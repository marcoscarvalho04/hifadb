//! Relações e tipos de acontecimento, declarados em JSON (conformidade/LEIAME.md, seção "Domínio").
//!
//! Um domínio inválido falha ao carregar, antes de qualquer escrita.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::valor::{TipoDeValor, Valor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparacao {
    MaiorOuIgual,
    MenorOuIgual,
    Maior,
    Menor,
    Igual,
}

impl Comparacao {
    fn de(texto: &str) -> Result<Self, String> {
        Ok(match texto {
            ">=" => Self::MaiorOuIgual,
            "<=" => Self::MenorOuIgual,
            ">" => Self::Maior,
            "<" => Self::Menor,
            "==" => Self::Igual,
            _ => return Err(format!("comparação desconhecida: {texto}")),
        })
    }

    pub fn vale(self, a: i64, b: i64) -> bool {
        match self {
            Self::MaiorOuIgual => a >= b,
            Self::MenorOuIgual => a <= b,
            Self::Maior => a > b,
            Self::Menor => a < b,
            Self::Igual => a == b,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operacao {
    Atribuir,
    Somar,
    Subtrair,
}

impl Operacao {
    fn de(texto: &str) -> Result<Self, String> {
        Ok(match texto {
            "=" => Self::Atribuir,
            "+=" => Self::Somar,
            "-=" => Self::Subtrair,
            _ => return Err(format!("operação desconhecida: {texto}")),
        })
    }
}

/// O que nunca pode ser verdade numa relação de quantia, venha a mudança de onde vier.
#[derive(Clone, Debug)]
pub struct Invariante {
    pub nome: String,
    pub texto: String,
    pub comparacao: Comparacao,
    pub limite: i64,
    pub versao: u32,
}

#[derive(Clone, Debug)]
pub struct Relacao {
    pub nome: String,
    pub significado: String,
    pub tipo: TipoDeValor,
    pub dona: String,
    pub invariantes: Vec<Invariante>,
}

#[derive(Clone, Debug)]
pub struct Efeito {
    pub papel: String,
    pub relacao: String,
    pub operacao: Operacao,
    pub campo: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Permissao {
    pub texto: String,
    pub autores: BTreeSet<String>,
    pub proposito: String,
}

#[derive(Clone, Debug)]
pub struct TipoDeAcontecimento {
    pub nome: String,
    pub fonte: String,
    pub papeis: Vec<String>,
    pub ancora: String,
    pub permissao: Permissao,
    pub efeitos: Vec<Efeito>,
    pub versao: u32,
    pub prazo_campo: Option<String>,
    pub ao_vencer: Option<String>,
    pub sensibilidade: String,
    /// O que este acontecimento pede a donos de outras partições (spec 14).
    pub pedidos: Vec<Pedido>,
}

/// Um efeito em outra partição é um pedido ao dono (MODELO 12.2).
#[derive(Clone, Debug, Deserialize)]
pub struct Pedido {
    /// O tipo de acontecimento do dono que o pedido vira.
    pub tipo: String,
    /// Papel no acontecimento do dono -> papel no acontecimento de origem.
    #[serde(default)]
    pub papeis: BTreeMap<String, String>,
    /// Campo no acontecimento do dono -> campo no acontecimento de origem.
    #[serde(default)]
    pub dados: BTreeMap<String, String>,
    pub proposito: String,
    pub ao_recusar: Option<String>,
    pub ao_aceitar: Option<String>,
}

/// O que uma fonte declara sobre si mesma.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Fonte {
    /// Por quanto tempo (ms) uma chave de idempotência continua valendo, contado a partir do último instante do
    /// registro da partição. Sem declaração, não expira.
    pub janela_de_idempotencia: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Dominio {
    pub fontes: HashMap<String, Fonte>,
    pub relacoes: HashMap<String, Relacao>,
    pub tipos: HashMap<String, TipoDeAcontecimento>,
    /// Propósito -> sensibilidades que ele alcança (MODELO 10.3).
    pub propositos: HashMap<String, HashSet<String>>,
}

// ---------- forma declarada ----------

#[derive(Deserialize)]
struct DominioDeclarado {
    #[serde(default)]
    fontes: HashMap<String, Fonte>,
    #[serde(default)]
    relacoes: Vec<RelacaoDeclarada>,
    #[serde(default)]
    tipos: Vec<TipoDeclarado>,
    #[serde(default)]
    propositos: HashMap<String, HashSet<String>>,
}

#[derive(Deserialize)]
struct RelacaoDeclarada {
    nome: String,
    significado: String,
    tipo: Value,
    dona: String,
    #[serde(default)]
    invariantes: Vec<InvarianteDeclarada>,
}

#[derive(Deserialize)]
struct InvarianteDeclarada {
    nome: String,
    texto: String,
    comparacao: String,
    limite: Valor,
    #[serde(default = "versao_inicial")]
    versao: u32,
}

#[derive(Deserialize)]
struct EfeitoDeclarado {
    papel: String,
    relacao: String,
    operacao: String,
    campo: String,
}

#[derive(Deserialize)]
struct TipoDeclarado {
    nome: String,
    fonte: String,
    papeis: Vec<String>,
    ancora: String,
    permissao: Permissao,
    #[serde(default)]
    efeitos: Vec<EfeitoDeclarado>,
    #[serde(default = "versao_inicial")]
    versao: u32,
    prazo_campo: Option<String>,
    ao_vencer: Option<String>,
    #[serde(default = "sensibilidade_comum")]
    sensibilidade: String,
    #[serde(default)]
    pedidos: Vec<Pedido>,
}

fn versao_inicial() -> u32 {
    1
}

fn sensibilidade_comum() -> String {
    "comum".into()
}

impl Dominio {
    pub fn carregar(caminho: &Path) -> Result<Dominio, String> {
        let texto =
            std::fs::read_to_string(caminho).map_err(|e| format!("{}: {e}", caminho.display()))?;
        Dominio::de_json(&texto)
    }

    pub fn de_json(texto: &str) -> Result<Dominio, String> {
        let declarado: DominioDeclarado = serde_json::from_str(texto).map_err(|e| e.to_string())?;
        let mut dominio = Dominio {
            fontes: declarado.fontes,
            propositos: declarado.propositos,
            ..Dominio::default()
        };
        for relacao in declarado.relacoes {
            let relacao = Self::relacao(relacao)?;
            dominio.relacoes.insert(relacao.nome.clone(), relacao);
        }
        for tipo in declarado.tipos {
            let tipo = dominio.tipo(tipo)?;
            dominio.tipos.insert(tipo.nome.clone(), tipo);
        }
        dominio.validar_pedidos()?;
        Ok(dominio)
    }

    /// Com o domínio inteiro carregado: o pedido cita tipos que existem e papéis que a origem tem; as respostas são
    /// da fonte de quem pede.
    fn validar_pedidos(&self) -> Result<(), String> {
        for tipo in self.tipos.values() {
            for pedido in &tipo.pedidos {
                let Some(alvo) = self.tipos.get(&pedido.tipo) else {
                    return Err(format!(
                        "{}: pedido a tipo desconhecido {}",
                        tipo.nome, pedido.tipo
                    ));
                };
                if !pedido.papeis.contains_key(&alvo.ancora) {
                    return Err(format!(
                        "{}: o pedido a {} precisa dar o papel âncora {}",
                        tipo.nome, alvo.nome, alvo.ancora
                    ));
                }
                for origem in pedido.papeis.values() {
                    if !tipo.papeis.contains(origem) {
                        return Err(format!(
                            "{}: pedido usa papel inexistente {origem}",
                            tipo.nome
                        ));
                    }
                }
                for resposta in pedido.ao_recusar.iter().chain(&pedido.ao_aceitar) {
                    match self.tipos.get(resposta) {
                        Some(r) if r.fonte == tipo.fonte && tipo.papeis.contains(&r.ancora) => {}
                        Some(_) => {
                            return Err(format!(
                                "{}: a resposta {resposta} precisa ser da fonte {} e ancorada num papel da origem",
                                tipo.nome, tipo.fonte
                            ));
                        }
                        None => {
                            return Err(format!(
                                "{}: resposta a tipo desconhecido {resposta}",
                                tipo.nome
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn relacao(dado: RelacaoDeclarada) -> Result<Relacao, String> {
        let tipo = TipoDeValor::de_json(&dado.tipo)?;
        if !dado.invariantes.is_empty() && !tipo.e_quantia() {
            return Err(format!(
                "{}: invariantes de comparação só valem para quantia, não para {}",
                dado.nome,
                tipo.nome()
            ));
        }
        let invariantes = dado
            .invariantes
            .into_iter()
            .map(|i| {
                let Valor::Quantia { q, .. } = i.limite else {
                    return Err(format!(
                        "{}: o limite de uma invariante é uma quantia",
                        i.nome
                    ));
                };
                Ok(Invariante {
                    nome: i.nome,
                    texto: i.texto,
                    comparacao: Comparacao::de(&i.comparacao)?,
                    limite: q,
                    versao: i.versao,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Relacao {
            nome: dado.nome,
            significado: dado.significado,
            tipo,
            dona: dado.dona,
            invariantes,
        })
    }

    /// Falha cedo: um efeito precisa de relação conhecida, e `+=`/`-=` só existem para quantia.
    fn tipo(&self, dado: TipoDeclarado) -> Result<TipoDeAcontecimento, String> {
        let mut efeitos = Vec::with_capacity(dado.efeitos.len());
        for e in dado.efeitos {
            let operacao = Operacao::de(&e.operacao)?;
            let relacao = self
                .relacoes
                .get(&e.relacao)
                .ok_or_else(|| format!("{}: relação desconhecida {}", dado.nome, e.relacao))?;
            if operacao != Operacao::Atribuir && !relacao.tipo.e_quantia() {
                return Err(format!(
                    "{}: {} não vale para {}, do tipo {}",
                    dado.nome,
                    e.operacao,
                    relacao.nome,
                    relacao.tipo.nome()
                ));
            }
            efeitos.push(Efeito {
                papel: e.papel,
                relacao: e.relacao,
                operacao,
                campo: e.campo,
            });
        }
        Ok(TipoDeAcontecimento {
            nome: dado.nome,
            fonte: dado.fonte,
            papeis: dado.papeis,
            ancora: dado.ancora,
            permissao: dado.permissao,
            efeitos,
            versao: dado.versao,
            prazo_campo: dado.prazo_campo,
            ao_vencer: dado.ao_vencer,
            sensibilidade: dado.sensibilidade,
            pedidos: dado.pedidos,
        })
    }
}
