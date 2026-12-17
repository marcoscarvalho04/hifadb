//! `memoria servir`: o servidor do diretório da memória. `memoria estado`: o que há nele, subindo o servidor se
//! preciso. `memoria mcp`: as ferramentas da memória para o Claude Code e o Codex. `memoria hook [--agente codex]`: a
//! captura de uma sessão, chamada pelos hooks. `memoria varrer`: arquiva o que esfriou. `memoria esquecer --sessao
//! <id> | --projeto <id>`: torna ilegível o que as sessões observaram. `memoria instalar [--codex] --mcp | --hooks` e
//! `memoria desinstalar [--codex]`: o registro no Claude Code ou no Codex. `memoria modelo baixar`: os arquivos do
//! modelo de embeddings da busca pelo sentido.
//! `memoria consolidar --sessao <id> | --pendentes`: as páginas duráveis que as sessões deixaram, escritas pelo executor.

mod acessos;
mod briefing;
mod captura;
mod cliente;
mod consolidar;
mod diretorio;
mod esquecimento;
mod ferramentas;
mod handoff;
mod hook;
mod ignorar;
mod instalar;
mod mcp;
mod modelo;
mod progresso;
mod projeto;
mod resumo;
mod saneador;
#[cfg(feature = "sentido")]
mod sentido;
mod servidor;
mod varredura;

use std::io;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use acessos::Acessos;
use cliente::{Cliente, Pedidos};
use diretorio::{Diretorio, PROPOSITO};
use ferramentas::Contexto;
use servidor::Falha;

const USO: &str = "uso: memoria <servir | estado | mcp | hook | varrer | esquecer --sessao <id> | esquecer --projeto <id> \
| instalar [--codex] [--mcp [--sim]] [--hooks] | desinstalar [--codex] | modelo baixar | consolidar --sessao <id> [--tudo] | consolidar --pendentes>";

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
        "hook" => return hook::executar(&argumentos[1..]),
        "instalar" => return instalar::instalar(&argumentos[1..]),
        "desinstalar" => return instalar::desinstalar(&argumentos[1..]),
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
        "varrer" => varrer(&diretorio),
        "esquecer" => esquecer(&diretorio, &argumentos[1..]),
        "consolidar" => consolidar(&diretorio, &argumentos[1..]),
        "modelo" if argumentos[1..] == ["baixar"] => baixar_modelo(&diretorio),
        _ => {
            eprintln!("{USO}");
            ExitCode::from(2)
        }
    }
}

fn mcp(diretorio: Diretorio) -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let acessos = Arc::new(Acessos::default());
    descarregar_acessos_em_segundo_plano(&diretorio, &acessos);
    let contexto = Contexto {
        diretorio: diretorio.clone(),
        projeto: projeto::do_diretorio(&cwd),
        agente: AGENTE_DESCONHECIDO.into(),
        acessos: Arc::clone(&acessos),
    };
    let servido = mcp::servir(io::stdin().lock(), io::stdout().lock(), contexto);
    // A entrada fechou: os acessos que esperavam o próximo lote vão agora, ou se perderiam com o processo.
    descarregar_acessos(&diretorio, &acessos);
    match servido {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("memoria mcp encerrou: {e}");
            ExitCode::FAILURE
        }
    }
}

fn descarregar_acessos_em_segundo_plano(diretorio: &Diretorio, acessos: &Arc<Acessos>) {
    let (diretorio, acessos) = (diretorio.clone(), Arc::clone(acessos));
    thread::spawn(move || {
        loop {
            thread::sleep(acessos::INTERVALO_DO_LOTE);
            descarregar_acessos(&diretorio, &acessos);
        }
    });
}

/// Um acesso que não chega à memória volta a esperar; contar a leitura nunca falha a ferramenta que leu.
fn descarregar_acessos(diretorio: &Diretorio, acessos: &Acessos) {
    if acessos.vazio() {
        return;
    }
    let descarregado = Cliente::conectar(diretorio)
        .map_err(|e| e.to_string())
        .and_then(|cliente| acessos.descarregar(&cliente));
    if let Err(e) = descarregado {
        eprintln!("memoria mcp: os acessos não foram contados ainda: {e}");
    }
}

fn agora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn varrer(diretorio: &Diretorio) -> ExitCode {
    let varrido = Cliente::conectar(diretorio)
        .map_err(|e| e.to_string())
        .and_then(|cliente| {
            varredura::varrer(&cliente, agora(), &diretorio.limites_da_varredura())
        });
    match varrido {
        Ok(arquivadas) => imprimir(&json!({"arquivadas": arquivadas.len(), "paginas": arquivadas})),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn esquecer(diretorio: &Diretorio, argumentos: &[String]) -> ExitCode {
    let (opcao, id) = match argumentos {
        [opcao, id] if !id.trim().is_empty() => (opcao.as_str(), id.as_str()),
        _ => {
            eprintln!("{USO}");
            return ExitCode::from(2);
        }
    };
    let cliente = match Cliente::conectar(diretorio) {
        Ok(cliente) => cliente,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let resposta = match opcao {
        "--sessao" => esquecimento::esquecer_sessao(&cliente, diretorio, id)
            .map(|s| json!({"sessao": s.sessao, "observacoes": s.observacoes})),
        "--projeto" => esquecimento::esquecer_projeto(&cliente, diretorio, id).map(|p| {
            json!({
                "projeto": id,
                "sessoes": p.sessoes.len(),
                "observacoes": p.sessoes.iter().map(|s| s.observacoes).sum::<u64>(),
                "paginas_arquivadas": p.paginas_arquivadas,
            })
        }),
        _ => {
            eprintln!("{USO}");
            return ExitCode::from(2);
        }
    };
    match resposta {
        Ok(resposta) => imprimir(&resposta),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn consolidar(diretorio: &Diretorio, argumentos: &[String]) -> ExitCode {
    let argumentos: Vec<&str> = argumentos.iter().map(String::as_str).collect();
    let mut modo = consolidar::Modo::default();
    let sessao = match argumentos.as_slice() {
        ["--sessao", id, opcoes @ ..] if !id.trim().is_empty() => {
            for opcao in opcoes {
                match *opcao {
                    "--tudo" => modo.tudo = true,
                    "--esperar" => modo.esperar = true,
                    _ => {
                        eprintln!("{USO}");
                        return ExitCode::from(2);
                    }
                }
            }
            Some(*id)
        }
        ["--pendentes"] => None,
        _ => {
            eprintln!("{USO}");
            return ExitCode::from(2);
        }
    };
    let cliente = match Cliente::conectar(diretorio) {
        Ok(cliente) => cliente,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(sessao) = sessao {
        return match consolidar::consolidar_sessao(&cliente, diretorio, sessao, modo) {
            Ok(consolidada) => imprimir(&consolidada.json()),
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    let pendentes = match consolidar::pendentes(&cliente, diretorio) {
        Ok(pendentes) => pendentes,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    // Uma de cada vez: cada executor já usa a máquina inteira, e a falha de uma sessão não impede as outras.
    let mut consolidadas = Vec::new();
    let mut falhas = Vec::new();
    for sessao in pendentes {
        match consolidar::consolidar_sessao(
            &cliente,
            diretorio,
            &sessao,
            consolidar::Modo::default(),
        ) {
            Ok(consolidada) => consolidadas.push(consolidada.json()),
            Err(erro) => falhas.push(json!({"sessao": sessao, "erro": erro})),
        }
    }
    let sem_falha = falhas.is_empty();
    let impresso = imprimir(&json!({"consolidadas": consolidadas, "falhas": falhas}));
    if sem_falha {
        impresso
    } else {
        ExitCode::FAILURE
    }
}

fn baixar_modelo(diretorio: &Diretorio) -> ExitCode {
    let nome = diretorio.sentido().modelo;
    let pasta = diretorio.modelo();
    match modelo::baixar(&pasta, &nome, &mut |aviso| eprintln!("{aviso}")) {
        Ok(()) => {
            if !cfg!(feature = "sentido") {
                eprintln!(
                    "este binário foi compilado sem a feature `sentido` e não usa o modelo: recompile com \
                     `cargo build --release -p memoria --features sentido`"
                );
            }
            imprimir(&json!({"modelo": nome, "pasta": pasta}))
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn imprimir(valor: &Value) -> ExitCode {
    println!(
        "{}",
        serde_json::to_string_pretty(valor).unwrap_or_default()
    );
    ExitCode::SUCCESS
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
        Ok(estado) => imprimir(&estado),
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
    let marcadas = |especie: &str, relacao: &str| -> io::Result<u64> {
        let mut quantas = 0;
        for entidade in cliente.entidades(especie).map_err(io::Error::other)? {
            let valor = cliente.ler(&entidade, relacao).map_err(io::Error::other)?;
            if valor["v"].as_bool() == Some(true) {
                quantas += 1;
            }
        }
        Ok(quantas)
    };
    Ok(json!({
        "diretorio": diretorio.raiz,
        "endereco": cliente.anuncio.endereco,
        "versao": cliente.anuncio.versao,
        "paginas": total("pagina"),
        "sessoes": total("sessao"),
        "observacoes": total("observacao"),
        "paginas_arquivadas": marcadas("pagina", "arquivada")?,
        "sessoes_esquecidas": marcadas("sessao", "esquecida")?,
        "consolidacao": {
            "pendentes": consolidar::pendentes(&cliente, diretorio).map_err(io::Error::other)?.len(),
            "em_andamento": progresso::sessoes_em_andamento(diretorio),
            "a_cada_observacoes": diretorio.consolidacao().a_cada_observacoes,
            "ultima_falha": consolidar::ultima_falha(diretorio),
        },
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
