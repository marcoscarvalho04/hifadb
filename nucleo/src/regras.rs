//! Decisão pura de uma escrita (MODELO-DE-REPRESENTACAO.md, seção 9.4).
//!
//! Ordem: permissão → dados → efeitos (em cópia provisória) → invariantes das entidades tocadas.
//! Nenhuma leitura fora das entidades nos papéis do acontecimento, nenhuma escrita.

use serde_json::{Map, Value, json};

use crate::acontecimento::{Acontecimento, Decisao, Recusa};
use crate::dominio::{Dominio, Operacao, TipoDeAcontecimento};
use crate::valor::Valor;

fn recusa(regra: &str, versao: u32, motivo: &str, detalhes: Map<String, Value>) -> Decisao {
    Decisao::Recusada(Recusa {
        regra: regra.into(),
        versao,
        motivo: motivo.into(),
        detalhes,
    })
}

macro_rules! detalhes {
    ($($chave:literal : $valor:expr),* $(,)?) => {{
        let mut mapa = Map::new();
        $(mapa.insert($chave.to_string(), json!($valor));)*
        mapa
    }};
}

fn motivo_de_tipo(regra: &str) -> &'static str {
    if regra == "unidade" {
        "unidade incompatível com a relação"
    } else {
        "valor incompatível com o tipo da relação"
    }
}

/// `cofre:<titular>/<n>`, como texto ou referência: titular em `[a-z0-9:_-]` e `n` inteiro positivo. Qualquer outra
/// forma pode carregar o conteúdo em claro.
fn referencia_do_cofre(valor: &Valor) -> bool {
    let (Valor::Texto { v } | Valor::Referencia { v }) = valor else {
        return false;
    };
    let Some((titular, n)) = v.strip_prefix("cofre:").and_then(|r| r.rsplit_once('/')) else {
        return false;
    };
    !titular.is_empty()
        && titular
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '_' | '-'))
        && !n.is_empty()
        && !n.starts_with('0')
        && n.chars().all(|c| c.is_ascii_digit())
}

pub fn decidir(
    dominio: &Dominio,
    tipo: &TipoDeAcontecimento,
    acontecimento: &Acontecimento,
    ler_estado: impl Fn(&str, &str) -> Option<Valor>,
    pertence: impl Fn(&str) -> bool,
) -> Decisao {
    let permissao = &tipo.permissao;
    if !permissao.autores.contains(&acontecimento.autor) {
        return recusa(
            "permissao",
            tipo.versao,
            &permissao.texto,
            detalhes!("autor": acontecimento.autor),
        );
    }
    if acontecimento.proposito != permissao.proposito {
        return recusa(
            "permissao",
            tipo.versao,
            &permissao.texto,
            detalhes!("proposito": acontecimento.proposito),
        );
    }

    let faltando: Vec<&String> = tipo
        .papeis
        .iter()
        .filter(|p| !acontecimento.papeis.contains_key(*p))
        .collect();
    if !faltando.is_empty() {
        return recusa(
            "dados",
            tipo.versao,
            "papéis obrigatórios ausentes",
            detalhes!("papeis": faltando),
        );
    }

    if let Some(permitidos) = &tipo.dados_permitidos
        && let Some(campo) = acontecimento
            .dados
            .keys()
            .find(|c| !permitidos.contains(*c))
    {
        return recusa(
            "dado_nao_permitido",
            tipo.versao,
            "o tipo não aceita este dado",
            detalhes!("campo": campo),
        );
    }

    // Em ordem de primeiro toque, como a implementação de referência: as invariantes são verificadas nessa ordem.
    let mut provisorio: Vec<((String, String), Valor)> = Vec::new();
    for efeito in &tipo.efeitos {
        let relacao = &dominio.relacoes[&efeito.relacao];
        if relacao.dona != tipo.fonte {
            return recusa(
                "dono_unico",
                tipo.versao,
                "um acontecimento só altera estado da própria fonte",
                detalhes!("relacao": relacao.nome, "dona": relacao.dona, "fonte": tipo.fonte),
            );
        }
        let entidade = &acontecimento.papeis[&efeito.papel];
        if !pertence(entidade) {
            return recusa(
                "particao_unica",
                tipo.versao,
                "efeito em entidade de outra partição",
                detalhes!("entidade": entidade),
            );
        }
        let Some(valor) = acontecimento.dados.get(&efeito.campo) else {
            return recusa(
                "dados",
                tipo.versao,
                "campo ausente",
                detalhes!("campo": efeito.campo),
            );
        };
        if let Some((regra, extra)) = relacao.tipo.problema(valor) {
            let mut completo = detalhes!("relacao": relacao.nome);
            completo.extend(extra);
            return recusa(regra, tipo.versao, motivo_de_tipo(regra), completo);
        }
        if relacao.pessoal && !referencia_do_cofre(valor) {
            return recusa(
                "conteudo_pessoal_fora_do_cofre",
                tipo.versao,
                "conteúdo pessoal fica no cofre; no grafo vai só a referência",
                detalhes!("relacao": relacao.nome),
            );
        }

        let chave = (entidade.clone(), relacao.nome.clone());
        let posicao = provisorio.iter().position(|(c, _)| *c == chave);
        let novo = match efeito.operacao {
            Operacao::Atribuir => valor.clone(),
            Operacao::Somar | Operacao::Subtrair => {
                // `+=` e `-=` só existem para quantia: a carga do domínio garante.
                let Valor::Quantia { q: delta, u } = valor else {
                    unreachable!("validado pelo tipo da relação")
                };
                let atual = match posicao {
                    Some(i) => Some(provisorio[i].1.clone()),
                    None => ler_estado(entidade, &relacao.nome),
                };
                let base = match atual {
                    Some(Valor::Quantia { q, .. }) => q,
                    _ => 0,
                };
                let sinal = if efeito.operacao == Operacao::Somar {
                    1
                } else {
                    -1
                };
                Valor::Quantia {
                    q: base + sinal * delta,
                    u: u.clone(),
                }
            }
        };
        match posicao {
            Some(i) => provisorio[i].1 = novo,
            None => provisorio.push((chave, novo)),
        }
    }

    for ((entidade, nome_relacao), novo) in &provisorio {
        let Valor::Quantia { q, u } = novo else {
            continue;
        };
        for invariante in &dominio.relacoes[nome_relacao].invariantes {
            if !invariante.comparacao.vale(*q, invariante.limite) {
                return recusa(
                    &invariante.nome,
                    invariante.versao,
                    &invariante.texto,
                    detalhes!(
                        "entidade": entidade,
                        "relacao": nome_relacao,
                        "valor_resultante": q,
                        "unidade": u,
                    ),
                );
            }
        }
    }

    let efeitos = provisorio
        .into_iter()
        .map(|((e, r), v)| (e, r, v))
        .collect();
    Decisao::Aceita { id: None, efeitos }
}
