//! Spec 68-memoria-no-codex: `memoria instalar --codex`, `memoria desinstalar --codex` e `memoria hook --agente codex`
//! de verdade, cada teste com `HOME`, `USERPROFILE` e `MEMORIA_DIR` próprios. Nenhum teste chama o Codex: o `codex`
//! do PATH é um script falso que grava os argumentos que recebeu.
//!
//! `fixtures/codex.json` segue os eventos que o `codex-cli 0.154.0` mandou aos hooks numa sessão real, com um
//! `CODEX_HOME` temporário: o `SessionStart`, o `UserPromptSubmit`, o `Stop` e o `SessionEnd` saíram dela, com os
//! caminhos anonimizados. Os `PostToolUse` têm a entrada do `apply_patch` e do `Bash` que a sessão real mandou ao
//! `PreToolUse`, com o `tool_response` que o código-fonte daquela versão acrescenta; o `PreCompact` segue o esquema
//! do código-fonte. O segundo turno (o segredo no prompt, o patch de três arquivos e o `.env`) foi escrito para os
//! testes no mesmo formato.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use porta::http::{self, codificar};
use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
const SESSAO_GRAVADA: &str = include_str!("fixtures/codex.json");
const SESSAO: &str = "01a272c2-9a5d-70c1-9310-f5380380be2c";
/// O nome da pasta de trabalho, que vira o projeto: ela não tem remoto do git.
const PROJETO: &str = "trabalho";
const OCIOSO_MINUTOS: f64 = 0.1;
/// Os índices leem o registro depois da escrita: a leitura espera por eles até aqui.
const ESPERA_DOS_INDICES: Duration = Duration::from_secs(15);
const EVENTOS: [&str; 6] = [
    "SessionStart",
    "UserPromptSubmit",
    "PostToolUse",
    "PreCompact",
    "Stop",
    "SessionEnd",
];

/// O `codex` falso: acrescenta os argumentos de cada chamada a `chamadas.txt`, ao lado dele.
#[cfg(windows)]
const CODEX_FALSO: (&str, &str) = (
    "codex.cmd",
    "@echo off\r\n>> \"%~dp0chamadas.txt\" echo %*\r\n",
);
#[cfg(not(windows))]
const CODEX_FALSO: (&str, &str) = (
    "codex",
    "#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/chamadas.txt\"\n",
);

struct Ambiente {
    raiz: PathBuf,
    casa: PathBuf,
    memoria: PathBuf,
    trabalho: PathBuf,
    bin: PathBuf,
    servidores: Vec<Child>,
}

impl Ambiente {
    fn novo(nome: &str) -> Ambiente {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!(
            "memoria-codex-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&raiz);
        let casa = raiz.join("casa");
        let memoria = raiz.join("memoria");
        let trabalho = raiz.join(PROJETO);
        let bin = raiz.join("bin");
        for pasta in [&casa, &memoria, &trabalho, &bin] {
            fs::create_dir_all(pasta).unwrap();
        }
        fs::write(
            memoria.join("configuracao.json"),
            json!({"ocioso_minutos": OCIOSO_MINUTOS}).to_string(),
        )
        .unwrap();
        let falso = bin.join(CODEX_FALSO.0);
        fs::write(&falso, CODEX_FALSO.1).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&falso, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Ambiente {
            raiz,
            casa,
            memoria,
            trabalho,
            bin,
            servidores: Vec::new(),
        }
    }

    fn codex(&self) -> PathBuf {
        self.casa.join(".codex")
    }

    fn hooks_json(&self) -> PathBuf {
        self.codex().join("hooks.json")
    }

    fn settings(&self) -> PathBuf {
        self.casa.join(".claude").join("settings.json")
    }

    fn path(&self) -> OsString {
        let mut pastas = vec![self.bin.clone()];
        pastas.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        std::env::join_paths(pastas).unwrap()
    }

    /// O `memoria` com a pasta pessoal, o diretório da memória e o PATH deste ambiente. O `CODEX_HOME` da máquina sai:
    /// a pasta do Codex é a da casa temporária.
    fn comando(&self, argumentos: &[&str]) -> Command {
        let mut comando = Command::new(MEMORIA);
        comando
            .args(argumentos)
            .env("HOME", &self.casa)
            .env("USERPROFILE", &self.casa)
            .env_remove("CODEX_HOME")
            .env("PATH", self.path())
            .env("MEMORIA_DIR", &self.memoria)
            .env_remove("MEMORIA_DESLIGADA")
            // A pasta temporária pode estar dentro de um repositório do git; o projeto não pode vir dele.
            .env("GIT_CEILING_DIRECTORIES", &self.raiz)
            .current_dir(&self.trabalho);
        comando
    }

    fn rodar(&self, argumentos: &[&str]) -> Output {
        self.comando(argumentos)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn rodar_ok(&self, argumentos: &[&str]) -> Output {
        let saida = self.rodar(argumentos);
        assert!(
            saida.status.success(),
            "{argumentos:?}: {}",
            String::from_utf8_lossy(&saida.stderr)
        );
        saida
    }

    fn chamadas_do_codex(&self) -> Vec<String> {
        fs::read_to_string(self.bin.join("chamadas.txt"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_string())
            .collect()
    }

    fn ler_json(&self, arquivo: &Path) -> Value {
        serde_json::from_slice(&fs::read(arquivo).unwrap()).unwrap()
    }

    /// As cópias `hooks.json.memoria-*` na pasta do Codex.
    fn copias(&self) -> Vec<PathBuf> {
        fs::read_dir(self.codex())
            .map(|d| {
                d.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("hooks.json.memoria-"))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Os eventos da sessão gravada, com o diretório de trabalho deste ambiente.
    fn eventos(&self) -> Vec<Value> {
        let eventos: Vec<Value> = serde_json::from_str(SESSAO_GRAVADA).unwrap();
        eventos
            .into_iter()
            .map(|mut evento| {
                evento["cwd"] = json!(self.trabalho);
                evento
            })
            .collect()
    }

    fn evento(&self, nome: &str) -> Value {
        self.eventos()
            .into_iter()
            .find(|e| e["hook_event_name"] == nome)
            .unwrap()
    }

    /// Roda o comando com a entrada no stdin e devolve o status e o stdout.
    fn com_stdin(&self, mut comando: Command, entrada: &str) -> (bool, String) {
        let mut filho = comando
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // O hook pode sair antes de ler tudo; o pipe fechado não é falha do teste.
        let _ = filho.stdin.take().unwrap().write_all(entrada.as_bytes());
        let saida = filho.wait_with_output().unwrap();
        (
            saida.status.success(),
            String::from_utf8_lossy(&saida.stdout).to_string(),
        )
    }

    /// `memoria hook` com os argumentos dados e o evento no stdin; devolve o stdout.
    fn hook(&self, argumentos: &[&str], evento: &Value) -> String {
        let mut todos = vec!["hook"];
        todos.extend_from_slice(argumentos);
        let (sucesso, saida) = self.com_stdin(self.comando(&todos), &evento.to_string());
        assert!(sucesso, "{evento}");
        saida
    }

    fn hook_do_codex(&self, evento: &Value) -> String {
        self.hook(&["--agente", "codex"], evento)
    }

    /// `memoria servir` como filho do teste, para poder ser morto.
    fn servir(&mut self) -> Servidor {
        let filho = self
            .comando(&["servir"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = filho.id();
        self.servidores.push(filho);
        let prazo = Instant::now() + Duration::from_secs(20);
        while Instant::now() < prazo {
            if let Ok(texto) = fs::read(self.memoria.join("servidor.json"))
                && let Ok(anuncio) = serde_json::from_slice::<Value>(&texto)
                && anuncio["pid"] == json!(pid)
            {
                return Servidor {
                    endereco: anuncio["endereco"].as_str().unwrap().to_string(),
                    token: fs::read_to_string(self.memoria.join("token"))
                        .unwrap()
                        .trim()
                        .to_string(),
                };
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("o servidor {pid} não se anunciou");
    }

    /// Para o servidor e sobe outro, que drena a fila antes de se anunciar. Com a máquina carregada, um hook que não
    /// alcança o servidor no prazo dele deixa o evento na fila (spec 62); o que estes testes medem é o que o evento
    /// grava, e não o prazo.
    fn drenar_a_fila(&mut self) -> Servidor {
        for filho in &mut self.servidores {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        self.servidores.clear();
        let _ = fs::remove_file(self.memoria.join("servidor.json"));
        self.servir()
    }

    /// O texto de uma ferramenta pelo `memoria mcp`, como o agente a chamaria.
    fn ferramenta(&self, nome: &str, argumentos: Value) -> String {
        let mut filho = self
            .comando(&["mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut entrada = filho.stdin.take().unwrap();
        let mut saida = BufReader::new(filho.stdout.take().unwrap());
        for mensagem in [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                   "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "teste", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": nome, "arguments": argumentos}}),
        ] {
            writeln!(entrada, "{mensagem}").unwrap();
        }
        entrada.flush().unwrap();
        let resposta = loop {
            let mut linha = String::new();
            assert!(saida.read_line(&mut linha).unwrap() > 0, "o stdout fechou");
            let resposta: Value = serde_json::from_str(&linha).unwrap();
            if resposta["id"] == json!(2) {
                break resposta;
            }
        };
        drop(entrada);
        let _ = filho.kill();
        let _ = filho.wait();
        resposta["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{resposta}"))
            .to_string()
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        for filho in &mut self.servidores {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        thread::sleep(Duration::from_millis(50));
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

struct Servidor {
    endereco: String,
    token: String,
}

impl Servidor {
    fn pedir(&self, metodo: &str, alvo: &str, corpo: Option<Value>) -> (u16, Value) {
        let corpo = corpo.map(|c| c.to_string());
        http::Cliente::novo()
            .chamar(
                &self.endereco,
                metodo,
                alvo,
                &self.token,
                corpo.as_deref().map(str::as_bytes),
                Duration::from_secs(10),
            )
            .unwrap()
    }

    fn cofre(&self, referencia: &str) -> String {
        let (status, corpo) = self.pedir(
            "GET",
            &format!(
                "/cofre?referencia={}&proposito=lembrar",
                codificar(referencia, false)
            ),
            None,
        );
        assert_eq!(status, 200, "{corpo}");
        corpo["texto"].as_str().unwrap().to_string()
    }

    /// Os acontecimentos de um tipo ligados à sessão, quando são `quantos`.
    fn da_sessao(&self, sessao: &str, tipo: &str, quantos: usize) -> Vec<Value> {
        let prazo = Instant::now() + ESPERA_DOS_INDICES;
        loop {
            let (status, corpo) = self.pedir(
                "POST",
                "/atravessar",
                Some(json!({
                    "origem": format!("sessao:{sessao}"),
                    "proposito": "lembrar",
                    "saltos": 1,
                    "tipos": [tipo],
                    "detalhe": true,
                    "acontecimentos": 10_000,
                })),
            );
            assert_eq!(status, 200, "{corpo}");
            let detalhe = corpo["detalhe"].as_array().cloned().unwrap_or_default();
            if detalhe.len() >= quantos {
                assert_eq!(detalhe.len(), quantos, "{tipo} a mais: {detalhe:?}");
                return detalhe;
            }
            assert!(
                Instant::now() < prazo,
                "só {} de {tipo}: {detalhe:?}",
                detalhe.len()
            );
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// O valor da relação, quando ele aparece.
    fn esperar(&self, entidade: &str, relacao: &str) -> Value {
        let prazo = Instant::now() + ESPERA_DOS_INDICES;
        loop {
            let (status, corpo) = self.pedir(
                "GET",
                &format!(
                    "/ler?entidade={}&relacao={relacao}&proposito=lembrar",
                    codificar(entidade, false)
                ),
                None,
            );
            if status == 200 && !corpo["valor"]["v"].is_null() {
                return corpo["valor"]["v"].clone();
            }
            assert!(Instant::now() < prazo, "{entidade} sem {relacao}: {corpo}");
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn dado<'a>(acontecimento: &'a Value, nome: &str) -> &'a str {
    acontecimento["dados"][nome]["v"]
        .as_str()
        .unwrap_or_default()
}

/// Algum arquivo sob `raiz` contém os bytes de `texto`.
fn contem(raiz: &Path, texto: &str) -> bool {
    let Ok(entradas) = fs::read_dir(raiz) else {
        return false;
    };
    entradas.filter_map(Result::ok).any(|e| {
        let caminho = e.path();
        if caminho.is_dir() {
            contem(&caminho, texto)
        } else {
            fs::read(&caminho).is_ok_and(|b| b.windows(texto.len()).any(|j| j == texto.as_bytes()))
        }
    })
}

/// Um `hooks.json` como o desta máquina: outras ferramentas nos mesmos eventos, com matcher e timeout.
fn hooks_alheios() -> Value {
    json!({
        "hooks": {
            "SessionStart": [{"matcher": "", "hooks": [{"type": "command",
                "command": "& \"C:\\outra\\ai-memory.exe\" hook --event session-start --agent codex"}]}],
            "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command",
                "command": "'C:\\outra\\caveman-blocks.exe' hook --harness claude", "timeout": 5}]}],
            "Stop": [{"matcher": "", "hooks": [{"type": "command",
                "command": "& \"C:\\outra\\ai-memory.exe\" hook --event stop --agent codex"}]}],
        }
    })
}

/// Os hooks da memória num evento do `hooks.json`.
fn nossos(hooks: &Value, evento: &str) -> Vec<Value> {
    hooks["hooks"][evento]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["hooks"].as_array().cloned().unwrap_or_default())
        .filter(|h| {
            h["command"]
                .as_str()
                .is_some_and(|c| c.contains(MEMORIA) && c.ends_with(" hook --agente codex"))
        })
        .collect()
}

/// C1, C2 e C3: os seis hooks entram com o comando da memória, o que já estava fica igual, a cópia é do original, a
/// gravação não deixa temporário e a segunda vez não duplica nada.
#[test]
fn c1_c2_c3_instalar_hooks_no_codex() {
    let a = Ambiente::novo("c1");
    fs::create_dir_all(a.codex()).unwrap();
    let original = hooks_alheios();
    fs::write(
        a.hooks_json(),
        serde_json::to_vec_pretty(&original).unwrap(),
    )
    .unwrap();

    a.rodar_ok(&["instalar", "--codex", "--hooks"]);
    let instalado = a.ler_json(&a.hooks_json());
    for evento in EVENTOS {
        let hooks = nossos(&instalado, evento);
        assert_eq!(hooks.len(), 1, "{evento}: {instalado}");
        let comando = hooks[0]["command"].as_str().unwrap();
        if cfg!(windows) {
            assert_eq!(comando, format!("& \"{MEMORIA}\" hook --agente codex"));
        } else {
            assert_eq!(comando, format!("\"{MEMORIA}\" hook --agente codex"));
        }
    }
    // C2: cada grupo que já estava continua lá, com o mesmo JSON, e na mesma posição.
    for (evento, grupos) in original["hooks"].as_object().unwrap() {
        for (i, grupo) in grupos.as_array().unwrap().iter().enumerate() {
            assert_eq!(&instalado["hooks"][evento][i], grupo, "{evento}");
        }
    }
    // C3: a cópia guarda o original, e não sobra temporário da gravação.
    let copias = a.copias();
    assert_eq!(copias.len(), 1);
    assert_eq!(a.ler_json(&copias[0]), original);
    assert!(!a.codex().join("hooks.tmp").exists());

    a.rodar_ok(&["instalar", "--codex", "--hooks"]);
    assert_eq!(
        a.ler_json(&a.hooks_json()),
        instalado,
        "a segunda vez muda algo"
    );
    assert_eq!(a.copias().len(), 1, "a segunda vez guardou outra cópia");
}

/// C4: sem `hooks.json`, ele nasce só com os hooks da memória; um `hooks.json` que não é JSON fica intocado e o
/// comando termina com erro.
#[test]
fn c4_sem_hooks_json_e_hooks_json_invalido() {
    let a = Ambiente::novo("c4");
    a.rodar_ok(&["instalar", "--codex", "--hooks"]);
    let criado = a.ler_json(&a.hooks_json());
    let eventos: Vec<&String> = criado["hooks"].as_object().unwrap().keys().collect();
    assert_eq!(eventos, EVENTOS, "{criado}");
    for evento in EVENTOS {
        let grupos = criado["hooks"][evento].as_array().unwrap();
        assert_eq!(grupos.len(), 1, "{evento}");
        assert_eq!(nossos(&criado, evento).len(), 1, "{evento}");
    }
    assert_eq!(criado.as_object().unwrap().len(), 1, "{criado}");
    assert!(a.copias().is_empty());

    let quebrado = b"{ \"hooks\": { isto nao e json";
    fs::write(a.hooks_json(), quebrado).unwrap();
    let saida = a.rodar(&["instalar", "--codex", "--hooks"]);
    assert!(!saida.status.success());
    assert_eq!(fs::read(a.hooks_json()).unwrap(), quebrado);
    assert!(a.copias().is_empty());
}

/// C5: `instalar --codex --mcp` mostra o comando e não roda o `codex`; com `--sim`, roda.
#[test]
fn c5_registro_do_mcp_no_codex() {
    let a = Ambiente::novo("c5");
    let saida = a.rodar_ok(&["instalar", "--codex", "--mcp"]);
    assert_eq!(
        String::from_utf8_lossy(&saida.stdout).trim(),
        format!("codex mcp add memoria -- {MEMORIA} mcp")
    );
    assert!(a.chamadas_do_codex().is_empty(), "rodou sem --sim");
    assert!(!a.codex().exists(), "o --mcp mexeu na pasta do Codex");

    a.rodar_ok(&["instalar", "--codex", "--mcp", "--sim"]);
    assert_eq!(
        a.chamadas_do_codex(),
        [format!("mcp add memoria -- {MEMORIA} mcp")]
    );
}

/// C6: `desinstalar --codex` tira só os hooks da memória e roda `codex mcp remove memoria`.
#[test]
fn c6_desinstalar_do_codex() {
    let a = Ambiente::novo("c6");
    fs::create_dir_all(a.codex()).unwrap();
    let original = hooks_alheios();
    fs::write(
        a.hooks_json(),
        serde_json::to_vec_pretty(&original).unwrap(),
    )
    .unwrap();
    a.rodar_ok(&["instalar", "--codex", "--hooks"]);
    a.rodar_ok(&["desinstalar", "--codex"]);
    assert_eq!(a.ler_json(&a.hooks_json()), original);
    assert_eq!(a.chamadas_do_codex(), ["mcp remove memoria"]);
}

/// Os arquivos sob a pasta, com o conteúdo de cada um.
fn fotografia(pasta: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut arquivos = Vec::new();
    for entrada in fs::read_dir(pasta).unwrap().filter_map(Result::ok) {
        let caminho = entrada.path();
        if caminho.is_dir() {
            arquivos.extend(fotografia(&caminho));
        } else {
            arquivos.push((caminho.clone(), fs::read(&caminho).unwrap()));
        }
    }
    arquivos.sort();
    arquivos
}

/// C7 e C8: `desinstalar --codex` não toca no Claude Code, `desinstalar` não toca no Codex, e o `config.toml` do
/// Codex nunca é escrito pela memória.
#[test]
fn c7_c8_cada_desinstalar_no_seu_agente() {
    let a = Ambiente::novo("c7");
    fs::create_dir_all(a.codex()).unwrap();
    fs::create_dir_all(a.settings().parent().unwrap()).unwrap();
    let config = b"model = \"gpt-6-astra\"\n\n[mcp_servers.outro]\ncommand = \"outro\"\n";
    fs::write(a.codex().join("config.toml"), config).unwrap();
    fs::write(
        a.hooks_json(),
        serde_json::to_vec_pretty(&hooks_alheios()).unwrap(),
    )
    .unwrap();
    a.rodar_ok(&["instalar", "--hooks"]);
    a.rodar_ok(&["instalar", "--codex", "--hooks", "--mcp", "--sim"]);

    let claude = fotografia(a.settings().parent().unwrap());
    a.rodar_ok(&["desinstalar", "--codex"]);
    assert_eq!(fotografia(a.settings().parent().unwrap()), claude);

    a.rodar_ok(&["instalar", "--codex", "--hooks"]);
    let codex = fotografia(&a.codex());
    a.rodar_ok(&["desinstalar"]);
    assert_eq!(fotografia(&a.codex()), codex);

    // C8: o config.toml continua byte a byte o que era, e o MCP só passou pelo `codex`.
    assert_eq!(fs::read(a.codex().join("config.toml")).unwrap(), config);
    assert_eq!(
        a.chamadas_do_codex(),
        [
            format!("mcp add memoria -- {MEMORIA} mcp"),
            "mcp remove memoria".to_string(),
        ]
    );
}

/// O shell em que o Codex roda os hooks: o PowerShell no Windows, o `sh` em unix.
fn shell_do_codex(comando_do_hook: &str) -> Command {
    let mut comando = if cfg!(windows) {
        let mut comando = Command::new("powershell.exe");
        comando.args(["-NoLogo", "-NoProfile", "-Command"]);
        comando
    } else {
        let mut comando = Command::new("sh");
        comando.arg("-c");
        comando
    };
    comando.arg(comando_do_hook);
    comando
}

/// C9: o comando gravado no `hooks.json`, rodado pelo shell do Codex com um evento válido, sai com 0 e grava o evento.
#[test]
fn c9_comando_roda_no_shell_do_codex() {
    let mut a = Ambiente::novo("c9");
    a.rodar_ok(&["instalar", "--codex", "--hooks"]);
    let instalado = a.ler_json(&a.hooks_json());
    a.servir();
    for evento in ["SessionStart", "UserPromptSubmit"] {
        let comando_do_hook = nossos(&instalado, evento)[0]["command"]
            .as_str()
            .unwrap()
            .to_string();
        let mut comando = shell_do_codex(&comando_do_hook);
        comando
            .env("MEMORIA_DIR", &a.memoria)
            .env_remove("MEMORIA_DESLIGADA")
            .env("GIT_CEILING_DIRECTORIES", &a.raiz)
            .current_dir(&a.trabalho);
        let (sucesso, _) = a.com_stdin(comando, &a.evento(evento).to_string());
        assert!(sucesso, "{evento}: {comando_do_hook}");
    }
    let servidor = a.drenar_a_fila();
    let observacoes = servidor.da_sessao(SESSAO, "observacao_registrada", 1);
    assert_eq!(dado(&observacoes[0], "evento"), "UserPromptSubmit");
    assert!(
        servidor
            .cofre(dado(&observacoes[0], "conteudo"))
            .contains("MARCA-DO-PROMPT-CODEX")
    );
}

/// C10, C11, C12 e C14: a sessão do Codex inteira pelo `memoria hook --agente codex`, com o servidor no ar.
#[test]
fn c10_c11_c12_c14_sessao_do_codex_de_ponta_a_ponta() {
    let mut a = Ambiente::novo("sessao");
    a.servir();
    for evento in a.eventos() {
        a.hook_do_codex(&evento);
    }
    let servidor = a.drenar_a_fila();

    // C10: a sessão é criada, no projeto do cwd.
    let sessao = format!("sessao:{SESSAO}");
    assert_eq!(
        servidor.esperar(&sessao, "projeto"),
        format!("projeto:{PROJETO}")
    );

    // 2 prompts, 3 usos de ferramenta (o patch do .env fica de fora: C14) e 1 compactação.
    let observacoes = servidor.da_sessao(SESSAO, "observacao_registrada", 6);
    let textos: Vec<(String, String, String)> = observacoes
        .iter()
        .map(|o| {
            (
                dado(o, "evento").to_string(),
                dado(o, "ferramenta").to_string(),
                servidor.cofre(dado(o, "conteudo")),
            )
        })
        .collect();
    let prompts: Vec<&String> = textos
        .iter()
        .filter(|(e, _, _)| e == "UserPromptSubmit")
        .map(|(_, _, t)| t)
        .collect();
    assert_eq!(prompts.len(), 2, "{textos:?}");
    assert!(prompts[0].contains("MARCA-DO-PROMPT-CODEX"), "{textos:?}");
    let usos: Vec<(&str, &str)> = textos
        .iter()
        .filter(|(e, _, _)| e == "PostToolUse")
        .map(|(_, f, t)| (f.as_str(), t.as_str()))
        .collect();
    assert_eq!(usos.len(), 3, "{usos:?}");
    assert!(
        usos.contains(&(
            "apply_patch",
            "file_path: C:/Users/usuario/projeto/nota.txt"
        )),
        "{usos:?}"
    );
    assert!(usos.contains(&("Bash", "command: git status")), "{usos:?}");
    assert!(
        textos
            .iter()
            .all(|(_, _, t)| !t.contains("SAIDA-DA-FERRAMENTA") && !t.contains("+oi")),
        "{textos:?}"
    );

    // C14: o segredo do prompt foi trocado antes de gravar, e nada sob o diretório o tem; o patch do .env não gerou
    // observação nem deixou o conteúdo dele.
    assert!(
        prompts[1].contains("GITHUB_TOKEN=[removido:token]"),
        "{}",
        prompts[1]
    );
    assert!(!contem(
        &a.memoria,
        "ghp_abcdefghijklmnopqrstuvwxyz0123456789"
    ));
    assert!(
        textos.iter().all(|(_, _, t)| !t.contains(".env")),
        "{textos:?}"
    );
    assert!(!contem(&a.memoria, "CONTEUDO-DO-ENV"));

    // C11: a sessão registra o agente que a gerou.
    let iniciada = servidor.da_sessao(SESSAO, "sessao_iniciada", 1);
    assert_eq!(dado(&iniciada[0], "agente"), "codex");

    // C12: o resumo conta os arquivos dos cabeçalhos do apply_patch, sem repetir, e o comando de shell.
    assert_eq!(servidor.esperar(&sessao, "estado_da_sessao"), "encerrada");
    let pagina = format!("pagina:{PROJETO}/sessoes/{SESSAO}");
    let corpo = servidor.esperar(&pagina, "corpo");
    let corpo = corpo.as_str().unwrap();
    for esperado in [
        "- prompts: 2",
        "- comandos: 1",
        "- arquivos editados: 3",
        "  - C:/Users/usuario/projeto/nota.txt",
        "  - C:/Users/usuario/projeto/src/lib.rs",
        "  - C:/Users/usuario/projeto/docs/velho.md",
    ] {
        assert!(corpo.contains(esperado), "falta {esperado:?} em:\n{corpo}");
    }

    // C11: `memoria_por_que` da página da sessão mostra o agente.
    let por_que = a.ferramenta(
        "memoria_por_que",
        json!({"projeto": PROJETO, "caminho": format!("sessoes/{SESSAO}")}),
    );
    assert!(por_que.contains("autor: codex"), "{por_que}");
    assert!(por_que.contains(&format!("sessão: {SESSAO}")), "{por_que}");
}

/// C13: o `SessionStart` do Codex recebe o briefing em `hookSpecificOutput.additionalContext`.
#[test]
fn c13_briefing_no_session_start_do_codex() {
    let mut a = Ambiente::novo("c13");
    let _servidor = a.servir();
    // O briefing só sai quando o servidor responde dentro do prazo do hook: com a máquina carregada, uma sessão nova
    // tenta de novo, até três.
    let saida = (0..3)
        .map(|n| {
            let mut inicio = a.evento("SessionStart");
            inicio["session_id"] = json!(format!("s-c13-{n}"));
            a.hook_do_codex(&inicio)
        })
        .find(|saida| !saida.trim().is_empty())
        .unwrap_or_default();
    let saida: Value = serde_json::from_str(saida.trim())
        .unwrap_or_else(|e| panic!("o stdout não é JSON ({e}): {saida}"));
    assert_eq!(saida["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let briefing = saida["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or_else(|| panic!("sem additionalContext: {saida}"));
    assert!(!briefing.is_empty());
}

/// C15 e C11: sem `--agente`, o evento continua sendo do Claude Code, e a sessão e a página dizem isso.
#[test]
fn c15_sem_agente_e_claude_code() {
    let mut a = Ambiente::novo("c15");
    a.servir();
    let sessao = "s-claude";
    for nome in ["SessionStart", "UserPromptSubmit", "SessionEnd"] {
        let mut evento = a.evento(nome);
        evento["session_id"] = json!(sessao);
        a.hook(&[], &evento);
    }
    let servidor = a.drenar_a_fila();
    let iniciada = servidor.da_sessao(sessao, "sessao_iniciada", 1);
    assert_eq!(dado(&iniciada[0], "agente"), "claude-code");
    assert_eq!(
        servidor.da_sessao(sessao, "observacao_registrada", 1).len(),
        1
    );
    servidor.esperar(&format!("pagina:{PROJETO}/sessoes/{sessao}"), "corpo");
    let por_que = a.ferramenta(
        "memoria_por_que",
        json!({"projeto": PROJETO, "caminho": format!("sessoes/{sessao}")}),
    );
    assert!(por_que.contains("autor: claude-code"), "{por_que}");
}

/// De ponta a ponta com o Codex instalado: só roda quando pedido (`cargo test -p memoria --test codex -- --ignored`),
/// com `MEMORIA_TESTE_CODEX_AUTH` apontando um `auth.json`. A cópia dele vive num `CODEX_HOME` temporário, apagado no
/// fim; o `~/.codex` real nunca é lido nem escrito.
#[test]
#[ignore = "chama o Codex de verdade"]
fn ponta_a_ponta_com_o_codex_instalado() {
    let auth = std::env::var_os("MEMORIA_TESTE_CODEX_AUTH")
        .expect("defina MEMORIA_TESTE_CODEX_AUTH com o caminho de um auth.json");
    let mut a = Ambiente::novo("ponta");
    let codex_home = a.raiz.join("codex-home");
    fs::create_dir_all(&codex_home).unwrap();
    fs::copy(&auth, codex_home.join("auth.json")).unwrap();
    let mut instalar = a.comando(&["instalar", "--codex", "--hooks"]);
    assert!(
        instalar
            .env("CODEX_HOME", &codex_home)
            .status()
            .unwrap()
            .success()
    );
    let servidor = a.servir();
    // O PATH sem o codex falso; os hooks já estão revisados por quem pediu o teste.
    let status = Command::new(if cfg!(windows) { "codex.cmd" } else { "codex" })
        .args([
            "exec",
            "--skip-git-repo-check",
            "--dangerously-bypass-hook-trust",
            "Responda só: ok",
        ])
        .env("CODEX_HOME", &codex_home)
        .env("MEMORIA_DIR", &a.memoria)
        .env("GIT_CEILING_DIRECTORIES", &a.raiz)
        .current_dir(&a.trabalho)
        .stdin(Stdio::null())
        .status();
    let _ = fs::remove_file(codex_home.join("auth.json"));
    assert!(status.unwrap().success());
    let entradas = servidor.pedir("GET", "/especies?proposito=lembrar", None).1;
    let sessoes = entradas["especies"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["especie"] == "sessao")
        .and_then(|e| e["entidades"].as_u64())
        .unwrap_or(0);
    assert!(sessoes >= 1, "{entradas}");
}
