//! `memoria servir`: o servidor do diretório da memória. `memoria estado`: o que há nele, subindo o servidor se
//! preciso. `memoria mcp`: as ferramentas da memória para o Claude Code. `memoria hook`: a captura de uma sessão,
//! chamada pelos hooks. `memoria instalar --mcp | --hooks` e `memoria desinstalar`: o registro no Claude Code.

mod briefing;
mod captura;
mod cliente;
mod diretorio;
mod ferramentas;
mod handoff;
mod hook;
mod ignorar;
mod instalar;
mod mcp;
mod projeto;
mod resumo;
mod saneador;
mod servidor;

use std::io;
use std::process::ExitCode;

use serde_json::{Map, Value, json};

use cliente::Cliente;
use diretorio::{Diretorio, PROPOSITO};
use ferramentas::Contexto;
use servidor::Falha;

const USO: &str = "uso: memoria <servir | estado | mcp | hook | instalar [--mcp [--sim]] [--hooks] | desinstalar>";

/// O agente de cada escrita até o cliente MCP dizer o próprio nome no `initialize`.
const AGENTE_DESCONHECIDO: &str = "desconhecido";

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let Some(subcomando) = argumentos.first() else {
        eprintln!("{USO}");
        return ExitCode::from(2);
    };
    match subcomando.as_str() {
        // O hook resolve o diretório por conta própria: nem um diretório inválido pode fazê-lo sair com erro.
        "hook" => return hook::executar(),
        "instalar" => return instalar::instalar(&argumentos[1..]),
        "desinstalar" => return instalar::desinstalar(),
        _ => {}
    }
    let diretorio = match diretorio::do_ambiente() {
        Ok(raiz) => Diretorio::new(raiz),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    match subcomando.as_str() {
        "servir" => servir(&diretorio),
        "estado" => estado(&diretorio),
        "mcp" => mcp(diretorio),
        _ => {
            eprintln!("{USO}");
            ExitCode::from(2)
        }
    }
}

fn mcp(diretorio: Diretorio) -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let contexto = Contexto {
        diretorio,
        projeto: projeto::do_diretorio(&cwd),
        agente: AGENTE_DESCONHECIDO.into(),
    };
    match mcp::servir(io::stdin().lock(), io::stdout().lock(), contexto) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("memoria mcp encerrou: {e}");
            ExitCode::FAILURE
        }
    }
}

fn servir(diretorio: &Diretorio) -> ExitCode {
    match servidor::servir(diretorio) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Falha::JaHaServidor) => {
            eprintln!(
                "já há servidor da memória em {}: nada foi aberto",
                diretorio.raiz.display()
            );
            ExitCode::FAILURE
        }
        Err(Falha::Io(e)) => {
            servidor::registrar(diretorio, &format!("o servidor não subiu: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn estado(diretorio: &Diretorio) -> ExitCode {
    match ler_estado(diretorio) {
        Ok(estado) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&estado).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn ler_estado(diretorio: &Diretorio) -> io::Result<Value> {
    let cliente = Cliente::conectar(diretorio)?;
    let saude = resposta(cliente.pedir("GET", "/saude", None)?)?;
    let especies =
        resposta(cliente.pedir("GET", &format!("/especies?proposito={PROPOSITO}"), None)?)?;
    let total = |especie: &str| {
        especies["especies"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|e| e["especie"] == especie)
            .and_then(|e| e["entidades"].as_u64())
            .unwrap_or(0)
    };
    let atraso = saude["atraso"]
        .as_object()
        .cloned()
        .unwrap_or_else(Map::new);
    Ok(json!({
        "diretorio": diretorio.raiz,
        "endereco": cliente.anuncio.endereco,
        "versao": cliente.anuncio.versao,
        "paginas": total("pagina"),
        "sessoes": total("sessao"),
        "observacoes": total("observacao"),
        "atraso": atraso,
    }))
}

fn resposta((status, corpo): (u16, Value)) -> io::Result<Value> {
    if status == 200 {
        Ok(corpo)
    } else {
        Err(io::Error::other(format!(
            "a porta respondeu {status}: {corpo}"
        )))
    }
}
