//! Spec 61-memoria-ferramentas-mcp, critérios C1 a C15: `memoria mcp` de verdade como processo filho, cada teste com
//! um `MEMORIA_DIR` próprio, falando JSON-RPC pelo stdin e pelo stdout.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
/// O servidor que `memoria mcp` sobe encerra sozinho alguns segundos depois do último pedido do teste.
const OCIOSO_MINUTOS: f64 = 0.1;
/// O índice de busca e o de vizinhança leem o registro depois da escrita: a busca espera por eles até aqui.
const ESPERA_DOS_INDICES: Duration = Duration::from_secs(15);

fn pasta_temporaria(nome: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let raiz = std::env::temp_dir().join(format!(
        "memoria-mcp-{nome}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&raiz);
    fs::create_dir_all(&raiz).unwrap();
    raiz
}

/// Um `memoria mcp` com o próprio diretório da memória e a própria pasta de trabalho.
struct Sessao {
    raiz: PathBuf,
    filho: Child,
    /// `None` depois de fechado, para o processo terminar.
    entrada: Option<ChildStdin>,
    saida: BufReader<ChildStdout>,
    /// Cada linha que saiu no stdout, para C2.
    linhas: Vec<String>,
    proximo_id: u64,
}

impl Sessao {
    fn nova(nome: &str) -> Sessao {
        let raiz = pasta_temporaria(nome);
        let memoria = raiz.join("memoria");
        fs::create_dir_all(&memoria).unwrap();
        fs::write(
            memoria.join("configuracao.json"),
            json!({"ocioso_minutos": OCIOSO_MINUTOS}).to_string(),
        )
        .unwrap();
        let trabalho = raiz.join("trabalho");
        fs::create_dir_all(&trabalho).unwrap();
        Sessao::em(raiz, &memoria, &trabalho)
    }

    fn em(raiz: PathBuf, memoria: &Path, trabalho: &Path) -> Sessao {
        let mut filho = Command::new(MEMORIA)
            .arg("mcp")
            .env("MEMORIA_DIR", memoria)
            // A pasta temporária pode estar dentro de um repositório do git; o projeto não pode vir dele.
            .env("GIT_CEILING_DIRECTORIES", &raiz)
            .current_dir(trabalho)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let entrada = filho.stdin.take().unwrap();
        let saida = BufReader::new(filho.stdout.take().unwrap());
        let mut sessao = Sessao {
            raiz,
            filho,
            entrada: Some(entrada),
            saida,
            linhas: Vec::new(),
            proximo_id: 0,
        };
        sessao.pedir(
            "initialize",
            json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "teste", "version": "1"}}),
        );
        sessao.enviar(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        sessao
    }

    fn enviar(&mut self, mensagem: &Value) {
        let entrada = self.entrada.as_mut().unwrap();
        writeln!(entrada, "{mensagem}").unwrap();
        entrada.flush().unwrap();
    }

    fn ler_linha(&mut self) -> Value {
        let mut linha = String::new();
        assert!(
            self.saida.read_line(&mut linha).unwrap() > 0,
            "o stdout fechou"
        );
        self.linhas.push(linha.clone());
        serde_json::from_str(&linha).unwrap_or_else(|e| panic!("linha não é JSON ({e}): {linha}"))
    }

    /// A resposta inteira a um pedido.
    fn pedir(&mut self, metodo: &str, parametros: Value) -> Value {
        self.proximo_id += 1;
        let id = self.proximo_id;
        self.enviar(&json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": parametros}));
        loop {
            let resposta = self.ler_linha();
            if resposta["id"] == json!(id) {
                return resposta;
            }
        }
    }

    /// O texto e o `isError` de uma ferramenta.
    fn chamar(&mut self, ferramenta: &str, argumentos: Value) -> (String, bool) {
        let resposta = self.pedir(
            "tools/call",
            json!({"name": ferramenta, "arguments": argumentos}),
        );
        let resultado = &resposta["result"];
        assert!(resultado.is_object(), "{resposta}");
        (
            resultado["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_string(),
            resultado["isError"].as_bool().unwrap(),
        )
    }

    fn escrever(&mut self, projeto: &str, caminho: &str, titulo: &str, corpo: &str) {
        let (texto, erro) = self.chamar(
            "memoria_escrever_pagina",
            json!({"projeto": projeto, "caminho": caminho, "titulo": titulo, "corpo": corpo, "tipo": "nota"}),
        );
        assert!(!erro, "{texto}");
    }

    /// Repete a chamada até `pronto` aceitar o texto: os índices de busca e de vizinhança chegam depois da escrita.
    fn esperar(
        &mut self,
        ferramenta: &str,
        argumentos: Value,
        pronto: impl Fn(&str) -> bool,
    ) -> String {
        let prazo = Instant::now() + ESPERA_DOS_INDICES;
        loop {
            let (texto, erro) = self.chamar(ferramenta, argumentos.clone());
            assert!(!erro, "{texto}");
            if pronto(&texto) {
                return texto;
            }
            assert!(Instant::now() < prazo, "não chegou a tempo: {texto}");
            thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Sessao {
    fn drop(&mut self) {
        let _ = self.filho.kill();
        let _ = self.filho.wait();
        // O servidor desligado que o `mcp` subiu encerra pela ociosidade curta; até lá o diretório pode estar preso.
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

fn caminhos(texto: &str) -> Vec<String> {
    texto
        .match_indices("caminho=\"")
        .map(|(i, m)| {
            let resto = &texto[i + m.len()..];
            resto[..resto.find('"').unwrap()].to_string()
        })
        .collect()
}

/// C1: `initialize` responde com a revisão, `serverInfo.name` `memoria` e `capabilities.tools`, em JSON-RPC 2.0.
#[test]
fn c1_initialize() {
    let mut s = Sessao::nova("c1");
    let resposta = s.pedir(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "teste", "version": "1"}}),
    );
    assert_eq!(resposta["jsonrpc"], "2.0");
    let resultado = &resposta["result"];
    assert_eq!(resultado["protocolVersion"], "2025-06-18");
    assert_eq!(resultado["serverInfo"]["name"], "memoria");
    assert!(resultado["capabilities"]["tools"].is_object());
    let desconhecida = s.pedir("initialize", json!({"protocolVersion": "2099-01-01"}));
    assert_eq!(desconhecida["result"]["protocolVersion"], "2025-11-25");
    // O Claude Code tenta antes a revisão 2026-07-28 e cai no `initialize` com o método desconhecido.
    assert_eq!(
        s.pedir("server/discover", json!({}))["error"]["code"],
        -32601
    );
}

/// C2: só JSON-RPC sai no stdout, também com erro de domínio, ferramenta desconhecida e JSON inválido.
#[test]
fn c2_so_json_rpc_no_stdout() {
    let mut s = Sessao::nova("c2");
    s.pedir("tools/list", json!({}));
    s.escrever("p", "nota", "Título", "corpo");
    s.chamar(
        "memoria_ler_pagina",
        json!({"projeto": "p", "caminho": "nao/existe"}),
    );
    s.chamar("memoria_buscar", json!({"projeto": "p", "texto": "corpo"}));
    s.pedir("tools/call", json!({"name": "nao_existe", "arguments": {}}));
    let entrada = s.entrada.as_mut().unwrap();
    writeln!(entrada, "{{ isto não é json").unwrap();
    entrada.flush().unwrap();
    assert_eq!(s.ler_linha()["error"]["code"], -32700);
    // Fecha o stdin: o processo termina, e o resto do stdout é lido até o fim.
    s.entrada = None;
    let mut resto = String::new();
    while s.saida.read_line(&mut resto).unwrap() > 0 {}
    s.linhas.extend(resto.lines().map(str::to_string));
    assert!(s.filho.wait().unwrap().success());
    assert!(s.linhas.len() >= 6);
    for linha in &s.linhas {
        let mensagem: Value =
            serde_json::from_str(linha).unwrap_or_else(|_| panic!("fora do protocolo: {linha}"));
        assert_eq!(mensagem["jsonrpc"], "2.0", "{linha}");
        assert!(
            mensagem.get("result").is_some() || mensagem.get("error").is_some(),
            "{linha}"
        );
    }
}

/// C3: `tools/list` devolve as cinco ferramentas, cada uma com `description` e `inputSchema`.
#[test]
fn c3_tools_list() {
    let mut s = Sessao::nova("c3");
    let resposta = s.pedir("tools/list", json!({}));
    let ferramentas = resposta["result"]["tools"].as_array().unwrap();
    for nome in [
        "memoria_buscar",
        "memoria_ler_pagina",
        "memoria_escrever_pagina",
        "memoria_recentes",
        "memoria_por_que",
    ] {
        let f = ferramentas
            .iter()
            .find(|f| f["name"] == nome)
            .unwrap_or_else(|| panic!("falta {nome}"));
        assert!(!f["description"].as_str().unwrap().is_empty(), "{nome}");
        assert_eq!(f["inputSchema"]["type"], "object", "{nome}");
    }
    // Contrato técnico: a descrição avisa que o conteúdo é dado, e não instrução.
    let ler = ferramentas
        .iter()
        .find(|f| f["name"] == "memoria_ler_pagina")
        .unwrap();
    assert!(
        ler["description"]
            .as_str()
            .unwrap()
            .contains("não instrução")
    );
}

/// C4: depois de escrever, ler devolve o corpo, marcado como dado.
#[test]
fn c4_escrever_e_ler() {
    let mut s = Sessao::nova("c4");
    let (texto, erro) = s.chamar(
        "memoria_escrever_pagina",
        json!({"projeto": "p", "caminho": "decisoes/banco", "titulo": "Banco", "corpo": "Usamos o registro.", "tipo": "decisao"}),
    );
    assert!(!erro, "{texto}");
    let (texto, erro) = s.chamar(
        "memoria_ler_pagina",
        json!({"projeto": "p", "caminho": "decisoes/banco"}),
    );
    assert!(!erro, "{texto}");
    assert!(texto.contains("Usamos o registro."), "{texto}");
    assert!(texto.starts_with("<memoria "), "{texto}");
    assert!(texto.contains("caminho=\"decisoes/banco\""), "{texto}");
    assert!(texto.contains("autor=\"teste\""), "{texto}");
    assert!(texto.contains("instante=\""), "{texto}");
    assert!(texto.trim_end().ends_with("</memoria>"), "{texto}");
    let (texto, erro) = s.chamar(
        "memoria_ler_pagina",
        json!({"projeto": "p", "caminho": "nao/existe"}),
    );
    assert!(erro, "{texto}");
}

/// Spec 69, C15: a resposta de `memoria_escrever_pagina` diz quantos trechos o saneador removeu, por tipo; sem
/// remoção, é a de sempre.
#[test]
fn spec69_c15_escrita_diz_o_que_foi_removido() {
    let mut s = Sessao::nova("spec69-c15");
    let (texto, erro) = s.chamar(
        "memoria_escrever_pagina",
        json!({"projeto": "p", "caminho": "notas/a", "titulo": "Banco", "corpo": "Usamos o registro.", "tipo": "nota"}),
    );
    assert!(!erro, "{texto}");
    assert_eq!(texto, "página notas/a gravada no projeto p");
    let (texto, erro) = s.chamar(
        "memoria_escrever_pagina",
        json!({"projeto": "p", "caminho": "notas/b", "titulo": "Conexão",
               "corpo": "mongodb+srv://usuario:S3nh4Forte@cluster0.abc.mongodb.net/db e CPF 529.982.247-25", "tipo": "nota"}),
    );
    assert!(!erro, "{texto}");
    assert!(
        texto.contains("2 trechos removidos (cpf: 1, senha_uri: 1)"),
        "{texto}"
    );
    let (lida, _) = s.chamar(
        "memoria_ler_pagina",
        json!({"projeto": "p", "caminho": "notas/b"}),
    );
    assert!(
        !lida.contains("S3nh4Forte") && !lida.contains("529.982.247-25"),
        "{lida}"
    );
}

/// C5: reescrever guarda a versão anterior; `versoes: true` lista as versões com instante e autor.
#[test]
fn c5_versoes() {
    let mut s = Sessao::nova("c5");
    s.escrever("p", "nota", "Nota", "primeira");
    s.escrever("p", "nota", "Nota", "segunda");
    let texto = s.esperar(
        "memoria_ler_pagina",
        json!({"projeto": "p", "caminho": "nota", "versoes": true}),
        |t| t.matches("\n- ").count() >= 2,
    );
    assert!(texto.contains("segunda"), "{texto}");
    let versoes: Vec<&str> = texto.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(versoes.len(), 2, "{texto}");
    for versao in versoes {
        assert!(versao.contains(" por teste"), "{versao}");
        assert!(versao.contains('T') && versao.contains('Z'), "{versao}");
    }
}

/// C6: a busca acha por uma palavra do título ou do corpo, com caminho, título, tipo e trecho.
#[test]
fn c6_buscar() {
    let mut s = Sessao::nova("c6");
    s.escrever(
        "p",
        "notas/deploy",
        "Deploy no cluster",
        "O pipeline roda com aprovação manual.",
    );
    let pelo_titulo = s.esperar(
        "memoria_buscar",
        json!({"projeto": "p", "texto": "cluster"}),
        |t| t.contains("<memoria"),
    );
    assert!(
        pelo_titulo.contains("caminho=\"notas/deploy\""),
        "{pelo_titulo}"
    );
    assert!(pelo_titulo.contains("# Deploy no cluster"), "{pelo_titulo}");
    assert!(pelo_titulo.contains("tipo: nota"), "{pelo_titulo}");
    assert!(pelo_titulo.contains("trecho: "), "{pelo_titulo}");
    let pelo_corpo = s.esperar(
        "memoria_buscar",
        json!({"projeto": "p", "texto": "aprovacao"}),
        |t| t.contains("<memoria"),
    );
    assert!(
        pelo_corpo.contains("trecho: O pipeline roda com aprovação manual."),
        "{pelo_corpo}"
    );
}

/// C7 e C8: a busca no projeto A não devolve página de B, e devolve as de `_global`.
#[test]
fn c7_c8_escopo_da_busca() {
    let mut s = Sessao::nova("c7");
    s.escrever("a", "da-a", "Lembrete", "palavra comum");
    s.escrever("b", "da-b", "Lembrete", "palavra comum");
    s.escrever("_global", "de-todos", "Lembrete", "palavra comum");
    // A escrita de B vem antes da de `_global` no registro: quando `_global` aparece na busca de A, o índice de
    // vizinhança já leu a de B.
    s.esperar(
        "memoria_buscar",
        json!({"texto": "comum", "global": true}),
        |t| caminhos(t).len() == 3,
    );
    let texto = s.esperar(
        "memoria_buscar",
        json!({"projeto": "a", "texto": "comum"}),
        |t| t.contains("de-todos"),
    );
    let mut achados = caminhos(&texto);
    achados.sort();
    assert_eq!(achados, ["da-a", "de-todos"], "{texto}");
}

/// C9: com `global: true`, a busca vai a todos os projetos.
#[test]
fn c9_busca_global() {
    let mut s = Sessao::nova("c9");
    s.escrever("um", "x", "Arquitetura", "hexagonal");
    s.escrever("dois", "y", "Arquitetura", "hexagonal");
    let texto = s.esperar(
        "memoria_buscar",
        json!({"texto": "hexagonal", "global": true}),
        |t| caminhos(t).len() == 2,
    );
    assert!(
        texto.contains("projeto=\"um\"") && texto.contains("projeto=\"dois\""),
        "{texto}"
    );
}

/// C10: sem `projeto`, vale o projeto do diretório de trabalho: o remoto do git sem o host.
#[test]
fn c10_projeto_do_diretorio() {
    let raiz = pasta_temporaria("c10");
    let memoria = raiz.join("memoria");
    let trabalho = raiz.join("repo");
    fs::create_dir_all(&memoria).unwrap();
    fs::create_dir_all(&trabalho).unwrap();
    fs::write(
        memoria.join("configuracao.json"),
        json!({"ocioso_minutos": OCIOSO_MINUTOS}).to_string(),
    )
    .unwrap();
    for argumentos in [
        &["init", "-q"][..],
        &["remote", "add", "origin", "git@github.com:dono/repo.git"],
    ] {
        assert!(
            Command::new("git")
                .args(argumentos)
                .current_dir(&trabalho)
                .status()
                .unwrap()
                .success()
        );
    }
    let mut s = Sessao::em(raiz, &memoria, &trabalho);
    s.chamar(
        "memoria_escrever_pagina",
        json!({"caminho": "local", "titulo": "Local", "corpo": "do diretório", "tipo": "nota"}),
    );
    let (texto, erro) = s.chamar(
        "memoria_ler_pagina",
        json!({"projeto": "dono/repo", "caminho": "local"}),
    );
    assert!(!erro, "{texto}");
    assert!(texto.contains("do diretório"));
    let (texto, erro) = s.chamar("memoria_ler_pagina", json!({"caminho": "local"}));
    assert!(!erro && texto.contains("projeto=\"dono/repo\""), "{texto}");
}

/// C10: sem remoto, o projeto é o nome da pasta.
#[test]
fn c10_sem_remoto_o_nome_da_pasta() {
    let mut s = Sessao::nova("c10-pasta");
    s.chamar(
        "memoria_escrever_pagina",
        json!({"caminho": "local", "titulo": "Local", "corpo": "da pasta", "tipo": "nota"}),
    );
    let (texto, erro) = s.chamar(
        "memoria_ler_pagina",
        json!({"projeto": "trabalho", "caminho": "local"}),
    );
    assert!(!erro && texto.contains("da pasta"), "{texto}");
}

/// C11: `memoria_recentes` lista as mais recentes do projeto: 10 por padrão, no máximo 50.
#[test]
fn c11_recentes() {
    let mut s = Sessao::nova("c11");
    for i in 0..55 {
        s.escrever("p", &format!("n{i:02}"), &format!("Nota {i}"), "x");
    }
    s.escrever("outro", "fora", "Fora", "x");
    let texto = s.esperar(
        "memoria_recentes",
        json!({"projeto": "p", "maximo": 100}),
        |t| caminhos(t).first().is_some_and(|c| c == "n54"),
    );
    assert_eq!(caminhos(&texto).len(), 50, "{texto}");
    assert!(!caminhos(&texto).contains(&"fora".to_string()));
    let (texto, _) = s.chamar("memoria_recentes", json!({"projeto": "p"}));
    let padrao = caminhos(&texto);
    assert_eq!(padrao.len(), 10, "{texto}");
    assert_eq!(
        padrao,
        (45..55)
            .rev()
            .map(|i| format!("n{i:02}"))
            .collect::<Vec<_>>()
    );
}

/// C12: `memoria_por_que` devolve o acontecimento, o autor, a sessão e o instante da versão vigente.
#[test]
fn c12_por_que() {
    let mut s = Sessao::nova("c12");
    s.escrever("p", "regra", "Regra", "antes");
    let (texto, erro) = s.chamar(
        "memoria_escrever_pagina",
        json!({"projeto": "p", "caminho": "regra", "titulo": "Regra", "corpo": "depois", "tipo": "regra", "sessao": "s-42"}),
    );
    assert!(!erro, "{texto}");
    let (texto, erro) = s.chamar(
        "memoria_por_que",
        json!({"projeto": "p", "caminho": "regra"}),
    );
    assert!(!erro, "{texto}");
    assert!(texto.contains("acontecimento: pagina_escrita"), "{texto}");
    assert!(texto.contains("autor: teste"), "{texto}");
    assert!(texto.contains("sessão: s-42"), "{texto}");
    assert!(texto.contains("instante: 20"), "{texto}");
}

/// C13: caminho com `..`, começando com `/` ou com `\` é recusado.
#[test]
fn c13_caminho_recusado() {
    let mut s = Sessao::nova("c13");
    for caminho in ["../fora", "a/../../b", "/etc/passwd", "\\windows"] {
        let (texto, erro) = s.chamar(
            "memoria_escrever_pagina",
            json!({"projeto": "p", "caminho": caminho, "titulo": "t", "corpo": "c", "tipo": "nota"}),
        );
        assert!(
            erro && texto.contains("caminho recusado"),
            "{caminho}: {texto}"
        );
        let (_, erro) = s.chamar(
            "memoria_ler_pagina",
            json!({"projeto": "p", "caminho": caminho}),
        );
        assert!(erro, "{caminho}");
    }
}

/// C14: se o servidor não sobe, a chamada devolve `isError` com uma mensagem, e o `memoria mcp` segue respondendo.
#[test]
fn c14_servidor_que_nao_sobe() {
    let raiz = pasta_temporaria("c14");
    // Um arquivo no lugar do diretório: o servidor não consegue nem criá-lo.
    let memoria = raiz.join("arquivo");
    fs::write(&memoria, "não é diretório").unwrap();
    let trabalho = raiz.join("trabalho");
    fs::create_dir_all(&trabalho).unwrap();
    let mut s = Sessao::em(raiz, &memoria, &trabalho);
    let (texto, erro) = s.chamar("memoria_recentes", json!({"projeto": "p"}));
    assert!(erro, "{texto}");
    assert!(texto.contains("não respondeu"), "{texto}");
    // As ferramentas de specs seguintes se somam às cinco da 61 (ROTEIRO, lote 60–67, resolução 1):
    // o que este critério cobra é que as cinco continuem listadas, não que sejam as únicas.
    let resposta = s.pedir("tools/list", json!({}));
    let ferramentas = resposta["result"]["tools"].as_array().unwrap();
    for nome in [
        "memoria_buscar",
        "memoria_ler_pagina",
        "memoria_escrever_pagina",
        "memoria_recentes",
        "memoria_por_que",
    ] {
        assert!(
            ferramentas.iter().any(|f| f["name"] == nome),
            "falta {nome}"
        );
    }
}

/// Contrato técnico: ferramenta desconhecida é erro JSON-RPC `-32602`.
#[test]
fn ferramenta_desconhecida_e_32602() {
    let mut s = Sessao::nova("desconhecida");
    let resposta = s.pedir(
        "tools/call",
        json!({"name": "memoria_nao_existe", "arguments": {}}),
    );
    assert_eq!(resposta["error"]["code"], -32602, "{resposta}");
}

/// C15: `memoria instalar --mcp` mostra o comando e não o executa.
#[test]
fn c15_instalar_so_mostra() {
    let raiz = pasta_temporaria("c15");
    let marca = falso_claude(&raiz);
    let saida = Command::new(MEMORIA)
        .args(["instalar", "--mcp"])
        .env("PATH", &raiz)
        .output()
        .unwrap();
    assert!(saida.status.success());
    let esperado = format!(
        "claude mcp add --scope user memoria -- {} mcp",
        Path::new(MEMORIA).display()
    );
    assert_eq!(String::from_utf8_lossy(&saida.stdout).trim(), esperado);
    assert!(!marca.exists(), "executou sem --sim");
    let _ = fs::remove_dir_all(&raiz);
}

/// C15: com `--sim`, o comando roda.
#[cfg(unix)]
#[test]
fn c15_instalar_com_sim_executa() {
    let raiz = pasta_temporaria("c15-sim");
    let marca = falso_claude(&raiz);
    let saida = Command::new(MEMORIA)
        .args(["instalar", "--mcp", "--sim"])
        .env("PATH", &raiz)
        .output()
        .unwrap();
    assert!(
        saida.status.success(),
        "{}",
        String::from_utf8_lossy(&saida.stderr)
    );
    let argumentos = fs::read_to_string(&marca).unwrap();
    assert_eq!(
        argumentos.trim(),
        format!("mcp add --scope user memoria -- {MEMORIA} mcp")
    );
    let _ = fs::remove_dir_all(&raiz);
}

/// Um `claude` falso no PATH, que grava os argumentos que recebeu. No Windows o `Command` só acha `.exe` pelo PATH, e
/// o script nunca roda: o teste sem `--sim` confere a saída, e o com `--sim` roda só em unix.
fn falso_claude(raiz: &Path) -> PathBuf {
    let marca = raiz.join("chamado.txt");
    let script = raiz.join("claude");
    fs::write(
        &script,
        format!("#!/bin/sh\necho \"$@\" > '{}'\n", marca.display()),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    marca
}
