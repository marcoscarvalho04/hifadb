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
if exist \"%~dp0dormir_pouco\" ping -n 4 127.0.0.1 > nul\r\n\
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
if [ -f \"$d/dormir_pouco\" ]; then sleep 3; fi\n\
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

    /// A trava do diretório, presa pelo teste: todo servidor que tentar subir desiste, e o servidor fica fora.
    fn prender_a_trava(&self) -> fs::File {
        let trava = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.memoria.join("trava"))
            .unwrap();
        trava.try_lock().unwrap();
        trava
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

    /// Mais uma observação de comando na sessão, com o texto que o teste escolheu.
    fn observar(&self, sessao: &str, comando: &str) -> Duration {
        self.hook(json!({
            "session_id": sessao, "hook_event_name": "PostToolUse", "tool_name": "Bash",
            "tool_input": {"command": comando}, "tool_response": {"stdout": "ok"},
        }))
    }

    fn progresso(&self, sessao: &str, arquivo: &str) -> PathBuf {
        self.memoria.join("sessoes").join(sessao).join(arquivo)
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

// ---- spec 70: consolidar a cada N observações -------------------------------------------------------------------

/// Espera o executor falso ter sido chamado `quantas` vezes.
fn esperar_chamadas(a: &Ambiente, quantas: usize) {
    esperar(&format!("{quantas} chamadas do executor"), || {
        a.chamadas() >= quantas
    });
}

/// Espera a rodada acabar: o progresso da sessão é gravado depois da última escrita.
fn esperar_progresso(a: &Ambiente, sessao: &str) {
    esperar(&format!("o progresso de {sessao}"), || {
        a.progresso(sessao, "consolidado.json").exists()
    });
}

/// C1, C2 e C13: o valor vale só se for inteiro maior ou igual a 0, `memoria estado` mostra o valor efetivo e
/// `em_andamento`, e a configuração refeita a cada subida o mantém.
#[test]
fn c1_c2_c13_a_cada_observacoes_no_estado_e_na_configuracao() {
    let a = Ambiente::novo("a-cada-estado", json!({"a_cada_observacoes": 40}));
    assert_eq!(a.estado()["consolidacao"]["a_cada_observacoes"], 40);
    assert_eq!(a.estado()["consolidacao"]["em_andamento"], 0);
    let configuracao: Value =
        serde_json::from_slice(&fs::read(a.memoria.join("configuracao.json")).unwrap()).unwrap();
    assert_eq!(configuracao["consolidar"]["a_cada_observacoes"], 40);
    for invalido in [json!(-1), json!("abc"), json!(1.5)] {
        let b = Ambiente::novo("a-cada-invalido", json!({"a_cada_observacoes": invalido}));
        assert_eq!(
            b.estado()["consolidacao"]["a_cada_observacoes"],
            0,
            "{invalido}"
        );
    }
    let c = Ambiente::novo("a-cada-padrao", json!({}));
    assert_eq!(c.estado()["consolidacao"]["a_cada_observacoes"], 0);
}

/// C3, C4, C5, C7 e C8: dispara na terceira observação, e não antes; depois do disparo a contagem recomeça, e a
/// segunda rodada leva só as observações novas e o corpo das páginas da primeira.
#[test]
fn c3_c4_c5_c7_c8_dispara_a_cada_n_e_a_segunda_rodada_e_incremental() {
    let a = Ambiente::novo("a-cada-n", json!({"a_cada_observacoes": 3}));
    a.responder("claude", &banco());
    // SessionStart não conta; o prompt e o comando são duas observações.
    a.sessao("s1", "prompt da primeira rodada", false);
    assert_eq!(
        fs::metadata(a.progresso("s1", "contagem")).unwrap().len(),
        2
    );
    thread::sleep(Duration::from_secs(2));
    assert_eq!(a.chamadas(), 0, "N-1 observações não disparam");

    let levou = a.observar("s1", "echo primeira-rodada-terceira");
    assert!(levou < Duration::from_secs(2), "o hook levou {levou:?}");
    esperar_chamadas(&a, 1);
    esperar_progresso(&a, "s1");
    assert!(a.consolidada("s1"));
    assert_eq!(
        a.versao("decisoes/banco")["dados"]["agente"]["v"],
        "consolidador:claude"
    );
    let primeiro = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(!primeiro.contains("Rodada incremental"), "{primeiro}");
    assert!(primeiro.contains("prompt da primeira rodada"), "{primeiro}");

    // C7: duas observações depois do disparo não bastam; a terceira basta.
    a.observar("s1", "echo segunda-rodada-a");
    a.observar("s1", "echo segunda-rodada-b");
    thread::sleep(Duration::from_secs(2));
    assert_eq!(a.chamadas(), 1, "a contagem recomeça do último disparo");
    a.observar("s1", "echo segunda-rodada-c");
    esperar_chamadas(&a, 2);
    let segundo = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(segundo.contains("Rodada incremental"), "{segundo}");
    assert!(
        segundo.contains("## Páginas já gravadas desta sessão"),
        "{segundo}"
    );
    assert!(segundo.contains("### decisoes/banco"), "{segundo}");
    assert!(segundo.contains("Usamos SQLite"), "{segundo}");
    assert!(segundo.contains("segunda-rodada-a"), "{segundo}");
    // O disparo corre mais rápido que o índice do servidor: a observação que disparou a rodada pode ficar para a
    // seguinte (o `id` dela passa do corte). O que não pode é sumir, nem ser lida duas vezes.
    let terceira = "primeira-rodada-terceira";
    assert!(
        primeiro.contains(terceira) != segundo.contains(terceira),
        "a observação do disparo some ou repete:\n{primeiro}\n---\n{segundo}"
    );
    assert!(!segundo.contains("prompt da primeira rodada"), "{segundo}");
}

/// C6 e C13: com uma consolidação rodando, o disparo seguinte não sobe outra, `consolidar` à mão recusa sem contar
/// como falha da sessão, e `memoria estado` mostra a que está em andamento.
#[test]
fn c6_c13_uma_consolidacao_por_sessao() {
    let a = Ambiente::novo(
        "trava",
        json!({"a_cada_observacoes": 2, "tempo_limite_segundos": 6}),
    );
    a.responder("claude", &banco());
    fs::write(a.bin.join("dormir"), "").unwrap();
    a.sessao("s1", "qualquer coisa", false);
    esperar_chamadas(&a, 1);
    esperar("a consolidação em andamento no estado", || {
        a.estado()["consolidacao"]["em_andamento"] == 1
    });

    a.observar("s1", "echo a");
    a.observar("s1", "echo b");
    thread::sleep(Duration::from_secs(2));
    assert_eq!(
        a.chamadas(),
        1,
        "não sobe uma segunda consolidação da mesma sessão"
    );
    let erro = a.consolidar_falha(&["--sessao", "s1"]);
    assert!(
        erro.contains("já há uma consolidação desta sessão em andamento"),
        "{erro}"
    );
    assert!(
        a.estado()["consolidacao"]["ultima_falha"].is_null(),
        "ocupada não é falha"
    );
    esperar("a consolidação acabar", || {
        a.estado()["consolidacao"]["em_andamento"] == 0
    });
}

/// C7 e C12: uma consolidação que falha vai para `ultima_falha` com o id da sessão, o hook sai com sucesso, e a nova
/// tentativa só vem com mais N observações.
#[test]
fn c7_c12_falha_nao_derruba_o_hook_e_nao_se_repete_a_cada_evento() {
    let a = Ambiente::novo("falha", json!({"a_cada_observacoes": 2}));
    a.responder("claude", "isto não é JSON");
    a.sessao("s1", "qualquer coisa", false);
    assert_eq!(
        a.estado()["observacoes"],
        2,
        "as observações chegaram ao servidor; só a consolidação falha"
    );
    esperar("a falha registrada", || {
        !a.estado()["consolidacao"]["ultima_falha"].is_null()
    });
    assert_eq!(a.estado()["consolidacao"]["ultima_falha"]["sessao"], "s1");
    assert_eq!(a.chamadas(), 1);
    a.observar("s1", "echo uma-so");
    thread::sleep(Duration::from_secs(2));
    assert_eq!(
        a.chamadas(),
        1,
        "uma observação depois da falha não repete a tentativa"
    );
    a.observar("s1", "echo duas");
    esperar_chamadas(&a, 2);
}

/// C11: uma sessão consolidada no meio, com observações depois do corte, volta a ser pendente quando encerra; a sem
/// observações novas não.
#[test]
fn c11_sessao_consolidada_no_meio_volta_a_ser_pendente() {
    let a = Ambiente::novo("pendente-meio", json!({}));
    a.responder("claude", &banco());
    a.sessao("com-novas", "primeira", false);
    a.sessao("sem-novas", "primeira", false);
    a.consolidar_ok(&["--sessao", "com-novas"]);
    a.consolidar_ok(&["--sessao", "sem-novas"]);
    a.observar("com-novas", "echo depois-do-corte");
    for sessao in ["com-novas", "sem-novas"] {
        a.hook(json!({"session_id": sessao, "hook_event_name": "SessionEnd", "reason": "exit"}));
    }
    assert_eq!(a.estado()["consolidacao"]["pendentes"], 1);
    let saida = a.consolidar_ok(&["--pendentes"]);
    let sessoes: Vec<&str> = saida["consolidadas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["sessao"].as_str().unwrap())
        .collect();
    assert_eq!(sessoes, ["com-novas"], "{saida}");
    assert_eq!(a.estado()["consolidacao"]["pendentes"], 0);
}

/// C11: no `SessionEnd`, com `automatico`, a rodada final só sai se há observações que a última consolidação não leu.
#[test]
fn c11_rodada_final_so_com_observacoes_novas() {
    let a = Ambiente::novo("final", json!({"automatico": true}));
    a.responder("claude", &banco());
    a.sessao("sem-novas", "primeira", false);
    a.consolidar_ok(&["--sessao", "sem-novas"]);
    let chamadas = a.chamadas();
    a.hook(json!({"session_id": "sem-novas", "hook_event_name": "SessionEnd", "reason": "exit"}));
    thread::sleep(Duration::from_secs(3));
    assert_eq!(
        a.chamadas(),
        chamadas,
        "sem observações novas, a rodada final não sai"
    );

    a.sessao("com-novas", "primeira", false);
    a.consolidar_ok(&["--sessao", "com-novas"]);
    let chamadas = a.chamadas();
    a.observar("com-novas", "echo depois-do-corte");
    a.hook(json!({"session_id": "com-novas", "hook_event_name": "SessionEnd", "reason": "exit"}));
    esperar_chamadas(&a, chamadas + 1);
}

/// C14: com 10.000 observações já contadas, o hook continua dentro do prazo. A contagem é um arquivo local que o hook
/// só estende (`Progresso` não tem cliente do servidor), então o custo do hook não cresce com a sessão; o teste mede
/// o prazo, e a ausência de consulta ao servidor é estrutural.
#[test]
fn c14_hook_no_prazo_com_dez_mil_observacoes() {
    let a = Ambiente::novo("dez-mil", json!({"a_cada_observacoes": 40}));
    a.responder("claude", &banco());
    a.sessao("s1", "qualquer coisa", false);
    let pasta = a.memoria.join("sessoes").join("s1");
    fs::write(pasta.join("contagem"), vec![b'.'; 10_000]).unwrap();
    fs::write(pasta.join("tentativa"), "10000").unwrap();
    let levou = a.observar("s1", "echo uma-a-mais");
    assert!(levou < Duration::from_secs(2), "o hook levou {levou:?}");
    thread::sleep(Duration::from_secs(2));
    assert_eq!(a.chamadas(), 0);
}

/// C10: a consolidação disparada pelo hook roda com `MEMORIA_DESLIGADA=1` e a sessão dela não é contada.
#[test]
fn c10_a_sessao_do_executor_nao_conta_observacoes() {
    let a = Ambiente::novo("recursao", json!({"a_cada_observacoes": 2}));
    a.responder("claude", &banco());
    // O `hook.json` vem antes da sessão: a consolidação automática pode chamar o executor antes de a sessão voltar.
    fs::write(
        a.bin.join("hook.json"),
        json!({"session_id": "do-executor", "hook_event_name": "UserPromptSubmit", "prompt": "x", "cwd": a.trabalho})
            .to_string(),
    )
    .unwrap();
    a.sessao("s1", "qualquer coisa", false);
    esperar_chamadas(&a, 1);
    esperar("o hook da sessão do executor ter rodado", || {
        a.arquivo_do_executor("hook_rodou.txt").is_some()
    });
    assert_eq!(a.arquivo_do_executor("ambiente.txt").unwrap().trim(), "1");
    assert!(
        !a.progresso("do-executor", "contagem").exists(),
        "a sessão do executor não é capturada"
    );
    thread::sleep(Duration::from_secs(1));
    assert_eq!(a.chamadas(), 1);
}

/// C15: com o servidor fora, o evento vai para a fila e o hook não dispara consolidação; a observação só conta
/// quando a fila drena e o servidor a tem, e então a consolidação a lê.
#[test]
fn c15_servidor_fora_nao_dispara_e_a_fila_drenada_conta() {
    let mut a = Ambiente::novo("servidor-fora", json!({"a_cada_observacoes": 1}));
    a.responder("claude", &banco());
    a.parar();
    let trava = a.prender_a_trava();
    a.hook(json!({"session_id": "s1", "hook_event_name": "SessionStart", "source": "startup"}));
    let levou = a.observar("s1", "echo so-na-fila");
    assert!(levou < Duration::from_secs(2), "o hook levou {levou:?}");
    thread::sleep(Duration::from_secs(2));
    assert_eq!(
        a.chamadas(),
        0,
        "sem o evento no servidor não há o que consolidar"
    );
    assert!(
        !a.progresso("s1", "contagem").exists(),
        "a observação que ficou na fila ainda não conta"
    );

    drop(trava);
    a.servir();
    a.esperar_indice("sessao:s1", &["observacao_registrada"], 1);
    assert_eq!(
        fs::metadata(a.progresso("s1", "contagem")).unwrap().len(),
        1,
        "a fila drenada conta a observação"
    );
    a.consolidar_ok(&["--sessao", "s1"]);
    let pedido = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(pedido.contains("so-na-fila"), "{pedido}");
}

/// C3: o PreCompact é observação e conta.
#[test]
fn c3_pre_compact_conta_como_observacao() {
    let a = Ambiente::novo("precompact", json!({"a_cada_observacoes": 100}));
    a.hook(json!({"session_id": "s1", "hook_event_name": "SessionStart", "source": "startup"}));
    a.hook(json!({"session_id": "s1", "hook_event_name": "PreCompact", "trigger": "auto"}));
    assert_eq!(
        fs::metadata(a.progresso("s1", "contagem")).unwrap().len(),
        1
    );
}

/// C11: a rodada final do `SessionEnd` não some quando há uma rodada em andamento: espera por ela e roda.
#[test]
fn c11_rodada_final_espera_a_rodada_em_andamento() {
    let a = Ambiente::novo(
        "final-espera",
        json!({"a_cada_observacoes": 1, "automatico": true}),
    );
    a.responder("claude", &banco());
    fs::write(a.bin.join("dormir_pouco"), "").unwrap();
    a.hook(json!({"session_id": "s1", "hook_event_name": "SessionStart", "source": "startup"}));
    a.observar("s1", "echo primeira");
    esperar_chamadas(&a, 1);
    assert_eq!(a.estado()["consolidacao"]["em_andamento"], 1);
    a.observar("s1", "echo durante-a-rodada");
    a.hook(json!({"session_id": "s1", "hook_event_name": "SessionEnd", "reason": "exit"}));
    esperar_chamadas(&a, 2);
    let pedido = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(pedido.contains("durante-a-rodada"), "{pedido}");
}

/// C9: com a sessão aberta, uma página escrita à mão no caminho que a rodada propõe fica como está.
#[test]
fn c9_pagina_alheia_com_a_sessao_aberta() {
    let a = Ambiente::novo("alheia-aberta", json!({"a_cada_observacoes": 2}));
    a.mcp().chamar(
        "memoria_escrever_pagina",
        json!({"caminho": "decisoes/banco", "titulo": "Banco", "corpo": "Escrito à mão.", "tipo": "decisao"}),
    );
    a.responder("claude", &banco());
    a.sessao("s1", "qualquer coisa", false);
    esperar_chamadas(&a, 1);
    esperar_progresso(&a, "s1");
    assert_eq!(a.pagina("decisoes/banco", "corpo")["v"], "Escrito à mão.");
}

/// C11, regra (f): uma sessão já consolidada que não tem o progresso da spec 70 não volta a ser pendente: sem corte
/// não há como saber o que é novo, e as consolidadas antes da spec ficaram como estavam.
#[test]
fn c11_consolidada_sem_progresso_nao_volta_a_ser_pendente() {
    let a = Ambiente::novo("sem-progresso", json!({}));
    a.responder("claude", &banco());
    a.sessao("s1", "primeira", false);
    a.consolidar_ok(&["--sessao", "s1"]);
    fs::remove_file(a.progresso("s1", "consolidado.json")).unwrap();
    a.hook(json!({"session_id": "s1", "hook_event_name": "SessionEnd", "reason": "exit"}));
    assert_eq!(a.estado()["consolidacao"]["pendentes"], 0);
}

/// `consolidar --sessao <id> --tudo` ignora o corte e relê a sessão inteira; sem ele a repetida é incremental.
#[test]
fn consolidar_tudo_ignora_o_corte() {
    let a = Ambiente::novo("tudo", json!({}));
    a.responder("claude", &banco());
    a.sessao("s1", "prompt-antigo", false);
    a.consolidar_ok(&["--sessao", "s1"]);
    a.observar("s1", "echo comando-novo");
    a.esperar_indice("sessao:s1", &["observacao_registrada"], 3);
    a.consolidar_ok(&["--sessao", "s1"]);
    let incremental = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(incremental.contains("Rodada incremental"), "{incremental}");
    assert!(!incremental.contains("prompt-antigo"), "{incremental}");
    a.consolidar_ok(&["--sessao", "s1", "--tudo"]);
    let completa = a.arquivo_do_executor("pedido.txt").unwrap();
    assert!(!completa.contains("Rodada incremental"), "{completa}");
    assert!(completa.contains("prompt-antigo"), "{completa}");
    assert!(completa.contains("comando-novo"), "{completa}");
}
