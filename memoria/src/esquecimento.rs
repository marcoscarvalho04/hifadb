//! `memoria esquecer`: o esquecimento do titular (spec 53) aplicado a uma sessão, ou a todas as de um projeto. A
//! chave da sessão no cofre é destruída pela porta, e o conteúdo das observações fica ilegível em todo lugar ao mesmo
//! tempo. O que o diretório guarda em claro da sessão, fora do registro, sai junto: as anotações do resumo e os
//! eventos que esperam na fila.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Value, json};

use crate::captura::{self, Evento};
use crate::cliente::Pedidos;
use crate::diretorio::{Diretorio, NOME_DO_PARTICIPANTE, PROPOSITO, PROPOSITO_DE_ESQUECER};
use crate::projeto;
use crate::varredura;

const TIPO_ESQUECIDA: &str = "sessao_esquecida";
/// A base do esquecimento no registro: quem pediu foi o dono da memória.
const BASE: &str = "pedido_do_titular";
const MOTIVO_PROJETO_ESQUECIDO: &str = "projeto esquecido";

/// O que `memoria esquecer --sessao` fez.
#[derive(Debug, PartialEq)]
pub struct SessaoEsquecida {
    pub sessao: String,
    pub observacoes: u64,
}

/// O que `memoria esquecer --projeto` fez.
#[derive(Debug, PartialEq)]
pub struct ProjetoEsquecido {
    pub sessoes: Vec<SessaoEsquecida>,
    pub paginas_arquivadas: u64,
}

/// Esquece a sessão e devolve quantas observações dela ficaram ilegíveis.
pub fn esquecer_sessao(
    memoria: &impl Pedidos,
    diretorio: &Diretorio,
    sessao: &str,
) -> Result<SessaoEsquecida, String> {
    let sessao = captura::sessao_valida(sessao).ok_or("o id da sessão está vazio")?;
    let titular = format!("sessao:{sessao}");
    let entradas = memoria.atravessar(
        std::slice::from_ref(&titular),
        &["observacao_registrada"],
        1,
    )?;
    let observacoes = observacoes_da_sessao(&entradas, &titular);
    memoria.pedir_json(
        "POST",
        "/esquecer",
        Some(&json!({
            "titular": titular,
            "finalidades": [PROPOSITO],
            "base": BASE,
            "proposito": PROPOSITO_DE_ESQUECER,
        })),
    )?;
    memoria.pedir_json(
        "POST",
        "/escrever",
        Some(&json!({
            "tipo": TIPO_ESQUECIDA,
            "papeis": {"sessao": titular},
            "dados": {
                "esquecida": {"t": "booleano", "v": true},
                "observacoes": {"t": "quantia", "q": observacoes, "u": "observacoes"},
            },
            "autor": NOME_DO_PARTICIPANTE,
            "proposito": PROPOSITO,
        })),
    )?;
    apagar_rastros_locais(diretorio, &sessao).map_err(|e| {
        format!("a chave foi destruída, mas o que a sessão deixou no diretório não saiu: {e}")
    })?;
    Ok(SessaoEsquecida {
        sessao,
        observacoes,
    })
}

/// Esquece todas as sessões do projeto e arquiva as páginas dele.
pub fn esquecer_projeto(
    memoria: &impl Pedidos,
    diretorio: &Diretorio,
    id: &str,
) -> Result<ProjetoEsquecido, String> {
    let do_projeto = projeto::entidade(id);
    let entradas = memoria.atravessar(
        std::slice::from_ref(&do_projeto),
        &["sessao_iniciada", "pagina_escrita"],
        1,
    )?;
    let mut sessoes = Vec::new();
    for sessao in ligadas(&entradas, "sessao_iniciada", "sessao", &do_projeto) {
        let id = sessao.strip_prefix("sessao:").unwrap_or(&sessao);
        sessoes.push(esquecer_sessao(memoria, diretorio, id)?);
    }
    let mut paginas_arquivadas = 0;
    for pagina in ligadas(&entradas, "pagina_escrita", "pagina", &do_projeto) {
        if memoria.ler(&pagina, "arquivada")?["v"].as_bool() == Some(true) {
            continue;
        }
        memoria.pedir_json(
            "POST",
            "/escrever",
            Some(&varredura::arquivamento(
                &pagina,
                &do_projeto,
                MOTIVO_PROJETO_ESQUECIDO,
            )),
        )?;
        paginas_arquivadas += 1;
    }
    Ok(ProjetoEsquecido {
        sessoes,
        paginas_arquivadas,
    })
}

fn observacoes_da_sessao(entradas: &[Value], titular: &str) -> u64 {
    entradas
        .iter()
        .filter(|e| e["papeis"]["sessao"] == titular)
        .filter_map(|e| e["papeis"]["observacao"].as_str())
        .collect::<BTreeSet<_>>()
        .len() as u64
}

/// As entidades no papel `papel` dos acontecimentos `tipo` do projeto, sem repetir.
fn ligadas(entradas: &[Value], tipo: &str, papel: &str, do_projeto: &str) -> BTreeSet<String> {
    entradas
        .iter()
        .filter(|e| e["tipo"] == tipo && e["papeis"]["projeto"] == do_projeto)
        .filter_map(|e| e["papeis"][papel].as_str().map(str::to_string))
        .collect()
}

/// As anotações do resumo (o primeiro e o último prompt, em claro) e os eventos da sessão que esperam na fila, ou que
/// foram postos de lado nela.
fn apagar_rastros_locais(diretorio: &Diretorio, sessao: &str) -> io::Result<()> {
    match fs::remove_dir_all(diretorio.sessoes().join(sessao)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let fila = diretorio.fila();
    apagar_da_fila(&fila, sessao)?;
    apagar_da_fila(&fila.join("recusados"), sessao)
}

fn apagar_da_fila(pasta: &Path, sessao: &str) -> io::Result<()> {
    let entradas = match fs::read_dir(pasta) {
        Ok(entradas) => entradas,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for arquivo in entradas.filter_map(|e| e.ok().map(|e| e.path())) {
        if !arquivo.is_file() {
            continue;
        }
        let da_sessao = fs::read(&arquivo)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Evento>(&bytes).ok())
            .is_some_and(|evento| evento.sessao == sessao);
        if da_sessao {
            fs::remove_file(&arquivo)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::captura::Conteudo;
    use crate::hook;

    /// C9: as observações contadas são as da sessão, uma vez cada.
    #[test]
    fn c9_conta_as_observacoes_da_sessao() {
        let observacao = |o: &str, s: &str| json!({"tipo": "observacao_registrada", "papeis": {"observacao": o, "sessao": s}});
        let entradas = [
            observacao("observacao:s1/a", "sessao:s1"),
            observacao("observacao:s1/b", "sessao:s1"),
            observacao("observacao:s1/a", "sessao:s1"),
            observacao("observacao:s2/c", "sessao:s2"),
        ];
        assert_eq!(observacoes_da_sessao(&entradas, "sessao:s1"), 2);
        assert_eq!(observacoes_da_sessao(&entradas, "sessao:s3"), 0);
    }

    /// C10: as sessões e as páginas do projeto, e não as de outro.
    #[test]
    fn c10_sessoes_e_paginas_do_projeto() {
        let entradas = [
            json!({"tipo": "sessao_iniciada", "papeis": {"sessao": "sessao:a", "projeto": "projeto:p"}}),
            json!({"tipo": "sessao_iniciada", "papeis": {"sessao": "sessao:b", "projeto": "projeto:q"}}),
            json!({"tipo": "pagina_escrita", "papeis": {"pagina": "pagina:p/x", "projeto": "projeto:p"}}),
            json!({"tipo": "pagina_escrita", "papeis": {"pagina": "pagina:p/x", "projeto": "projeto:p"}}),
            json!({"tipo": "pagina_escrita", "papeis": {"pagina": "pagina:q/y", "projeto": "projeto:q"}}),
        ];
        let sessoes: Vec<String> = ligadas(&entradas, "sessao_iniciada", "sessao", "projeto:p")
            .into_iter()
            .collect();
        assert_eq!(sessoes, ["sessao:a"]);
        let paginas: Vec<String> = ligadas(&entradas, "pagina_escrita", "pagina", "projeto:p")
            .into_iter()
            .collect();
        assert_eq!(paginas, ["pagina:p/x"]);
    }

    /// C11: as anotações da sessão e os eventos dela na fila saem; os de outra sessão ficam.
    #[test]
    fn c11_rastros_locais_da_sessao_saem() {
        let raiz = std::env::temp_dir().join(format!("memoria-esquecer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let diretorio = Diretorio::new(raiz.clone());
        let evento = |sessao: &str| Evento {
            sessao: sessao.into(),
            projeto: "p".into(),
            instante: 1,
            agente: Default::default(),
            conteudo: Conteudo::UserPromptSubmit {
                prompt: "segredo da sessão".into(),
            },
        };
        let da_sessao = hook::enfileirar(&diretorio, &evento("s1")).unwrap();
        let alheio = hook::enfileirar(&diretorio, &evento("s2")).unwrap();
        fs::create_dir_all(diretorio.sessoes().join("s1")).unwrap();
        fs::write(diretorio.sessoes().join("s1").join("primeiro_prompt"), "x").unwrap();
        fs::create_dir_all(diretorio.sessoes().join("s2")).unwrap();
        apagar_rastros_locais(&diretorio, "s1").unwrap();
        assert!(!da_sessao.exists());
        assert!(alheio.exists());
        assert!(!diretorio.sessoes().join("s1").exists());
        assert!(diretorio.sessoes().join("s2").exists());
        // Sem nada da sessão, não é erro.
        apagar_rastros_locais(&diretorio, "s1").unwrap();
        let _ = fs::remove_dir_all(&raiz);
    }
}
