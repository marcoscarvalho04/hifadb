//! Relações e tipos de acontecimento, declarados em JSON (conformidade/LEIAME.md, seção "Domínio").
//!
//! Um domínio inválido falha ao carregar, antes de qualquer escrita.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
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
    /// Em quantas cotas o estado de uma entidade pode ser dividido (ARQUITETURA 3.6; spec 16).
    pub cotas: Option<u32>,
    /// O valor é conteúdo pessoal: no grafo fica só a referência ao cofre (MODELO 11.1).
    pub pessoal: bool,
    /// Em quais projeções físicas a relação aparece (MODELO 13).
    pub perfil_de_uso: Option<String>,
}

/// Os perfis de uso do MODELO 13.
pub const PERFIS_DE_USO: [&str; 4] = [
    "quente_pontual",
    "ligacao",
    "historico_analitico",
    "textual",
];

impl Relacao {
    /// A relação tem projeção colunar.
    pub fn colunar(&self) -> bool {
        matches!(
            self.perfil_de_uso.as_deref(),
            Some("quente_pontual" | "historico_analitico")
        )
    }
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
    /// Se declarado, só estes campos podem vir nos dados (o esquecimento não carrega conteúdo, MODELO 11.3).
    pub dados_permitidos: Option<BTreeSet<String>>,
    /// O que o acontecimento é, em linguagem natural: o ecossistema descreve a si mesmo (P13; spec 52).
    pub significado: String,
    /// Papel -> o que a entidade nesse papel é no acontecimento.
    pub significado_dos_papeis: BTreeMap<String, String>,
    /// Campo dos dados -> o que ele guarda.
    pub significado_dos_dados: BTreeMap<String, String>,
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

/// Um modelo de acordo entre fontes (MODELO 12.4): os passos de cada parte e a compensação quando ele se desfaz.
#[derive(Clone, Debug, Deserialize)]
pub struct ModeloDeAcordo {
    pub passos: Vec<PassoDeAcordo>,
    #[serde(default)]
    pub ao_desfazer: Vec<Compensacao>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PassoDeAcordo {
    pub nome: String,
    /// O tipo de acontecimento que cumpre o passo.
    pub tipo: String,
    /// O papel cuja entidade é o objeto do passo (a reserva, o pedido).
    pub objeto: String,
    /// Tipos que, sobre o mesmo objeto, desfazem o passo.
    #[serde(default)]
    pub desfeito_por: Vec<String>,
}

/// O que o cartório pede a uma parte quando o acordo se desfaz. O dono decide pelas próprias regras.
#[derive(Clone, Debug, Deserialize)]
pub struct Compensacao {
    pub tipo: String,
    /// Papel no acontecimento pedido -> `<passo>.<papel>` no acontecimento que cumpriu o passo.
    pub papeis: BTreeMap<String, String>,
    #[serde(default)]
    pub dados: BTreeMap<String, Valor>,
    pub proposito: String,
}

pub const FONTE_DO_CARTORIO: &str = "cartorio";
pub const AUTOR_DAS_COTAS: &str = "sistema:cotas";
pub const FONTE_DA_INFERENCIA: &str = "inferencia";
pub const FONTE_DO_COFRE: &str = "cofre";
pub const AUTOR_DO_COFRE: &str = "sistema:cofre";
/// O propósito com que o cofre registra uma leitura de conteúdo pessoal (spec 54).
pub const PROPOSITO_DA_LEITURA_DO_COFRE: &str = "registrar_leitura";

/// Um prefixo de titular segue a regra de nome do cofre e não termina em `:` (spec 53).
fn prefixo_de_titular_valido(prefixo: &str) -> bool {
    !prefixo.is_empty()
        && !prefixo.ends_with(':')
        && prefixo
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '_' | '-'))
}

impl Dominio {
    /// A entidade é de um titular declarado: começa por `<prefixo>:`.
    pub fn e_de_titular(&self, entidade: &str) -> bool {
        self.titulares.iter().any(|p| {
            entidade
                .strip_prefix(p.as_str())
                .is_some_and(|resto| resto.starts_with(':'))
        })
    }
}
pub const AUTOR_DA_INFERENCIA: &str = "agente:inferencia";

/// O que a inferência barata compara (MODELO 8; MANIFESTO P21, P22).
#[derive(Clone, Debug, Deserialize)]
pub struct DeclaracaoDeInferencia {
    pub chaves: Vec<ChaveDeIdentidade>,
    /// Quem pode promover um entendimento a estado, e compensar a promoção.
    #[serde(default)]
    pub autoridades: Vec<String>,
    /// Certeza, em milésimos, a partir da qual o próprio agente promove.
    pub promover_a_partir_de: Option<i64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChaveDeIdentidade {
    pub nome: String,
    pub degrau: Degrau,
    /// Em milésimos.
    pub certeza: i64,
    /// Cada componente é uma lista de relações equivalentes (uma por fonte, em geral).
    pub componentes: Vec<Vec<String>>,
}

/// Os degraus baratos da escada de custos, do mais barato ao mais caro (P21).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Degrau {
    Identificador,
    Estrutura,
}
pub const PROPOSITO_DAS_COTAS: &str = "repassar_cota";

/// `repasse_de_<relacao>` e `recebimento_de_<relacao>`.
pub fn nomes_do_repasse(relacao: &str) -> (String, String) {
    (
        format!("repasse_de_{relacao}"),
        format!("recebimento_de_{relacao}"),
    )
}

/// Um tipo que o próprio núcleo acrescenta ao domínio: ancorado no primeiro papel, sem efeitos nem pedidos.
fn tipo_interno(
    nome: &str,
    fonte: &str,
    papeis: &[&str],
    autores: &[String],
    proposito: &str,
) -> TipoDeAcontecimento {
    TipoDeAcontecimento {
        nome: nome.into(),
        fonte: fonte.into(),
        papeis: papeis.iter().map(|p| p.to_string()).collect(),
        ancora: papeis[0].into(),
        permissao: Permissao {
            texto: format!("Acrescentado pelo núcleo: {proposito}."),
            autores: autores.iter().cloned().collect(),
            proposito: proposito.into(),
        },
        efeitos: Vec::new(),
        versao: 1,
        prazo_campo: None,
        ao_vencer: None,
        sensibilidade: "comum".into(),
        pedidos: Vec::new(),
        dados_permitidos: None,
        significado: String::new(),
        significado_dos_papeis: BTreeMap::new(),
        significado_dos_dados: BTreeMap::new(),
    }
}
pub const AUTOR_DO_CARTORIO: &str = "sistema:cartorio";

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
    /// Modelos de acordo entre fontes (spec 15).
    pub acordos: BTreeMap<String, ModeloDeAcordo>,
    /// Chaves de identidade e autoridades da inferência barata (spec 19).
    pub inferencia: Option<DeclaracaoDeInferencia>,
    /// Prefixos das entidades que são pessoas: o identificador delas só o cofre emite (spec 53).
    pub titulares: Vec<String>,
    /// O que é cada espécie de entidade e a relação que lhe serve de rótulo (spec 56).
    pub especies: BTreeMap<String, Especie>,
}

/// Uma espécie de entidade: o identificador sem o último segmento (`fornecedor:pj:0123` é `fornecedor:pj`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Especie {
    #[serde(default)]
    pub significado: String,
    /// A relação cujo valor vigente nomeia a entidade numa lista.
    pub rotulo: Option<String>,
}

/// A espécie de uma entidade: o identificador sem o último segmento.
pub fn especie_de(entidade: &str) -> &str {
    entidade
        .rsplit_once(':')
        .map_or(entidade, |(especie, _)| especie)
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
    #[serde(default)]
    acordos: BTreeMap<String, ModeloDeAcordo>,
    inferencia: Option<DeclaracaoDeInferencia>,
    #[serde(default)]
    titulares: Vec<String>,
    #[serde(default)]
    especies: BTreeMap<String, Especie>,
}

#[derive(Deserialize)]
struct RelacaoDeclarada {
    nome: String,
    significado: String,
    tipo: Value,
    dona: String,
    #[serde(default)]
    invariantes: Vec<InvarianteDeclarada>,
    cotas: Option<u32>,
    #[serde(default)]
    pessoal: bool,
    perfil_de_uso: Option<String>,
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
    dados_permitidos: Option<BTreeSet<String>>,
    #[serde(default)]
    significado: String,
    #[serde(default)]
    significado_dos_papeis: BTreeMap<String, String>,
    #[serde(default)]
    significado_dos_dados: BTreeMap<String, String>,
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
            acordos: declarado.acordos,
            inferencia: declarado.inferencia,
            titulares: declarado.titulares,
            especies: declarado.especies,
            ..Dominio::default()
        };
        if let Some(p) = dominio
            .titulares
            .iter()
            .find(|p| !prefixo_de_titular_valido(p))
        {
            return Err(format!(
                "prefixo de titular inválido: {p:?} (minúsculas, dígitos, `:`, `_` e `-`, sem `:` no fim)"
            ));
        }
        for relacao in declarado.relacoes {
            let relacao = Self::relacao(relacao)?;
            dominio.relacoes.insert(relacao.nome.clone(), relacao);
        }
        if let Some((especie, rotulo)) = dominio.especies.iter().find_map(|(e, d)| {
            d.rotulo
                .as_ref()
                .filter(|r| !dominio.relacoes.contains_key(*r))
                .map(|r| (e, r))
        }) {
            return Err(format!(
                "espécie {especie}: rótulo de relação desconhecida {rotulo}"
            ));
        }
        for tipo in declarado.tipos {
            let tipo = dominio.tipo(tipo)?;
            dominio.tipos.insert(tipo.nome.clone(), tipo);
        }
        dominio.acrescentar_repasses()?;
        dominio.acrescentar_inferencia()?;
        dominio.acrescentar_cofre();
        dominio.validar_pedidos()?;
        dominio.validar_acordos()?;
        if !dominio.acordos.is_empty() {
            dominio.acrescentar_cartorio();
        }
        Ok(dominio)
    }

    fn validar_acordos(&self) -> Result<(), String> {
        for (nome, modelo) in &self.acordos {
            for passo in &modelo.passos {
                let Some(tipo) = self.tipos.get(&passo.tipo) else {
                    return Err(format!(
                        "acordo {nome}: passo {} de tipo desconhecido {}",
                        passo.nome, passo.tipo
                    ));
                };
                if !tipo.papeis.contains(&passo.objeto) {
                    return Err(format!(
                        "acordo {nome}: {} não tem o papel {}",
                        tipo.nome, passo.objeto
                    ));
                }
                if let Some(t) = passo
                    .desfeito_por
                    .iter()
                    .find(|t| !self.tipos.contains_key(*t))
                {
                    return Err(format!("acordo {nome}: desfeito por tipo desconhecido {t}"));
                }
            }
            for c in &modelo.ao_desfazer {
                if !self.tipos.contains_key(&c.tipo) {
                    return Err(format!(
                        "acordo {nome}: compensação de tipo desconhecido {}",
                        c.tipo
                    ));
                }
                for origem in c.papeis.values() {
                    let passo = origem.split('.').next().unwrap_or_default();
                    if !modelo.passos.iter().any(|p| p.nome == passo) {
                        return Err(format!(
                            "acordo {nome}: compensação cita passo desconhecido {origem}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Para cada relação com cotas, o repasse (sai de uma cota) pede o recebimento (entra na outra).
    fn acrescentar_repasses(&mut self) -> Result<(), String> {
        let com_cotas: Vec<Relacao> = self
            .relacoes
            .values()
            .filter(|r| r.cotas.is_some())
            .cloned()
            .collect();
        for r in com_cotas {
            let (repasse, recebimento) = nomes_do_repasse(&r.nome);
            if self.tipos.contains_key(&repasse) || self.tipos.contains_key(&recebimento) {
                return Err(format!(
                    "{}: {repasse} e {recebimento} são tipos reservados às cotas",
                    r.nome
                ));
            }
            let autores = [AUTOR_DAS_COTAS.to_string(), format!("fonte:{}", r.dona)];
            let efeito = |papel: &str, operacao| Efeito {
                papel: papel.into(),
                relacao: r.nome.clone(),
                operacao,
                campo: "quantidade".into(),
            };
            let mut saida = tipo_interno(
                &repasse,
                &r.dona,
                &["de", "para"],
                &autores,
                PROPOSITO_DAS_COTAS,
            );
            saida.efeitos = vec![efeito("de", Operacao::Subtrair)];
            saida.pedidos = vec![Pedido {
                tipo: recebimento.clone(),
                papeis: BTreeMap::from([
                    ("para".into(), "para".into()),
                    ("de".into(), "de".into()),
                ]),
                dados: BTreeMap::from([("quantidade".into(), "quantidade".into())]),
                proposito: PROPOSITO_DAS_COTAS.into(),
                ao_recusar: None,
                ao_aceitar: None,
            }];
            let mut entrada = tipo_interno(
                &recebimento,
                &r.dona,
                &["para", "de"],
                &autores,
                PROPOSITO_DAS_COTAS,
            );
            entrada.efeitos = vec![efeito("para", Operacao::Somar)];
            self.tipos.insert(repasse, saida);
            self.tipos.insert(recebimento, entrada);
        }
        Ok(())
    }

    /// Havendo conteúdo pessoal, o esquecimento de um titular é um acontecimento sem conteúdo (MODELO 11.3).
    fn acrescentar_cofre(&mut self) {
        if self.titulares.is_empty() && !self.relacoes.values().any(|r| r.pessoal) {
            return;
        }
        // Cada leitura de conteúdo pessoal pela porta fica registrada, sem o conteúdo (spec 54).
        let mut lido = tipo_interno(
            "conteudo_lido",
            FONTE_DO_COFRE,
            &["titular", "leitor"],
            &[AUTOR_DO_COFRE.to_string()],
            PROPOSITO_DA_LEITURA_DO_COFRE,
        );
        lido.dados_permitidos = Some(BTreeSet::from([
            "referencia".to_string(),
            "proposito".to_string(),
        ]));
        self.tipos.insert(lido.nome.clone(), lido);
        let mut tipo = tipo_interno(
            "titular_esquecido",
            FONTE_DO_COFRE,
            &["titular"],
            &[AUTOR_DO_COFRE.to_string()],
            "esquecer",
        );
        tipo.dados_permitidos = Some(BTreeSet::from([
            "finalidades".to_string(),
            "base".to_string(),
        ]));
        self.tipos.insert(tipo.nome.clone(), tipo);
    }

    /// O entendimento é entidade da fonte `inferencia`; sua situação é estado dela, e nunca das entidades comparadas.
    fn acrescentar_inferencia(&mut self) -> Result<(), String> {
        let Some(declaracao) = self.inferencia.clone() else {
            return Ok(());
        };
        for chave in &declaracao.chaves {
            if chave.componentes.is_empty() || chave.componentes.iter().any(Vec::is_empty) {
                return Err(format!(
                    "chave de identidade {}: componentes vazios",
                    chave.nome
                ));
            }
            if !(0..=1000).contains(&chave.certeza) {
                return Err(format!(
                    "chave de identidade {}: certeza fora de 0..=1000",
                    chave.nome
                ));
            }
            if let Some(r) = chave
                .componentes
                .iter()
                .flatten()
                .find(|r| !self.relacoes.contains_key(*r))
            {
                return Err(format!(
                    "chave de identidade {}: relação desconhecida {r}",
                    chave.nome
                ));
            }
        }
        self.relacoes.insert(
            "situacao_do_entendimento".into(),
            Relacao {
                nome: "situacao_do_entendimento".into(),
                significado:
                    "Situação de um entendimento: vigente, a reavaliar, promovido ou desfeito"
                        .into(),
                tipo: TipoDeValor::Texto,
                dona: FONTE_DA_INFERENCIA.into(),
                invariantes: Vec::new(),
                cotas: None,
                pessoal: false,
                perfil_de_uso: None,
            },
        );
        let situacao = Efeito {
            papel: "entendimento".into(),
            relacao: "situacao_do_entendimento".into(),
            operacao: Operacao::Atribuir,
            campo: "situacao".into(),
        };
        let agente = [AUTOR_DA_INFERENCIA.to_string()];
        // Um entendimento herda a sensibilidade da evidência (MODELO 10.3): uma variante por sensibilidade.
        let mut sensibilidades: BTreeSet<String> = self
            .tipos
            .values()
            .map(|t| t.sensibilidade.clone())
            .collect();
        sensibilidades.insert("comum".into());
        for s in sensibilidades {
            let nome = if s == "comum" {
                "entendimento".to_string()
            } else {
                format!("entendimento_{s}")
            };
            let mut tipo = tipo_interno(
                &nome,
                FONTE_DA_INFERENCIA,
                &["entendimento", "a", "b"],
                &agente,
                "inferir",
            );
            tipo.efeitos = vec![situacao.clone()];
            tipo.sensibilidade = s;
            self.tipos.insert(nome, tipo);
        }
        let mut reavaliacao = tipo_interno(
            "reavaliacao",
            FONTE_DA_INFERENCIA,
            &["entendimento"],
            &agente,
            "reavaliar",
        );
        reavaliacao.efeitos = vec![situacao.clone()];
        let mut promotores = declaracao.autoridades.clone();
        if declaracao.promover_a_partir_de.is_some() {
            promotores.push(AUTOR_DA_INFERENCIA.into());
        }
        let mut promocao = tipo_interno(
            "promocao",
            FONTE_DA_INFERENCIA,
            &["entendimento"],
            &promotores,
            "promover",
        );
        promocao.efeitos = vec![situacao.clone()];
        let mut compensacao = tipo_interno(
            "compensacao_de_promocao",
            FONTE_DA_INFERENCIA,
            &["entendimento"],
            &declaracao.autoridades,
            "compensar_promocao",
        );
        compensacao.efeitos = vec![situacao];
        for tipo in [reavaliacao, promocao, compensacao] {
            self.tipos.insert(tipo.nome.clone(), tipo);
        }
        Ok(())
    }

    /// A situação de um acordo é estado da fonte do cartório, escrito por um tipo só dele.
    fn acrescentar_cartorio(&mut self) {
        self.relacoes.insert(
            "situacao_do_acordo".into(),
            Relacao {
                nome: "situacao_do_acordo".into(),
                significado: "Situação derivada de um acordo entre fontes".into(),
                tipo: TipoDeValor::Texto,
                dona: FONTE_DO_CARTORIO.into(),
                invariantes: Vec::new(),
                cotas: None,
                pessoal: false,
                perfil_de_uso: None,
            },
        );
        let mut testemunho = tipo_interno(
            "testemunho",
            FONTE_DO_CARTORIO,
            &["acordo"],
            &[AUTOR_DO_CARTORIO.to_string()],
            "testemunhar",
        );
        testemunho.efeitos = vec![Efeito {
            papel: "acordo".into(),
            relacao: "situacao_do_acordo".into(),
            operacao: Operacao::Atribuir,
            campo: "situacao".into(),
        }];
        self.tipos.insert("testemunho".into(), testemunho);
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
                        Some(r) if r.fonte == tipo.fonte && r.ancora == tipo.ancora => {}
                        Some(_) => {
                            return Err(format!(
                                "{}: a resposta {resposta} precisa ser da fonte {} e ter a âncora da origem",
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
        let invariantes: Vec<Invariante> = dado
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
        if let Some(perfil) = &dado.perfil_de_uso
            && !PERFIS_DE_USO.contains(&perfil.as_str())
        {
            return Err(format!(
                "{}: perfil de uso desconhecido: {perfil}",
                dado.nome
            ));
        }
        if let Some(n) = dado.cotas {
            // Cada cota >= 0 garante total >= 0; com outro limite ou outra comparação a soma não preserva nada.
            let somavel = tipo.e_quantia()
                && invariantes
                    .iter()
                    .all(|i| i.comparacao == Comparacao::MaiorOuIgual && i.limite == 0);
            if n < 2 || !somavel {
                return Err(format!(
                    "{}: cotas pedem quantia, ao menos 2 cotas e só invariantes >= 0",
                    dado.nome
                ));
            }
        }
        Ok(Relacao {
            nome: dado.nome,
            significado: dado.significado,
            tipo,
            dona: dado.dona,
            invariantes,
            cotas: dado.cotas,
            pessoal: dado.pessoal,
            perfil_de_uso: dado.perfil_de_uso,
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
        if let Some(papel) = dado
            .significado_dos_papeis
            .keys()
            .find(|p| !dado.papeis.contains(p))
        {
            return Err(format!(
                "{}: significado de papel que o tipo não tem: {papel}",
                dado.nome
            ));
        }
        if let Some(permitidos) = &dado.dados_permitidos
            && let Some(campo) = dado
                .significado_dos_dados
                .keys()
                .find(|c| !permitidos.contains(*c))
        {
            return Err(format!(
                "{}: significado de campo fora dos dados permitidos: {campo}",
                dado.nome
            ));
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
            dados_permitidos: dado.dados_permitidos,
            significado: dado.significado,
            significado_dos_papeis: dado.significado_dos_papeis,
            significado_dos_dados: dado.significado_dos_dados,
        })
    }
}
