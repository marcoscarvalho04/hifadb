//! `memoria mcp`: um servidor MCP em stdio, escrito à mão sobre JSON-RPC 2.0, uma mensagem por linha. O stdout é só
//! do protocolo: qualquer outra coisa vai ao stderr.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

use crate::ferramentas::{self, Contexto};
use crate::servidor::VERSAO;

/// As revisões do protocolo que este servidor conhece, da mais antiga à mais nova. O Claude Code 2.1 tenta antes
/// `server/discover` (revisão 2026-07-28), e com `-32601` cai no `initialize` com 2025-11-25.
const REVISOES: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

const ERRO_DE_LEITURA: i64 = -32700;
const PEDIDO_INVALIDO: i64 = -32600;
const METODO_DESCONHECIDO: i64 = -32601;
const PARAMETRO_INVALIDO: i64 = -32602;

/// Lê pedidos até o fim da entrada e responde cada um numa linha.
pub fn servir(
    entrada: impl BufRead,
    mut saida: impl Write,
    mut contexto: Contexto,
) -> io::Result<()> {
    for linha in entrada.lines() {
        let linha = linha?;
        if linha.trim().is_empty() {
            continue;
        }
        if let Some(resposta) = responder(&linha, &mut contexto) {
            serde_json::to_writer(&mut saida, &resposta)?;
            saida.write_all(b"\n")?;
            saida.flush()?;
        }
    }
    Ok(())
}

/// A resposta a uma linha, ou nada quando ela é notificação ou resposta do cliente.
fn responder(linha: &str, contexto: &mut Contexto) -> Option<Value> {
    let mensagem: Value = match serde_json::from_str(linha) {
        Ok(mensagem) => mensagem,
        Err(e) => {
            return Some(erro(
                Value::Null,
                ERRO_DE_LEITURA,
                &format!("JSON inválido: {e}"),
            ));
        }
    };
    let Some(metodo) = mensagem["method"].as_str() else {
        if mensagem.is_object()
            && (mensagem.get("result").is_some() || mensagem.get("error").is_some())
        {
            return None;
        }
        return Some(erro(
            Value::Null,
            PEDIDO_INVALIDO,
            "esperava um objeto JSON-RPC com method",
        ));
    };
    let id = mensagem.get("id").cloned()?;
    let parametros = &mensagem["params"];
    Some(match metodo {
        "initialize" => {
            if let Some(nome) = parametros["clientInfo"]["name"].as_str() {
                contexto.agente = nome.to_string();
            }
            sucesso(id, inicializar(parametros["protocolVersion"].as_str()))
        }
        "ping" => sucesso(id, json!({})),
        "tools/list" => sucesso(id, json!({"tools": ferramentas::definicoes()})),
        "tools/call" => chamar_ferramenta(id, parametros, contexto),
        _ => erro(
            id,
            METODO_DESCONHECIDO,
            &format!("método desconhecido: {metodo}"),
        ),
    })
}

fn inicializar(pedida: Option<&str>) -> Value {
    json!({
        "protocolVersion": revisao(pedida),
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "memoria", "version": VERSAO},
    })
}

/// A revisão pedida, quando é conhecida; senão a mais nova que se conhece.
fn revisao(pedida: Option<&str>) -> &'static str {
    REVISOES
        .iter()
        .find(|r| Some(**r) == pedida)
        .unwrap_or(&REVISOES[REVISOES.len() - 1])
}

fn chamar_ferramenta(id: Value, parametros: &Value, contexto: &Contexto) -> Value {
    let Some(nome) = parametros["name"].as_str() else {
        return erro(id, PARAMETRO_INVALIDO, "falta o nome da ferramenta");
    };
    let sem_argumentos = json!({});
    let argumentos = parametros
        .get("arguments")
        .filter(|a| a.is_object())
        .unwrap_or(&sem_argumentos);
    match ferramentas::chamar(nome, argumentos, contexto) {
        Some(resultado) => sucesso(
            id,
            json!({
                "content": [{"type": "text", "text": resultado.texto}],
                "isError": resultado.erro,
            }),
        ),
        None => erro(
            id,
            PARAMETRO_INVALIDO,
            &format!("ferramenta desconhecida: {nome}"),
        ),
    }
}

fn sucesso(id: Value, resultado: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": resultado})
}

fn erro(id: Value, codigo: i64, mensagem: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": codigo, "message": mensagem}})
}

#[cfg(test)]
mod testes {
    use super::*;

    /// C1: a revisão pedida, quando conhecida; senão a mais nova.
    #[test]
    fn c1_revisao_pedida_ou_a_mais_nova() {
        assert_eq!(revisao(Some("2025-06-18")), "2025-06-18");
        assert_eq!(revisao(Some("2024-11-05")), "2024-11-05");
        assert_eq!(revisao(Some("2099-01-01")), "2025-11-25");
        assert_eq!(revisao(None), "2025-11-25");
    }
}
