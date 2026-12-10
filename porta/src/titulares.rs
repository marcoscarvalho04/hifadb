//! O cofre servido pela porta: emitir o identificador opaco de uma pessoa (spec 53), esquecê-la, e guardar e ler o
//! conteúdo pessoal dela com o propósito igual à finalidade, deixando rastro de cada leitura (spec 54).

use std::collections::BTreeMap;
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use cofre::esquecedor::titular_esquecido;
use nucleo::dominio::{AUTOR_DO_COFRE, PROPOSITO_DA_LEITURA_DO_COFRE};
use nucleo::{Acontecimento, Decisao, Recusa, Valor};
use serde::Deserialize;
use serde_json::{Map, json};

use crate::{Contexto, Quem, Saida, corpo, decidir_nos_donos, decisao_json, erro, parametro};

pub(crate) const REGRA: &str = "titular_nao_emitido";
pub(crate) const SO_PORTA_UNICA: &str =
    "o cofre só existe em porta única: sem `nos` e sem `replica_de`";

fn cofre(contexto: &Contexto) -> Result<&cofre::Cofre, Saida> {
    contexto.cofre.as_ref().ok_or((409, erro(SO_PORTA_UNICA)))
}

fn falha(e: io::Error) -> Saida {
    match e.kind() {
        io::ErrorKind::InvalidInput => (400, erro(&e.to_string())),
        io::ErrorKind::NotFound => (404, erro(&e.to_string())),
        _ => (500, erro(&e.to_string())),
    }
}

fn agora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn nao_emitido(entidade: &str) -> Recusa {
    let mut detalhes = Map::new();
    detalhes.insert("entidade".into(), json!(entidade));
    Recusa {
        regra: REGRA.into(),
        versao: 1,
        motivo: "o identificador de um titular só o cofre emite (POST /titular)".into(),
        detalhes,
    }
}

/// A primeira entidade de titular que o acontecimento nomeia, num papel ou num dado do tipo referência, e que o
/// cofre não emitiu.
pub(crate) fn alheia(contexto: &Contexto, acontecimento: &Acontecimento) -> Option<Recusa> {
    let cofre = contexto.cofre.as_ref()?;
    if contexto.dominio.titulares.is_empty() {
        return None;
    }
    let referencias = acontecimento.dados.values().filter_map(|v| match v {
        Valor::Referencia { v } => Some(v),
        _ => None,
    });
    acontecimento
        .papeis
        .values()
        .chain(referencias)
        .find(|e| contexto.dominio.e_de_titular(e) && !cofre.emitido(e))
        .map(|e| nao_emitido(e))
}

/// Um acontecimento do próprio cofre: não passa pela conferência de autor de quem pediu (P15), porque quem escreve é
/// o cofre.
fn registrar(contexto: &Contexto, acontecimento: Acontecimento) -> Result<Decisao, Saida> {
    let decisao = decidir_nos_donos(contexto, std::slice::from_ref(&acontecimento), false)?
        .pop()
        .expect("uma decisão por acontecimento");
    if decisao.aceita() {
        Ok(decisao)
    } else {
        Err((
            500,
            json!({"erro": "o cofre não conseguiu registrar", "decisao": decisao_json(&decisao)}),
        ))
    }
}

#[derive(Deserialize)]
struct PedidoDeTitular {
    tipo: String,
    chave: String,
    proposito: String,
}

/// `POST /titular`: a entidade opaca da pessoa de chave natural `chave`.
pub(crate) fn emitir(
    contexto: &Contexto,
    quem: &Quem,
    pedido: &crate::Pedido,
) -> Result<Saida, Saida> {
    let p: PedidoDeTitular = corpo(pedido)?;
    quem.concedido(&p.proposito)?;
    if !contexto.dominio.titulares.contains(&p.tipo) {
        return Err((
            400,
            erro(&format!("{} não é um tipo de titular do domínio", p.tipo)),
        ));
    }
    let entidade = cofre(contexto)?.emitir(&p.tipo, &p.chave).map_err(falha)?;
    Ok((200, json!({"entidade": entidade})))
}

#[derive(Deserialize)]
struct PedidoDeEsquecimento {
    titular: String,
    finalidades: Vec<String>,
    base: String,
    proposito: String,
}

/// O esquecimento fica registrado antes de as chaves serem destruídas: uma queda entre os dois é refeita com o mesmo
/// pedido, e a chave de idempotência evita o segundo registro.
fn esquecer_registrando(
    contexto: &Contexto,
    titular: &str,
    finalidades: &[String],
    base: &str,
    chave: String,
) -> Result<(Decisao, Vec<String>), Saida> {
    let cofre = cofre(contexto)?;
    let decisao = registrar(
        contexto,
        titular_esquecido(titular, finalidades, base, Some(chave)),
    )?;
    let destruidas = cofre.esquecer(titular, finalidades).map_err(falha)?;
    Ok((decisao, destruidas))
}

/// `POST /esquecer`: só responde depois de as chaves serem destruídas.
pub(crate) fn esquecer(
    contexto: &Contexto,
    quem: &Quem,
    pedido: &crate::Pedido,
) -> Result<Saida, Saida> {
    let p: PedidoDeEsquecimento = corpo(pedido)?;
    if p.proposito != "esquecer" {
        return Err((400, erro("o propósito de um esquecimento é `esquecer`")));
    }
    quem.concedido(&p.proposito)?;
    if p.finalidades.is_empty() {
        return Err((400, erro("falta ao menos uma finalidade")));
    }
    let mut finalidades = p.finalidades.clone();
    finalidades.sort();
    let chave = format!("{}/esquecer/{}", p.titular, finalidades.join(","));
    let (decisao, destruidas) =
        esquecer_registrando(contexto, &p.titular, &p.finalidades, &p.base, chave)?;
    Ok((200, json!({"id": decisao.id(), "destruidas": destruidas})))
}

#[derive(Deserialize)]
struct PedidoDeGuarda {
    titular: String,
    finalidade: String,
    texto: String,
    #[serde(default)]
    validade: Option<i64>,
    proposito: String,
}

fn propria_finalidade(proposito: &str, finalidade: &str) -> Result<(), Saida> {
    if proposito == finalidade {
        Ok(())
    } else {
        Err((
            403,
            erro(&format!(
                "o conteúdo de finalidade {finalidade} só se usa com o propósito {finalidade}"
            )),
        ))
    }
}

/// `POST /cofre`: guarda o texto cifrado com a chave do titular para a finalidade, e devolve a referência.
pub(crate) fn guardar(
    contexto: &Contexto,
    quem: &Quem,
    pedido: &crate::Pedido,
) -> Result<Saida, Saida> {
    let p: PedidoDeGuarda = corpo(pedido)?;
    propria_finalidade(&p.proposito, &p.finalidade)?;
    quem.concedido(&p.proposito)?;
    let cofre = cofre(contexto)?;
    if contexto.dominio.e_de_titular(&p.titular) && !cofre.emitido(&p.titular) {
        return Err((
            400,
            decisao_json(&Decisao::Recusada(nao_emitido(&p.titular))),
        ));
    }
    let referencia = cofre
        .guardar(&p.titular, &p.finalidade, &p.texto, p.validade)
        .map_err(falha)?;
    Ok((200, json!({"referencia": referencia})))
}

fn titular_da_referencia(referencia: &str) -> Result<&str, Saida> {
    referencia
        .strip_prefix("cofre:")
        .and_then(|r| r.rsplit_once('/'))
        .map(|(titular, _)| titular)
        .ok_or_else(|| (400, erro(&format!("referência inválida: {referencia}"))))
}

/// `GET /cofre`: o texto, a quem tem o propósito igual à finalidade. A leitura só responde depois de o
/// `conteudo_lido` ser aceito: não existe leitura sem rastro.
pub(crate) fn ler(
    contexto: &Contexto,
    quem: &Quem,
    pedido: &crate::Pedido,
) -> Result<Saida, Saida> {
    let referencia = parametro(pedido, "referencia")?;
    let proposito = parametro(pedido, "proposito")?;
    quem.concedido(proposito)?;
    let cofre = cofre(contexto)?;
    let titular = titular_da_referencia(referencia)?;
    let Some(finalidade) = cofre.finalidade_de(referencia).map_err(falha)? else {
        return Err((404, erro(&format!("sem conteúdo: {referencia}"))));
    };
    propria_finalidade(proposito, &finalidade)?;
    // A retenção vencida esquece na hora, com o mesmo registro que o leitor de esquecimento faria.
    if cofre
        .vencida(titular, &finalidade, agora())
        .map_err(falha)?
    {
        let chave = format!("{titular}/vencimento/{finalidade}");
        let finalidades = [finalidade.clone()];
        esquecer_registrando(contexto, titular, &finalidades, "retencao_vencida", chave)?;
    }
    let Some(texto) = cofre.ler(referencia).map_err(falha)? else {
        return Err((410, json!({"esquecido": true, "referencia": referencia})));
    };
    let Quem::Participante(participante) = quem else {
        return Err((403, erro("rota de participante, não de nó")));
    };
    let registro = registrar(
        contexto,
        Acontecimento {
            tipo: "conteudo_lido".into(),
            papeis: BTreeMap::from([
                ("titular".into(), titular.to_string()),
                (
                    "leitor".into(),
                    format!("participante:{}", participante.nome),
                ),
            ]),
            dados: BTreeMap::from([
                (
                    "referencia".into(),
                    Valor::Texto {
                        v: referencia.into(),
                    },
                ),
                (
                    "proposito".into(),
                    Valor::Texto {
                        v: proposito.into(),
                    },
                ),
            ]),
            autor: AUTOR_DO_COFRE.into(),
            proposito: PROPOSITO_DA_LEITURA_DO_COFRE.into(),
            chave: None,
        },
    )?;
    Ok((200, json!({"texto": texto, "registro": registro.id()})))
}
