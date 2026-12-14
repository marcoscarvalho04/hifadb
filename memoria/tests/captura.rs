//! Spec 62-memoria-captura: `memoria hook` de verdade, alimentado com os eventos de uma sessão do Claude Code
//! (`fixtures/sessao.json`, anonimizados), cada teste com um `MEMORIA_DIR` próprio.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use porta::http::{self, codificar};
use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
const SESSAO_GRAVADA: &str = include_str!("fixtures/sessao.json");
const SESSAO: &str = "5f0c2a9e-0d1b-4c3e-9a77-2b8f61d4e0aa";
/// O nome da pasta de trabalho, que vira o projeto: ela não tem remoto do git.
const PROJETO: &str = "trabalho";
const OCIOSO_MINUTOS: f64 = 0.1;
/// O prazo prometido do hook, de relógio.
const PRAZO_DO_HOOK: Duration = Duration::from_secs(2);
/// Os índices leem o registro depois da escrita: a leitura espera por eles até aqui.
const ESPERA_DOS_INDICES: Duration = Duration::from_secs(15);

struct Ambiente {
    raiz: PathBuf,
    memoria: PathBuf,
    trabalho: PathBuf,
    servidores: Vec<Child>,
}

impl Ambiente {
    fn novo(nome: &str) -> Ambiente {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!(
            "memoria-captura-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&raiz);
        let memoria = raiz.join("memoria");
        let trabalho = raiz.join(PROJETO);
        fs::create_dir_all(&memoria).unwrap();
        fs::create_dir_all(&trabalho).unwrap();
        fs::write(
            memoria.join("configuracao.json"),
            json!({"ocioso_minutos": OCIOSO_MINUTOS}).to_string(),
        )
        .unwrap();
        Ambiente {
            raiz,
            memoria,
            trabalho,
            servidores: Vec::new(),
        }
    }

    fn comando(&self, subcomando: &str) -> Command {
        let mut comando = Command::new(MEMORIA);
        comando
            .arg(subcomando)
            .env("MEMORIA_DIR", &self.memoria)
            .env_remove("MEMORIA_DESLIGADA")
            // A pasta temporária pode estar dentro de um repositório do git; o projeto não pode vir dele.
            .env("GIT_CEILING_DIRECTORIES", &self.raiz);
        comando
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

    /// `memoria hook` com a entrada no stdin; devolve o status e o tempo de relógio.
    fn hook(&self, entrada: &str) -> (ExitStatus, Duration) {
        self.hook_com(self.comando("hook"), entrada)
    }

    fn hook_com(&self, mut comando: Command, entrada: &str) -> (ExitStatus, Duration) {
        let inicio = Instant::now();
        let mut filho = comando
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // O hook pode sair antes de ler tudo; o pipe fechado não é falha do teste.
        let _ = filho.stdin.take().unwrap().write_all(entrada.as_bytes());
        let status = filho.wait().unwrap();
        (status, inicio.elapsed())
    }

    fn hook_ok(&self, entrada: &Value) {
        let (status, tempo) = self.hook(&entrada.to_string());
        assert!(status.success(), "{entrada}");
        assert!(tempo < PRAZO_DO_HOOK, "{tempo:?}: {entrada}");
    }

    /// `memoria servir` como filho do teste, para poder ser morto.
    fn servir(&mut self) -> Servidor {
        let filho = self
            .comando("servir")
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

    fn parar_servidores(&mut self) {
        for filho in &mut self.servidores {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        self.servidores.clear();
        let _ = fs::remove_file(self.memoria.join("servidor.json"));
    }

    /// A trava do diretório, presa pelo teste: todo servidor que tentar subir desiste, e o servidor fica fora.
    fn prender_a_trava(&self) -> File {
        let trava = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.memoria.join("trava"))
            .unwrap();
        trava.try_lock().unwrap();
        trava
    }

    fn na_fila(&self) -> Vec<PathBuf> {
        let mut arquivos: Vec<PathBuf> = fs::read_dir(self.memoria.join("fila"))
            .map(|d| {
                d.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|x| x == "json"))
                    .collect()
            })
            .unwrap_or_default();
        arquivos.sort();
        arquivos
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        self.parar_servidores();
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
        corpo["valor"]["v"].clone()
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

    fn entidades(&self, especie: &str) -> u64 {
        let (status, corpo) = self.pedir("GET", "/especies?proposito=lembrar", None);
        assert_eq!(status, 200, "{corpo}");
        corpo["especies"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|e| e["especie"] == especie)
            .and_then(|e| e["entidades"].as_u64())
            .unwrap_or(0)
    }

    /// As observações da sessão, na ordem do registro, quando são `quantas`.
    fn observacoes(&self, quantas: usize) -> Vec<Value> {
        let prazo = Instant::now() + ESPERA_DOS_INDICES;
        loop {
            let (status, corpo) = self.pedir(
                "POST",
                "/atravessar",
                Some(json!({
                    "origem": format!("sessao:{SESSAO}"),
                    "proposito": "lembrar",
                    "saltos": 1,
                    "tipos": ["observacao_registrada"],
                    "detalhe": true,
                    "acontecimentos": 10_000,
                })),
            );
            assert_eq!(status, 200, "{corpo}");
            let detalhe = corpo["detalhe"].as_array().cloned().unwrap_or_default();
            if detalhe.len() >= quantas {
                assert_eq!(detalhe.len(), quantas, "observações a mais: {detalhe:?}");
                return detalhe;
            }
            assert!(
                Instant::now() < prazo,
                "só {} observações: {detalhe:?}",
                detalhe.len()
            );
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn esperar_entidades(&self, especie: &str, quantas: u64) {
        let prazo = Instant::now() + ESPERA_DOS_INDICES;
        while self.entidades(especie) < quantas {
            assert!(Instant::now() < prazo, "faltam entidades de {especie}");
            thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(self.entidades(especie), quantas, "{especie}");
    }
}

fn dado<'a>(observacao: &'a Value, nome: &str) -> &'a str {
    observacao["dados"][nome]["v"].as_str().unwrap_or_default()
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

/// C1, C2, C3, C4, C5, C6, C8 e C11: a sessão gravada inteira, com o servidor no ar.
#[test]
fn sessao_gravada_de_ponta_a_ponta() {
    let mut a = Ambiente::novo("sessao");
    let servidor = a.servir();
    // C1: os seis eventos são lidos do stdin e o hook sai com 0 em cada um.
    for evento in a.eventos() {
        a.hook_ok(&evento);
    }

    // C2: o segundo SessionStart (retomada) não cria outra sessão, e a sessão é do projeto do cwd.
    let sessao = format!("sessao:{SESSAO}");
    servidor.esperar_entidades("sessao", 1);
    assert_eq!(
        servidor.ler(&sessao, "projeto"),
        format!("projeto:{PROJETO}")
    );

    // 3 prompts, 6 usos de ferramenta (o Read do .env fica de fora: C8) e 1 compactação.
    let observacoes = servidor.observacoes(10);
    let textos: Vec<(String, String, String)> = observacoes
        .iter()
        .map(|o| {
            // C6: no registro, o conteúdo é só a referência ao cofre, com a sessão como titular.
            let referencia = dado(o, "conteudo");
            assert!(
                referencia.starts_with(&format!("cofre:{sessao}/")),
                "{referencia}"
            );
            (
                dado(o, "evento").to_string(),
                dado(o, "ferramenta").to_string(),
                servidor.cofre(referencia),
            )
        })
        .collect();

    // C3: cada prompt vira uma observação com o texto dele.
    let prompts: Vec<&String> = textos
        .iter()
        .filter(|(e, _, _)| e == "UserPromptSubmit")
        .map(|(_, _, t)| t)
        .collect();
    assert_eq!(prompts.len(), 3, "{textos:?}");
    assert!(prompts[0].contains("MARCA-DO-PRIMEIRO-PROMPT"));
    // C5: o token do prompt foi trocado antes de gravar, e nem o cofre cifrado nem nada sob o diretório o tem.
    assert!(
        prompts[1].contains("GITHUB_TOKEN=[removido:token]"),
        "{}",
        prompts[1]
    );
    assert!(!contem(
        &a.memoria,
        "ghp_abcdefghijklmnopqrstuvwxyz0123456789"
    ));

    // C4: o uso de ferramenta leva o nome e o resumo da entrada, e nunca a saída.
    let usos: Vec<(&str, &str)> = textos
        .iter()
        .filter(|(e, _, _)| e == "PostToolUse")
        .map(|(_, f, t)| (f.as_str(), t.as_str()))
        .collect();
    assert_eq!(usos.len(), 6, "{usos:?}");
    assert!(usos.contains(&("Grep", "pattern: fn chamar")), "{usos:?}");
    assert!(
        usos.contains(&("Bash", "command: cargo test -p cliente")),
        "{usos:?}"
    );
    assert!(
        usos.contains(&("Edit", "file_path: /home/usuario/projeto/src/http.rs")),
        "{usos:?}"
    );
    assert!(
        textos
            .iter()
            .all(|(_, _, t)| !t.contains("SAIDA-DA-FERRAMENTA"))
    );
    // C8: o caminho ignorado não gerou observação.
    assert!(
        textos.iter().all(|(_, _, t)| !t.contains(".env")),
        "{textos:?}"
    );

    // C6: o texto de um prompt que não vai ao resumo não está em claro em nenhum arquivo.
    assert!(!contem(&a.memoria, "MARCA-DO-PROMPT-DO-MEIO"));

    // C11: a sessão encerrada e a página de resumo, montada sem modelo.
    assert_eq!(servidor.ler(&sessao, "estado_da_sessao"), "encerrada");
    assert!(servidor.ler(&sessao, "fim").is_i64());
    let pagina = format!("pagina:{PROJETO}/sessoes/{SESSAO}");
    assert_eq!(servidor.ler(&pagina, "tipo_da_pagina"), "sessao");
    let corpo = servidor.ler(&pagina, "corpo");
    let corpo = corpo.as_str().unwrap();
    for esperado in [
        "- prompts: 3",
        "- comandos: 2",
        "- arquivos editados: 2",
        "  - /home/usuario/projeto/src/http.rs",
        "  - /home/usuario/projeto/docs/notas.md",
    ] {
        assert!(corpo.contains(esperado), "falta {esperado:?} em:\n{corpo}");
    }
    // O primeiro e o último prompt da página ficam no cofre, com a sessão como titular, e não no corpo do registro.
    let trechos = trechos_de_prompt(&servidor, &sessao);
    for esperado in ["MARCA-DO-PRIMEIRO-PROMPT", "MARCA-DO-ULTIMO-PROMPT"] {
        assert!(
            trechos.contains(esperado),
            "falta {esperado:?} em:\n{trechos}"
        );
        assert!(
            !corpo.contains(esperado),
            "{esperado:?} em claro no corpo:\n{corpo}"
        );
    }
    assert!(!trechos.contains("MARCA-DO-PROMPT-DO-MEIO"), "{trechos}");
    assert!(!corpo.contains("MARCA-DO-PROMPT-DO-MEIO"), "{corpo}");
}

/// Os trechos de prompt da página da sessão, decifrados do cofre.
fn trechos_de_prompt(servidor: &Servidor, sessao: &str) -> String {
    let referencia = servidor.ler(sessao, "trechos_de_prompt");
    let referencia = referencia.as_str().unwrap();
    assert!(
        referencia.starts_with(&format!("cofre:{sessao}/")),
        "{referencia}"
    );
    servidor.cofre(referencia)
}

/// C11: o primeiro e o último prompt vão à página cortados em 200 caracteres.
#[test]
fn c11_prompts_do_resumo_cortados() {
    let mut a = Ambiente::novo("c11");
    let servidor = a.servir();
    let mut inicio = a.evento("SessionStart");
    inicio["session_id"] = json!("s-c11");
    a.hook_ok(&inicio);
    let mut prompt = a.evento("UserPromptSubmit");
    prompt["session_id"] = json!("s-c11");
    prompt["prompt"] = json!(format!("{}DEPOIS-DO-CORTE", "a".repeat(200)));
    a.hook_ok(&prompt);
    let mut fim = a.evento("SessionEnd");
    fim["session_id"] = json!("s-c11");
    a.hook_ok(&fim);
    let trechos = trechos_de_prompt(&servidor, "sessao:s-c11");
    assert!(
        trechos.contains(&format!("{}…", "a".repeat(200))),
        "{trechos}"
    );
    assert!(!trechos.contains("DEPOIS-DO-CORTE"), "{trechos}");
}

/// C9: com o servidor fora, o hook sai com 0 em menos de 2 s e o evento vai para a fila.
#[test]
fn c9_servidor_fora() {
    let a = Ambiente::novo("c9-fora");
    let _trava = a.prender_a_trava();
    let (status, tempo) = a.hook(&a.evento("UserPromptSubmit").to_string());
    assert!(status.success());
    assert!(tempo < PRAZO_DO_HOOK, "{tempo:?}");
    assert_eq!(a.na_fila().len(), 1);
}

/// C9: entrada inválida, diretório ilegível e stdin que nunca fecha: código 0, em menos de 2 s.
#[test]
fn c9_entrada_invalida_e_diretorio_ilegivel() {
    let a = Ambiente::novo("c9-invalida");
    for entrada in [
        "isto não é json",
        "",
        "{\"hook_event_name\": \"SessionStart\"}",
    ] {
        let (status, tempo) = a.hook(entrada);
        assert!(status.success(), "{entrada}");
        assert!(tempo < PRAZO_DO_HOOK, "{tempo:?}: {entrada}");
    }

    // Um arquivo no lugar do diretório: não há onde gravar nem onde enfileirar.
    let arquivo = a.raiz.join("nao-e-pasta");
    fs::write(&arquivo, b"x").unwrap();
    let mut comando = a.comando("hook");
    comando.env("MEMORIA_DIR", &arquivo);
    let (status, tempo) = a.hook_com(comando, &a.evento("UserPromptSubmit").to_string());
    assert!(status.success());
    assert!(tempo < PRAZO_DO_HOOK, "{tempo:?}");

    let inicio = Instant::now();
    let mut aberto = a
        .comando("hook")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // `wait` fecharia o stdin que ficou com o filho; tirado dele, o stdin continua aberto até o fim do teste.
    let _stdin_aberto = aberto.stdin.take();
    let status = aberto.wait().unwrap();
    assert!(status.success());
    assert!(inicio.elapsed() < PRAZO_DO_HOOK, "{:?}", inicio.elapsed());
}

/// C10: os eventos da fila entram em ordem quando o servidor sobe, e reenviá-los não duplica nada.
#[test]
fn c10_fila_drena_em_ordem_sem_duplicar() {
    let mut a = Ambiente::novo("c10");
    let trava = a.prender_a_trava();
    let mut eventos = vec![a.evento("SessionStart")];
    for n in 1..=3 {
        let mut prompt = a.evento("UserPromptSubmit");
        prompt["prompt"] = json!(format!("prompt número {n}"));
        eventos.push(prompt);
    }
    for evento in &eventos {
        a.hook_ok(evento);
    }
    let fila = a.na_fila();
    assert_eq!(fila.len(), 4);
    let copias: Vec<(PathBuf, Vec<u8>)> = fila
        .iter()
        .map(|f| (f.clone(), fs::read(f).unwrap()))
        .collect();
    drop(trava);

    let servidor = a.servir();
    assert!(a.na_fila().is_empty(), "a fila drena antes do anúncio");
    let ordem: Vec<String> = servidor
        .observacoes(3)
        .iter()
        .map(|o| servidor.cofre(dado(o, "conteudo")))
        .collect();
    assert_eq!(
        ordem,
        ["prompt número 1", "prompt número 2", "prompt número 3"]
    );
    servidor.esperar_entidades("sessao", 1);

    // Os mesmos eventos de novo na fila, como se a queda tivesse vindo antes de apagá-los.
    a.parar_servidores();
    for (arquivo, bytes) in &copias {
        fs::write(arquivo, bytes).unwrap();
    }
    let servidor = a.servir();
    assert!(a.na_fila().is_empty());
    // Uma escrita nova depois da drenagem: quando ela aparece na travessia, os índices já leram tudo o que veio antes.
    a.hook_ok(&a.evento("PreCompact"));
    let observacoes = servidor.observacoes(4);
    assert_eq!(dado(&observacoes[3], "evento"), "PreCompact");
    servidor.esperar_entidades("sessao", 1);
}

/// C12: com `MEMORIA_DESLIGADA=1`, o hook não grava nada e sai com 0.
#[test]
fn c12_desligada_nao_grava_nada() {
    let a = Ambiente::novo("c12");
    let vazio = a.raiz.join("nunca-criado");
    let mut comando = a.comando("hook");
    comando
        .env("MEMORIA_DIR", &vazio)
        .env("MEMORIA_DESLIGADA", "1");
    let (status, _) = a.hook_com(comando, &a.evento("UserPromptSubmit").to_string());
    assert!(status.success());
    assert!(!vazio.exists());
}

/// C13 e C14: `instalar --hooks` duas vezes e `desinstalar` sobre um `settings.json` com outras chaves.
#[test]
fn c13_c14_instalar_e_desinstalar() {
    let a = Ambiente::novo("c13");
    let casa = a.raiz.join("casa");
    let pasta = casa.join(".claude");
    fs::create_dir_all(&pasta).unwrap();
    let original = json!({
        "model": "opus",
        "permissions": {"allow": ["Bash(ls)"], "deny": []},
        "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "notify-send pronto"}]}]},
        "statusLine": {"type": "command", "command": "echo oi"},
    });
    let settings = pasta.join("settings.json");
    fs::write(&settings, serde_json::to_vec_pretty(&original).unwrap()).unwrap();
    let rodar = |argumentos: &[&str]| {
        let status = Command::new(MEMORIA)
            .args(argumentos)
            .env("HOME", &casa)
            .env("USERPROFILE", &casa)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "{argumentos:?}");
        serde_json::from_slice::<Value>(&fs::read(&settings).unwrap()).unwrap()
    };
    let copias = || {
        fs::read_dir(&pasta)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("settings.json.memoria-")
            })
            .map(|e| e.path())
            .collect::<Vec<_>>()
    };

    let instalado = rodar(&["instalar", "--hooks"]);
    for chave in ["model", "permissions", "statusLine"] {
        assert_eq!(instalado[chave], original[chave], "{chave}");
    }
    let nosso = |hook: &Value| {
        hook["command"]
            .as_str()
            .is_some_and(|c| c.ends_with(" hook") && c.contains("memoria"))
    };
    let contar = |settings: &Value, evento: &str| {
        settings["hooks"][evento]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|g| g["hooks"].as_array().cloned().unwrap_or_default())
            .filter(nosso)
            .count()
    };
    for evento in [
        "SessionStart",
        "UserPromptSubmit",
        "PostToolUse",
        "PreCompact",
        "Stop",
        "SessionEnd",
    ] {
        assert_eq!(contar(&instalado, evento), 1, "{evento}");
    }
    assert_eq!(instalado["hooks"]["Stop"][0], original["hooks"]["Stop"][0]);
    let copia = copias();
    assert_eq!(copia.len(), 1);
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&copia[0]).unwrap()).unwrap(),
        original
    );

    let de_novo = rodar(&["instalar", "--hooks"]);
    assert_eq!(de_novo, instalado, "a segunda instalação não muda nada");
    assert_eq!(copias().len(), 1);

    let desinstalado = rodar(&["desinstalar"]);
    assert_eq!(desinstalado, original);
}
