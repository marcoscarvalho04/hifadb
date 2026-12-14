//! Spec 66-memoria-consolidar: `memoria consolidar`, `memoria hook` e `memoria estado` de verdade, cada teste com um
//! `MEMORIA_DIR` próprio. Nenhum modelo é chamado: o executor é um script falso no começo do `PATH` do teste, que grava
//! o pedido, o ambiente e os argumentos que recebeu e devolve a resposta fixa que o teste deixou ao lado dele.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use porta::http::{self, codificar};
use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
/// O nome da pasta de trabalho, que vira o projeto: ela não tem remoto do git.
const PROJETO: &str = "trabalho";
const OCIOSO_MINUTOS: f64 = 0.5;
/// Os índices leem o registro depois da escrita: a leitura espera por eles até aqui.
const ESPERA: Duration = Duration::from_secs(30);

/// O executor falso. Cada chamada acrescenta uma linha a `chamadas.txt`; com `hook.json` ao lado, roda `memoria hook`
/// como uma sessão do executor rodaria e deixa `hook_rodou.txt`; com `dormir`, demora um minuto antes de responder.
#[cfg(windows)]
const EXECUTOR_FALSO: (&str, &str) = (
    ".cmd",
    "@echo off\r\n\
more > \"%~dp0pedido.txt\"\r\n\
> \"%~dp0argumentos-%~n0.txt\" echo %*\r\n\
> \"%~dp0ambiente.txt\" echo %MEMORIA_DESLIGADA%\r\n\
>> \"%~dp0chamadas.txt\" echo x\r\n\
if exist \"%~dp0hook.json\" \"%MEMORIA_BIN%\" hook < \"%~dp0hook.json\" > nul && > \"%~dp0hook_rodou.txt\" echo x\r\n\
if exist \"%~dp0dormir\" ping -n 60 127.0.0.1 > nul\r\n\
type \"%~dp0resposta-%~n0.txt\"\r\n",
);
#[cfg(not(windows))]
const EXECUTOR_FALSO: (&str, &str) = (
    "",
    "#!/bin/sh\n\
d=$(dirname \"$0\")\n\
n=$(basename \"$0\")\n\
cat > \"$d/pedido.txt\"\n\
echo \"$@\" > \"$d/argumentos-$n.txt\"\n\
echo \"$MEMORIA_DESLIGADA\" > \"$d/ambiente.txt\"\n\
echo x >> \"$d/chamadas.txt\"\n\
if [ -f \"$d/hook.json\" ]; then \"$MEMORIA_BIN\" hook < \"$d/hook.json\" > /dev/null && echo x > \"$d/hook_rodou.txt\"; fi\n\
if [ -f \"$d/dormir\" ]; then sleep 60; fi\n\
cat \"$d/resposta-$n.txt\"\n",
);

struct Ambiente {
    raiz: PathBuf,
    memoria: PathBuf,
    trabalho: PathBuf,
    /// A pasta do executor falso, que vai no começo do `PATH`.
    bin: PathBuf,
    servidor: Option<Child>,
    endereco: String,
    token: String,
}

impl Ambiente {
    fn novo(nome: &str, consolidar: Value) -> Ambiente {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!(
            "memoria-consolidar-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&raiz);
        let memoria = raiz.join("memoria");
        let trabalho = raiz.join(PROJETO);
        let bin = raiz.join("bin");
        for pasta in [&memoria, &trabalho, &bin] {
            fs::create_dir_all(pasta).unwrap();
        }
        for executor in ["claude", "codex"] {
            let programa = bin.join(format!("{executor}{}", EXECUTOR_FALSO.0));
            fs::write(&programa, EXECUTOR_FALSO.1).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&programa, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        fs::write(
            memoria.join("configuracao.json"),
            json!({"ocioso_minutos": OCIOSO_MINUTOS, "consolidar": consolidar}).to_string(),
        )
        .unwrap();
        let mut ambiente = Ambiente {
            raiz,
            memoria,
            trabalho,
            bin,
            servidor: None,
            endereco: String::new(),
            token: String::new(),
        };
        ambiente.servir();
        ambiente
    }

    fn path(&self) -> OsString {
        let mut pastas = vec![self.bin.clone()];
        pastas.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        std::env::join_paths(pastas).unwrap()
    }

    fn comando(&self, subcomando: &str) -> Command {
        let mut comando = Command::new(MEMORIA);
        comando
            .arg(subcomando)
            .env("MEMORIA_DIR", &self.memoria)
            .env("MEMORIA_BIN", MEMORIA)
            .env("PATH", self.path())
            .env_remove("MEMORIA_DESLIGADA")
            // A pasta temporária pode estar dentro de um repositório do git; o projeto não pode vir dele.
            .env("GIT_CEILING_DIRECTORIES", &self.raiz)
            .current_dir(&self.trabalho);
        comando
    }

    fn servir(&mut self) {
        let filho = self
            .comando("servir")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = filho.id();
        self.servidor = Some(filho);
        let prazo = Instant::now() + Duration::from_secs(20);
        while Instant::now() < prazo {
            if let Ok(texto) = fs::read(self.memoria.join("servidor.json"))
                && let Ok(anuncio) = serde_json::from_slice::<Value>(&texto)
                && anuncio["pid"] == json!(pid)
            {
                self.endereco = anuncio["endereco"].as_str().unwrap().to_string();
                self.token = fs::read_to_string(self.memoria.join("token"))
                    .unwrap()
                    .trim()
                    .to_string();
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("o servidor {pid} não se anunciou");
    }

    fn parar(&mut self) {
        if let Some(mut filho) = self.servidor.take() {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        let _ = fs::remove_file(self.memoria.join("servidor.json"));
    }

    /// A resposta que o executor falso dá. Para o `claude`, embrulhada no envelope de `--output-format json`.
    fn responder(&self, executor: &str, texto: &str) {
        let conteudo = if executor == "claude" {
            json!({"type": "result", "subtype": "success", "is_error": false, "result": texto})
                .to_string()
        } else {
            texto.to_string()
        };
        fs::write(self.bin.join(format!("resposta-{executor}.txt")), conteudo).unwrap();
    }

    fn arquivo_do_executor(&self, nome: &str) -> Option<String> {
        fs::read_to_string(self.bin.join(nome)).ok()
    }

    fn chamadas(&self) -> usize {
        self.arquivo_do_executor("chamadas.txt")
            .map_or(0, |t| t.lines().filter(|l| !l.trim().is_empty()).count())
    }

    fn consolidar(&self, argumentos: &[&str]) -> Output {
        self.comando("consolidar")
            .args(argumentos)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    /// `memoria consolidar` que tem de dar certo; devolve o JSON que ele imprime.
    fn consolidar_ok(&self, argumentos: &[&str]) -> Value {
        let saida = self.consolidar(argumentos);
        assert!(
            saida.status.success(),
            "{argumentos:?}: {}",
            String::from_utf8_lossy(&saida.stderr)
        );
        serde_json::from_slice(&saida.stdout).unwrap()
    }

    /// `memoria consolidar` que tem de falhar; devolve o stderr.
    fn consolidar_falha(&self, argumentos: &[&str]) -> String {
        let saida = self.consolidar(argumentos);
        assert!(!saida.status.success(), "{argumentos:?} deu certo");
        String::from_utf8_lossy(&saida.stderr).into_owned()
    }

    fn estado(&self) -> Value {
        let saida = self
            .comando("estado")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            saida.status.success(),
            "{}",
            String::from_utf8_lossy(&saida.stderr)
        );
        serde_json::from_slice(&saida.stdout).unwrap()
    }

    /// `memoria hook` com a entrada no stdin; devolve quanto ele levou.
    fn hook(&self, entrada: Value) -> Duration {
        let mut entrada = entrada;
        entrada["cwd"] = json!(self.trabalho);
        entrada["transcript_path"] = json!("/x/t.jsonl");
        let inicio = Instant::now();
        let mut filho = self
            .comando("hook")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let _ = filho
            .stdin
            .take()
            .unwrap()
            .write_all(entrada.to_string().as_bytes());
        assert!(filho.wait().unwrap().success());
        inicio.elapsed()
    }

    /// Uma sessão com um prompt e um comando; encerrada, se pedido, e com as observações já no índice.
    fn sessao(&self, sessao: &str, prompt: &str, encerrar: bool) {
        self.hook(
            json!({"session_id": sessao, "hook_event_name": "SessionStart", "source": "startup"}),
        );
        self.hook(
            json!({"session_id": sessao, "hook_event_name": "UserPromptSubmit", "prompt": prompt}),
        );
        self.hook(json!({
            "session_id": sessao, "hook_event_name": "PostToolUse", "tool_name": "Bash",
            "tool_input": {"command": "cargo test -p memoria"}, "tool_response": {"stdout": "ok"},
        }));
        if encerrar {
            self.hook(
                json!({"session_id": sessao, "hook_event_name": "SessionEnd", "reason": "exit"}),
            );
        }
        self.esperar_indice(&format!("sessao:{sessao}"), &["observacao_registrada"], 2);
    }

    fn pedir(&self, metodo: &str, alvo: &str, corpo: Option<Value>) -> (u16, Value) {
        let corpo = corpo.map(|c| c.to_string());
        http::Cliente::novo()
            .chamar(
                &self.endereco,
                metodo,
                alvo,
                &self.token,
                corpo.as_deref().map(str::as_bytes),
                Duration::from_secs(30),
            )
            .unwrap()
    }

    fn ler(&self, entidade: &str, relacao: &str) -> Value {
        let (status, corpo) = self.pedir(
            "GET",
            &format!(
                "/ler?entidade={}&relacao={relacao}&proposito=lembrar",
                codificar(entidade, false)
            ),
            None,
        );
        assert_eq!(status, 200, "{corpo}");
        corpo["valor"].clone()
    }

    fn pagina(&self, caminho: &str, relacao: &str) -> Value {
        self.ler(&format!("pagina:{PROJETO}/{caminho}"), relacao)
    }

    /// O acontecimento que deu o corpo vigente da página.
    fn versao(&self, caminho: &str) -> Value {
        let (status, corpo) = self.pedir(
            "GET",
            &format!(
                "/por-que?entidade={}&relacao=corpo&proposito=lembrar",
                codificar(&format!("pagina:{PROJETO}/{caminho}"), false)
            ),
            None,
        );
        assert_eq!(status, 200, "{corpo}");
        corpo["entrada"].clone()
    }

    fn consolidada(&self, sessao: &str) -> bool {
        !self
            .ler(&format!("sessao:{sessao}"), "consolidada_em")
            .is_null()
    }

    fn esperar_indice(&self, origem: &str, tipos: &[&str], quantos: usize) {
        esperar(&format!("{quantos} {tipos:?} em {origem}"), || {
            let (status, corpo) = self.pedir(
                "POST",
                "/atravessar",
                Some(json!({
                    "origem": origem, "proposito": "lembrar", "saltos": 1, "tipos": tipos, "detalhe": true,
                    "acontecimentos": 100_000, "entidades": 100_000, "tempo_ms": 10_000,
                })),
            );
            status == 200 && corpo["acontecimentos"].as_array().map_or(0, Vec::len) >= quantos
        });
    }

    fn mcp(&self) -> Mcp {
        let mut filho = self
            .comando("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let entrada = filho.stdin.take().unwrap();
        let saida = BufReader::new(filho.stdout.take().unwrap());
        let mut mcp = Mcp {
            filho,
            entrada,
            saida,
            proximo_id: 0,
        };
        mcp.pedir(
            "initialize",
            json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "teste", "version": "1"}}),
        );
        mcp
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        self.parar();
        thread::sleep(Duration::from_millis(50));
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

struct Mcp {
    filho: Child,
    entrada: ChildStdin,
    saida: BufReader<ChildStdout>,
    proximo_id: u64,
}

impl Mcp {
    fn pedir(&mut self, metodo: &str, parametros: Value) -> Value {
        self.proximo_id += 1;
        let id = self.proximo_id;
        let mensagem = json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": parametros});
        writeln!(self.entrada, "{mensagem}").unwrap();
        self.entrada.flush().unwrap();
        loop {
            let mut linha = String::new();
            assert!(
                self.saida.read_line(&mut linha).unwrap() > 0,
                "o stdout fechou"
            );
            let resposta: Value = serde_json::from_str(&linha).unwrap();
            if resposta["id"] == json!(id) {
                return resposta;
            }
        }
    }

    fn chamar(&mut self, ferramenta: &str, argumentos: Value) -> String {
        let resposta = self.pedir(
            "tools/call",
            json!({"name": ferramenta, "arguments": argumentos}),
        );
        let resultado = &resposta["result"];
        let texto = resultado["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{resposta}"))
            .to_string();
        assert_eq!(resultado["isError"], json!(false), "{ferramenta}: {texto}");
        texto
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.filho.kill();
        let _ = self.filho.wait();
    }
}

fn esperar(o_que: &str, pronto: impl Fn() -> bool) {
    let prazo = Instant::now() + ESPERA;
    while !pronto() {
        assert!(Instant::now() < prazo, "não chegou a tempo: {o_que}");
        thread::sleep(Duration::from_millis(100));
    }
}

fn paginas(paginas: &[(&str, &str, &str, &str)]) -> String {
    let paginas: Vec<Value> = paginas
        .iter()
        .map(|(caminho, titulo, corpo, tipo)| {
            json!({"caminho": caminho, "titulo": titulo, "corpo": corpo, "tipo": tipo})
        })
        .collect();
    json!({"paginas": paginas}).to_string()
}

fn banco() -> String {
    paginas(&[(
        "decisoes/banco",
        "Banco local",
        "Usamos SQLite porque roda numa máquina só.",
        "decisao",
    )])
}

/// C1, C2, C4 e C7: o pedido leva o resumo e as observações; o `claude` é chamado com `-p --output-format json` e
/// `MEMORIA_DESLIGADA=1`, a sessão dele não é capturada, e a página tem o consolidador como autor e a sessão de origem.
#[test]
fn c1_c2_c4_c7_consolida_com_o_claude() {
    let a = Ambiente::novo("claude", json!({}));
    a.sessao("s1", "decida o banco local do projeto", true);
    a.responder("claude", &banco());
    let mut sessao_do_executor = json!({
        "session_id": "s-executor", "hook_event_name": "SessionStart", "source": "startup",
    });
    sessao_do_executor["cwd"] = json!(a.trabalho);
    fs::write(a.bin.join("hook.json"), sessao_do_executor.to_string()).unwrap();

    let saida = a.consolidar_ok(&["--sessao", "s1"]);
    assert_eq!(saida["gravadas"], json!(["decisoes/banco"]), "{saida}");

    let pedido = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(pedido.contains("Responda só com JSON"), "{pedido}");
    assert!(
        pedido.contains("# Sessão s1 do projeto trabalho"),
        "{pedido}"
    );
    assert!(pedido.contains("- prompts: 1"), "{pedido}");
    assert!(
        pedido.contains("decida o banco local do projeto"),
        "{pedido}"
    );
    assert!(
        pedido.contains("command: cargo test -p memoria"),
        "{pedido}"
    );
    let argumentos = a.arquivo_do_executor("argumentos-claude.txt").unwrap();
    assert_eq!(argumentos.trim(), "-p --output-format json");
    assert_eq!(a.arquivo_do_executor("ambiente.txt").unwrap().trim(), "1");
    assert!(
        a.arquivo_do_executor("hook_rodou.txt").is_some(),
        "o hook do executor não rodou"
    );
    assert!(
        a.ler("sessao:s-executor", "estado_da_sessao").is_null(),
        "a sessão do executor foi capturada"
    );

    assert_eq!(a.pagina("decisoes/banco", "tipo_da_pagina")["v"], "decisao");
    assert_eq!(a.pagina("decisoes/banco", "titulo")["v"], "Banco local");
    assert!(a.consolidada("s1"));
    let por_que = a
        .mcp()
        .chamar("memoria_por_que", json!({"caminho": "decisoes/banco"}));
    assert!(por_que.contains("autor: consolidador:claude"), "{por_que}");
    assert!(por_que.contains("sessão: s1"), "{por_que}");
}

/// C2: com `consolidar.executor = codex`, o executor é `codex exec`, e a resposta é o texto dele, sem envelope.
#[test]
fn c2_consolida_com_o_codex() {
    let a = Ambiente::novo("codex", json!({"executor": "codex"}));
    a.sessao("s1", "anote o procedimento de release", true);
    a.responder(
        "codex",
        &paginas(&[(
            "procedimentos/release",
            "Release",
            "1. tag\n2. push",
            "procedimento",
        )]),
    );
    let saida = a.consolidar_ok(&["--sessao", "s1"]);
    assert_eq!(saida["executor"], "codex", "{saida}");
    assert_eq!(
        a.arquivo_do_executor("argumentos-codex.txt")
            .unwrap()
            .trim(),
        "exec"
    );
    assert!(a.arquivo_do_executor("argumentos-claude.txt").is_none());
    assert_eq!(
        a.versao("procedimentos/release")["dados"]["agente"]["v"],
        "consolidador:codex"
    );
}

/// C3: sem o executor no PATH, o erro diz qual faltou e nada é gravado.
#[test]
fn c3_sem_executor_no_path() {
    let a = Ambiente::novo("sem-executor", json!({}));
    a.sessao("s1", "qualquer coisa", true);
    let vazia = a.raiz.join("vazia");
    fs::create_dir_all(&vazia).unwrap();
    let saida = a
        .comando("consolidar")
        .args(["--sessao", "s1"])
        .env("PATH", &vazia)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!saida.status.success());
    let erro = String::from_utf8_lossy(&saida.stderr);
    assert!(
        erro.contains("o executor claude não está no PATH"),
        "{erro}"
    );
    assert!(!a.consolidada("s1"));
    assert_eq!(a.chamadas(), 0);
}

/// C5 e C13: uma resposta fora do formato não grava nada, o erro mostra o começo dela, a sessão continua pendente e
/// `memoria estado` mostra a falha.
#[test]
fn c5_c13_resposta_fora_do_formato() {
    let a = Ambiente::novo("fora-do-formato", json!({}));
    a.sessao("s1", "qualquer coisa", true);
    a.responder(
        "claude",
        r#"Claro! Aqui vai: {"paginas": [{"caminho": "decisoes/banco", "titulo": "sem corpo"}]}"#,
    );
    let erro = a.consolidar_falha(&["--sessao", "s1"]);
    assert!(
        erro.contains("Começo do que veio: Claro! Aqui vai"),
        "{erro}"
    );
    assert!(a.pagina("decisoes/banco", "corpo").is_null());
    assert!(!a.consolidada("s1"));
    let estado = a.estado();
    assert_eq!(estado["consolidacao"]["pendentes"], 1, "{estado}");
    let falha = &estado["consolidacao"]["ultima_falha"];
    assert_eq!(falha["sessao"], "s1", "{estado}");
    assert!(
        falha["erro"].as_str().unwrap().contains("Claro! Aqui vai"),
        "{estado}"
    );
    assert!(falha["instante"].is_string(), "{estado}");
}

/// C6: uma regra do executor vira nota, com o título prefixado.
#[test]
fn c6_regra_vira_proposta() {
    let a = Ambiente::novo("regra", json!({}));
    a.sessao("s1", "qualquer coisa", true);
    a.responder(
        "claude",
        &paginas(&[(
            "notas/testes",
            "Sempre rodar os testes",
            "Antes do commit.",
            "regra",
        )]),
    );
    a.consolidar_ok(&["--sessao", "s1"]);
    assert_eq!(a.pagina("notas/testes", "tipo_da_pagina")["v"], "nota");
    assert_eq!(
        a.pagina("notas/testes", "titulo")["v"],
        "Proposta de regra: Sempre rodar os testes"
    );
}

/// C8: consolidar a mesma sessão de novo não cria versão nova; o corpo mudado cria.
#[test]
fn c8_reconsolidar_so_versiona_o_corpo_mudado() {
    let a = Ambiente::novo("idempotente", json!({}));
    a.sessao("s1", "qualquer coisa", true);
    a.responder("claude", &banco());
    a.consolidar_ok(&["--sessao", "s1"]);
    let primeira = a.versao("decisoes/banco")["id"].clone();

    let segunda = a.consolidar_ok(&["--sessao", "s1"]);
    assert_eq!(segunda["gravadas"], json!([]), "{segunda}");
    assert_eq!(
        segunda["inalteradas"],
        json!(["decisoes/banco"]),
        "{segunda}"
    );
    assert_eq!(a.versao("decisoes/banco")["id"], primeira);

    a.responder(
        "claude",
        &paginas(&[(
            "decisoes/banco",
            "Banco local",
            "Agora é PostgreSQL.",
            "decisao",
        )]),
    );
    let terceira = a.consolidar_ok(&["--sessao", "s1"]);
    assert_eq!(
        terceira["gravadas"],
        json!(["decisoes/banco"]),
        "{terceira}"
    );
    assert_ne!(a.versao("decisoes/banco")["id"], primeira);
    assert_eq!(
        a.pagina("decisoes/banco", "corpo")["v"],
        "Agora é PostgreSQL."
    );
}

/// Fora de escopo: uma página escrita à mão no mesmo caminho não é reescrita pelo consolidador.
#[test]
fn pagina_escrita_a_mao_fica_como_esta() {
    let a = Ambiente::novo("a-mao", json!({}));
    a.sessao("s1", "qualquer coisa", true);
    a.mcp().chamar(
        "memoria_escrever_pagina",
        json!({"caminho": "decisoes/banco", "titulo": "Banco", "corpo": "Escrito à mão.", "tipo": "decisao"}),
    );
    a.responder("claude", &banco());
    let saida = a.consolidar_ok(&["--sessao", "s1"]);
    assert_eq!(saida["alheias"], json!(["decisoes/banco"]), "{saida}");
    assert_eq!(a.pagina("decisoes/banco", "corpo")["v"], "Escrito à mão.");
}

/// C9: o texto enviado ao executor passa de novo pelo saneador, mesmo o que entrou no cofre sem passar por ele.
#[test]
fn c9_pedido_saneado_de_novo() {
    let a = Ambiente::novo("saneador", json!({}));
    a.sessao("s1", "qualquer coisa", true);
    let (status, guardado) = a.pedir(
        "POST",
        "/cofre",
        Some(json!({
            "titular": "sessao:s1", "finalidade": "lembrar", "proposito": "lembrar",
            "texto": "deploy com password=hunter2",
        })),
    );
    assert_eq!(status, 200, "{guardado}");
    let (status, corpo) = a.pedir(
        "POST",
        "/escrever",
        Some(json!({
            "tipo": "observacao_registrada",
            "papeis": {"observacao": "observacao:s1/cru", "sessao": "sessao:s1"},
            "dados": {
                "sessao": {"t": "referencia", "v": "sessao:s1"},
                "evento": {"t": "texto", "v": "PostToolUse"},
                "ferramenta": {"t": "texto", "v": "Bash"},
                "origem": {"t": "texto", "v": "agente"},
                "conteudo": {"t": "texto", "v": guardado["referencia"]},
            },
            "autor": "memoria",
            "proposito": "lembrar",
        })),
    );
    assert_eq!(status, 200, "{corpo}");
    a.esperar_indice("sessao:s1", &["observacao_registrada"], 3);
    a.responder("claude", r#"{"paginas": []}"#);
    a.consolidar_ok(&["--sessao", "s1"]);
    let pedido = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(
        pedido.contains("deploy com password=[removido:segredo]"),
        "{pedido}"
    );
    assert!(!pedido.contains("hunter2"), "{pedido}");
}

/// C10: o executor que passa do tempo limite é encerrado, e nada é gravado.
#[test]
fn c10_tempo_limite() {
    let a = Ambiente::novo("tempo-limite", json!({"tempo_limite_segundos": 1}));
    a.sessao("s1", "qualquer coisa", true);
    a.responder("claude", &banco());
    fs::write(a.bin.join("dormir"), "").unwrap();
    let inicio = Instant::now();
    let erro = a.consolidar_falha(&["--sessao", "s1"]);
    assert!(
        inicio.elapsed() < Duration::from_secs(30),
        "levou {:?}",
        inicio.elapsed()
    );
    assert!(erro.contains("passou de 1 s e foi encerrado"), "{erro}");
    assert!(a.pagina("decisoes/banco", "corpo").is_null());
    assert!(!a.consolidada("s1"));
}

/// C11: com `consolidar.automatico`, o `SessionEnd` dispara a consolidação em segundo plano e sai em até 2 s.
#[test]
fn c11_consolidacao_automatica() {
    let a = Ambiente::novo("automatica", json!({"automatico": true}));
    a.responder("claude", &banco());
    a.sessao("s1", "qualquer coisa", false);
    let levou =
        a.hook(json!({"session_id": "s1", "hook_event_name": "SessionEnd", "reason": "exit"}));
    assert!(
        levou < Duration::from_secs(2),
        "o SessionEnd levou {levou:?}"
    );
    esperar("a consolidação automática de s1", || a.consolidada("s1"));
    assert_eq!(
        a.versao("decisoes/banco")["dados"]["agente"]["v"],
        "consolidador:claude"
    );
}

/// C11: sem `consolidar.automatico`, o `SessionEnd` não consolida nada.
#[test]
fn c11_automatica_desligada_por_padrao() {
    let a = Ambiente::novo("manual", json!({}));
    a.responder("claude", &banco());
    a.sessao("s1", "qualquer coisa", true);
    thread::sleep(Duration::from_secs(3));
    assert_eq!(a.chamadas(), 0);
    assert!(!a.consolidada("s1"));
}

/// C12 e C13: `--pendentes` consolida as sessões encerradas ainda não consolidadas, uma de cada vez, e deixa de fora
/// a aberta e a já consolidada; `memoria estado` conta as pendentes.
#[test]
fn c12_c13_consolida_as_pendentes() {
    let a = Ambiente::novo("pendentes", json!({}));
    a.responder("claude", &banco());
    a.sessao("s1", "primeira", true);
    a.sessao("s2", "segunda", true);
    a.sessao("aberta", "ainda trabalhando", false);
    assert_eq!(a.estado()["consolidacao"]["pendentes"], 2);
    assert!(a.estado()["consolidacao"]["ultima_falha"].is_null());

    let saida = a.consolidar_ok(&["--pendentes"]);
    let sessoes: Vec<&str> = saida["consolidadas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["sessao"].as_str().unwrap())
        .collect();
    assert_eq!(sessoes, ["s1", "s2"], "{saida}");
    assert_eq!(a.chamadas(), 2);
    assert!(a.consolidada("s1") && a.consolidada("s2"));
    assert!(!a.consolidada("aberta"));
    assert_eq!(a.estado()["consolidacao"]["pendentes"], 0);

    let de_novo = a.consolidar_ok(&["--pendentes"]);
    assert_eq!(de_novo["consolidadas"], json!([]), "{de_novo}");
    assert_eq!(a.chamadas(), 2);
}

/// Contrato técnico: o tempo limite e o disparo automático sobrevivem à configuração refeita a cada subida.
#[test]
fn configuracao_do_consolidador_mantida() {
    let a = Ambiente::novo(
        "configuracao",
        json!({"executor": "codex", "automatico": true, "tempo_limite_segundos": 9}),
    );
    let configuracao: Value =
        serde_json::from_slice(&fs::read(a.memoria.join("configuracao.json")).unwrap()).unwrap();
    assert_eq!(
        configuracao["consolidar"],
        json!({"executor": "codex", "automatico": true, "tempo_limite_segundos": 9})
    );
}
