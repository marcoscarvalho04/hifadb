//! Spec 65-memoria-sentido-no-binario: `memoria mcp`, `memoria hook` e `memoria estado` de verdade, cada teste com um
//! `MEMORIA_DIR` próprio. Os testes que precisam do modelo o acham em `MEMORIA_MODELO` (ou em `~/.memoria/modelo`) e
//! ligam os arquivos ao diretório do teste; sem ele, são pulados com aviso. C7, C13 e C15 ficam nos testes de
//! `src/sentido.rs`, que chamam o modelo direto.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
const OCIOSO_MINUTOS: f64 = 0.2;
const MODELO: &str = "intfloat/multilingual-e5-small";
const REVISAO: &str = "614241f622f53c4eeff9890bdc4f31cfecc418b3";
const ARQUIVOS_DO_MODELO: [&str; 4] = [
    "config.json",
    "model.safetensors",
    "tokenizer.json",
    "modelo.json",
];
/// O índice de busca por palavra lê o registro depois da escrita.
const ESPERA_DOS_INDICES: Duration = Duration::from_secs(15);
/// O índice de vetores alcança o fluxo bem depois: o modelo vetoriza alguns textos por segundo.
const ESPERA_DOS_VETORES: Duration = Duration::from_secs(180);
/// O prazo prometido do hook, de relógio (spec 62).
const PRAZO_DO_HOOK: Duration = Duration::from_secs(2);
/// A busca espera o sentido 2 s e depois responde por palavra; o resto é a folga de uma máquina carregada.
const PRAZO_DA_BUSCA: Duration = Duration::from_secs(4);
/// Um endereço onde nada escuta: com ele como proxy, qualquer ida à rede falharia.
const PROXY_MORTO: &str = "http://127.0.0.1:9";

fn modelo_baixado(teste: &str) -> Option<PathBuf> {
    let pasta = std::env::var_os("MEMORIA_MODELO")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|casa| casa.join(".memoria").join("modelo")))?;
    let marca: Option<Value> = fs::read(pasta.join("modelo.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    if cfg!(feature = "sentido") && marca.is_some_and(|m| m["modelo"] == MODELO) {
        return Some(pasta);
    }
    eprintln!(
        "AVISO: {teste} pulado: precisa da feature `sentido` e do modelo em {} (`memoria modelo baixar`)",
        pasta.display()
    );
    None
}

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
            "memoria-sentido-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&raiz);
        let memoria = raiz.join("memoria");
        let trabalho = raiz.join("trabalho");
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

    /// Um ambiente com os arquivos do modelo ligados a `<dir>/modelo/`, sem copiar meio gigabyte.
    fn com_modelo(nome: &str, pasta: &Path) -> Ambiente {
        let ambiente = Ambiente::novo(nome);
        let destino = ambiente.memoria.join("modelo");
        fs::create_dir_all(&destino).unwrap();
        for arquivo in ARQUIVOS_DO_MODELO {
            if fs::hard_link(pasta.join(arquivo), destino.join(arquivo)).is_err() {
                fs::copy(pasta.join(arquivo), destino.join(arquivo)).unwrap();
            }
        }
        ambiente
    }

    fn comando(&self, subcomando: &str) -> Command {
        let mut comando = Command::new(MEMORIA);
        comando
            .arg(subcomando)
            .env("MEMORIA_DIR", &self.memoria)
            .env_remove("MEMORIA_DESLIGADA")
            .env("GIT_CEILING_DIRECTORIES", &self.raiz)
            // C5: carregar e rodar o modelo não vai à rede; com estes proxies, qualquer ida falharia.
            .env("HTTP_PROXY", PROXY_MORTO)
            .env("HTTPS_PROXY", PROXY_MORTO)
            .env("ALL_PROXY", PROXY_MORTO)
            .current_dir(&self.trabalho);
        comando
    }

    fn mcp(&self) -> Sessao {
        Sessao::nova(self.comando("mcp"))
    }

    /// `memoria servir` como filho do teste, para poder ser parado.
    fn servir(&mut self) {
        let _ = fs::remove_file(self.memoria.join("servidor.json"));
        let filho = self
            .comando("servir")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        self.servidores.push(filho);
        let prazo = Instant::now() + Duration::from_secs(10);
        while !self.memoria.join("servidor.json").exists() {
            assert!(Instant::now() < prazo, "o servidor não anunciou");
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn parar_servidores(&mut self) {
        for filho in &mut self.servidores {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        self.servidores.clear();
        let _ = fs::remove_file(self.memoria.join("servidor.json"));
    }

    /// `memoria estado`, com a saída num arquivo: um filho desligado não segura um pipe do teste.
    fn estado(&self) -> Value {
        let saida = self.raiz.join("estado.json");
        let status = self
            .comando("estado")
            .stdin(Stdio::null())
            .stdout(File::create(&saida).unwrap())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        serde_json::from_str(&fs::read_to_string(&saida).unwrap()).unwrap()
    }

    fn atraso_dos_vetores(&self) -> Option<u64> {
        self.estado()["atraso"]["vetores"].as_u64()
    }

    /// Espera o índice de vetores alcançar o fluxo.
    fn vetores_em_dia(&self) {
        let prazo = Instant::now() + ESPERA_DOS_VETORES;
        while self.atraso_dos_vetores() != Some(0) {
            assert!(
                Instant::now() < prazo,
                "o índice de vetores não alcançou o fluxo: {}",
                self.estado()
            );
            thread::sleep(Duration::from_millis(250));
        }
    }

    /// `memoria hook` com o evento no stdin; devolve o status e o tempo de relógio.
    fn hook(&self, evento: &Value) -> (ExitStatus, Duration) {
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
            .write_all(evento.to_string().as_bytes());
        let status = filho.wait().unwrap();
        (status, inicio.elapsed())
    }

    fn registro(&self) -> PathBuf {
        self.memoria.join("registro")
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        self.parar_servidores();
        thread::sleep(Duration::from_millis(50));
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

struct Sessao {
    filho: Child,
    entrada: ChildStdin,
    saida: BufReader<ChildStdout>,
    proximo_id: u64,
}

impl Sessao {
    fn nova(mut comando: Command) -> Sessao {
        let mut filho = comando
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let entrada = filho.stdin.take().unwrap();
        let saida = BufReader::new(filho.stdout.take().unwrap());
        let mut sessao = Sessao {
            filho,
            entrada,
            saida,
            proximo_id: 0,
        };
        sessao.pedir(
            "initialize",
            json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "teste", "version": "1"}}),
        );
        sessao
    }

    fn pedir(&mut self, metodo: &str, parametros: Value) -> Value {
        self.proximo_id += 1;
        let id = self.proximo_id;
        let pedido = json!({"jsonrpc": "2.0", "id": id, "method": metodo, "params": parametros});
        writeln!(self.entrada, "{pedido}").unwrap();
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

    fn chamar(&mut self, ferramenta: &str, argumentos: Value) -> (String, bool) {
        let resposta = self.pedir(
            "tools/call",
            json!({"name": ferramenta, "arguments": argumentos}),
        );
        let resultado = &resposta["result"];
        (
            resultado["content"][0]["text"]
                .as_str()
                .unwrap()
                .to_string(),
            resultado["isError"].as_bool().unwrap(),
        )
    }

    /// Escreve a página e devolve quanto a escrita levou.
    fn escrever(&mut self, projeto: &str, caminho: &str, titulo: &str, corpo: &str) -> Duration {
        let inicio = Instant::now();
        let (texto, erro) = self.chamar(
            "memoria_escrever_pagina",
            json!({"projeto": projeto, "caminho": caminho, "titulo": titulo, "corpo": corpo, "tipo": "nota"}),
        );
        assert!(!erro, "{texto}");
        inicio.elapsed()
    }

    /// Repete a chamada até `pronto` aceitar o texto.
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

/// C4: sem os arquivos do modelo, o servidor sobe, `memoria_buscar` acha por palavra e `memoria_semelhantes` diz como
/// obter o modelo. C6: nada foi baixado sozinho.
#[test]
fn c4_sem_modelo_busca_por_palavra_e_semelhantes_diz_como_obter() {
    let ambiente = Ambiente::novo("c4");
    let mut s = ambiente.mcp();
    s.escrever(
        "p",
        "decisoes/banco",
        "Banco local",
        "Escolhemos SQLite para o armazenamento local.",
    );
    let achado = s.esperar(
        "memoria_buscar",
        json!({"projeto": "p", "texto": "sqlite"}),
        |t| t.contains("decisoes/banco"),
    );
    assert!(achado.contains("trecho:"), "{achado}");
    let (texto, erro) = s.chamar(
        "memoria_semelhantes",
        json!({"projeto": "p", "texto": "onde guardar dados"}),
    );
    assert!(erro, "{texto}");
    let como_obter = if cfg!(feature = "sentido") {
        "memoria modelo baixar"
    } else {
        "--features sentido"
    };
    assert!(texto.contains(como_obter), "{texto}");
    assert!(
        !ambiente
            .memoria
            .join("modelo")
            .join("model.safetensors")
            .exists()
    );
    assert!(ambiente.estado()["atraso"].get("vetores").is_none());
}

/// C6: `memoria modelo baixar` confere o SHA-256 fixado: um arquivo que não confere é descartado, e a pasta não fica
/// com modelo.
#[test]
fn c6_baixar_descarta_o_que_nao_confere() {
    let ambiente = Ambiente::novo("c6");
    let espelho = ambiente.raiz.join("espelho");
    let revisao = espelho.join(MODELO).join("resolve").join(REVISAO);
    fs::create_dir_all(&revisao).unwrap();
    fs::write(revisao.join("config.json"), "{\"adulterado\": true}").unwrap();
    let caminho = espelho.to_string_lossy().replace('\\', "/");
    let origem = if caminho.starts_with('/') {
        format!("file://{caminho}")
    } else {
        format!("file:///{caminho}")
    };
    let saida = ambiente
        .comando("modelo")
        .arg("baixar")
        .env("MEMORIA_MODELO_ORIGEM", &origem)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let erros = String::from_utf8_lossy(&saida.stderr);
    assert!(!saida.status.success(), "{erros}");
    assert!(erros.contains("SHA-256"), "{erros}");
    let pasta = ambiente.memoria.join("modelo");
    assert!(!pasta.join("config.json").exists());
    assert!(!pasta.join("config.parcial").exists());
    assert!(!pasta.join("modelo.json").exists());
}

/// C8: `memoria_semelhantes` acha a página pelo sentido, sem palavra em comum, só no projeto e em `_global`.
/// C1 e C5: o modelo roda no servidor, sem servidor de vetores e com qualquer ida à rede barrada.
#[test]
fn c8_semelhantes_pelo_sentido_no_projeto_e_em_global() {
    let Some(modelo) = modelo_baixado("c8") else {
        return;
    };
    let ambiente = Ambiente::com_modelo("c8", &modelo);
    let mut s = ambiente.mcp();
    s.escrever(
        "p",
        "decisoes/banco",
        "Armazenamento",
        "Os registros ficam num arquivo SQLite na máquina do usuário.",
    );
    s.escrever(
        "p",
        "notas/cafe",
        "Café",
        "A cafeteira do terceiro andar quebrou de novo.",
    );
    s.escrever(
        "_global",
        "regras/backup",
        "Cópias",
        "Fazer cópia de segurança do banco de dados toda sexta.",
    );
    s.escrever(
        "outro",
        "decisoes/banco",
        "Armazenamento",
        "Os registros ficam num arquivo SQLite na máquina do usuário.",
    );
    ambiente.vetores_em_dia();
    let (texto, erro) = s.chamar(
        "memoria_semelhantes",
        json!({"projeto": "p", "texto": "onde guardamos as informações persistidas?"}),
    );
    assert!(!erro, "{texto}");
    let achadas = caminhos(&texto);
    let posicao = |caminho: &str| achadas.iter().position(|c| c == caminho);
    assert!(posicao("decisoes/banco") < posicao("notas/cafe"), "{texto}");
    assert!(
        posicao("decisoes/banco").is_some() && posicao("regras/backup").is_some(),
        "{texto}"
    );
    assert!(texto.contains("semelhança:"), "{texto}");
    assert!(!texto.contains("projeto=\"outro\""), "{texto}");
    assert!(
        texto
            .split("<memoria ")
            .filter(|p| !p.is_empty())
            .all(|p| p.starts_with("projeto=\"p\"") || p.starts_with("projeto=\"_global\"")),
        "{texto}"
    );
    let (todos, _) = s.chamar(
        "memoria_semelhantes",
        json!({"global": true, "texto": "onde guardamos as informações persistidas?"}),
    );
    assert!(todos.contains("projeto=\"outro\""), "{todos}");
}

/// C9: com o modelo, `memoria_buscar` junta o que as palavras acham e o que o sentido acha numa lista só.
#[test]
fn c9_buscar_junta_palavra_e_sentido() {
    let Some(modelo) = modelo_baixado("c9") else {
        return;
    };
    let ambiente = Ambiente::com_modelo("c9", &modelo);
    let mut s = ambiente.mcp();
    s.escrever(
        "p",
        "notas/timeout",
        "Timeout",
        "O timeout do cliente HTTP subiu para dez segundos.",
    );
    s.escrever(
        "p",
        "armadilhas/rede",
        "Rede lenta",
        "Quando a conexão demora a responder, as requisições expiram antes da hora.",
    );
    s.escrever(
        "p",
        "notas/cafe",
        "Café",
        "A cafeteira do terceiro andar quebrou de novo.",
    );
    ambiente.vetores_em_dia();
    let (texto, erro) = s.chamar(
        "memoria_buscar",
        json!({"projeto": "p", "texto": "timeout", "maximo": 2}),
    );
    assert!(!erro, "{texto}");
    let achadas = caminhos(&texto);
    // Por palavra só a primeira tem "timeout"; a segunda chega pelo sentido, e a do café fica de fora do máximo.
    assert_eq!(achadas, ["notas/timeout", "armadilhas/rede"], "{texto}");
}

/// C10: o índice grava o modelo e as relações; aberto com outro modelo gravado, ele é refeito com o do servidor.
/// C11: só o título e o corpo das páginas ganham vetor, nunca as observações.
#[test]
fn c10_c11_indexacao_gravada_e_so_paginas() {
    let Some(modelo) = modelo_baixado("c10") else {
        return;
    };
    let mut ambiente = Ambiente::com_modelo("c10", &modelo);
    ambiente.servir();
    let sessao = "c10c11";
    for evento in [
        json!({"session_id": sessao, "cwd": ambiente.trabalho, "hook_event_name": "SessionStart", "source": "startup"}),
        json!({"session_id": sessao, "cwd": ambiente.trabalho, "hook_event_name": "UserPromptSubmit",
               "prompt": "investiga o timeout do cliente"}),
        json!({"session_id": sessao, "cwd": ambiente.trabalho, "hook_event_name": "PostToolUse", "tool_name": "Bash",
               "tool_input": {"command": "cargo test", "description": "Roda os testes"},
               "tool_response": {"stdout": "ok", "stderr": "", "interrupted": false}, "tool_use_id": "t1"}),
    ] {
        assert!(ambiente.hook(&evento).0.success());
    }
    let mut s = ambiente.mcp();
    s.escrever(
        "p",
        "notas/timeout",
        "Timeout",
        "O timeout do cliente HTTP subiu para dez segundos.",
    );
    ambiente.vetores_em_dia();
    let indexacao_gravada = ambiente.registro().join("vetores").join("indexacao.json");
    let indexacao: Value = serde_json::from_slice(&fs::read(&indexacao_gravada).unwrap()).unwrap();
    assert_eq!(
        indexacao,
        json!({"modelo": MODELO, "relacoes": ["corpo", "titulo"]})
    );
    let linhas =
        fs::read_to_string(ambiente.registro().join("vetores").join("vetores.jsonl")).unwrap();
    assert!(!linhas.is_empty());
    for linha in linhas.lines() {
        let linha: Value = serde_json::from_str(linha).unwrap();
        assert!(
            linha["entidade"].as_str().unwrap().starts_with("pagina:"),
            "{linha}"
        );
        assert!(
            ["titulo", "corpo"].contains(&linha["relacao"].as_str().unwrap()),
            "{linha}"
        );
    }

    drop(s);
    ambiente.parar_servidores();
    fs::write(
        &indexacao_gravada,
        json!({"modelo": "outro/modelo", "relacoes": null}).to_string(),
    )
    .unwrap();
    ambiente.servir();
    ambiente.vetores_em_dia();
    let refeita: Value = serde_json::from_slice(&fs::read(&indexacao_gravada).unwrap()).unwrap();
    assert_eq!(refeita["modelo"], MODELO);
    let mut s = ambiente.mcp();
    let (texto, erro) = s.chamar(
        "memoria_semelhantes",
        json!({"projeto": "p", "texto": "requisição expirando"}),
    );
    assert!(
        !erro && caminhos(&texto).contains(&"notas/timeout".to_string()),
        "{texto}"
    );
}

/// C12: com o índice sendo construído, `memoria_buscar` e os hooks respondem nos prazos deles. C14: a escrita não
/// espera a vetorização, a busca por palavra acha a página na hora, e a por sentido quando `atraso.vetores` chega a 0.
#[test]
fn c12_c14_buscar_e_hooks_no_prazo_com_o_indice_atrasado() {
    let Some(modelo) = modelo_baixado("c12") else {
        return;
    };
    let ambiente = Ambiente::com_modelo("c12", &modelo);
    let mut s = ambiente.mcp();
    // A primeira chamada sobe o servidor; a subida não é da escrita.
    s.chamar("memoria_recentes", json!({"projeto": "p"}));
    let paragrafo = "A migração do banco precisa rodar antes de reiniciar os processos que atendem a web, senão as \
                     consultas novas encontram colunas que ainda não existem e falham com erro de esquema. ";
    let mut escritas = Vec::new();
    for i in 0..40 {
        escritas.push(s.escrever(
            "p",
            &format!("procedimentos/implantacao-{i}"),
            &format!("Implantação {i}"),
            &paragrafo.repeat(6),
        ));
    }
    s.escrever(
        "p",
        "notas/ultima",
        "Zebra",
        "A zebra listrada do zoológico ganhou um filhote.",
    );
    let atraso = ambiente.atraso_dos_vetores().unwrap();
    assert!(
        atraso > 0,
        "o índice já tinha alcançado o fluxo: o teste não mede nada"
    );
    let mais_lenta = escritas.iter().max().unwrap();
    assert!(
        *mais_lenta < Duration::from_secs(2),
        "uma escrita esperou {mais_lenta:?}"
    );

    // O índice de palavras também lê o registro depois da escrita, mas em milissegundos: a busca repete até achar, e
    // cada chamada tem de caber no prazo.
    let prazo = Instant::now() + ESPERA_DOS_INDICES;
    loop {
        let inicio = Instant::now();
        let (texto, erro) = s.chamar("memoria_buscar", json!({"projeto": "p", "texto": "zebra"}));
        let tempo_da_busca = inicio.elapsed();
        assert!(!erro, "{texto}");
        assert!(
            tempo_da_busca < PRAZO_DA_BUSCA,
            "a busca levou {tempo_da_busca:?}"
        );
        if caminhos(&texto).contains(&"notas/ultima".to_string()) {
            break;
        }
        assert!(
            Instant::now() < prazo,
            "a busca por palavra não achou: {texto}"
        );
        thread::sleep(Duration::from_millis(100));
    }
    let evento = json!({"session_id": "c12", "cwd": ambiente.trabalho, "hook_event_name": "UserPromptSubmit",
                        "prompt": "como está a implantação?"});
    let (status, tempo_do_hook) = ambiente.hook(&evento);
    assert!(status.success());
    assert!(
        tempo_do_hook < PRAZO_DO_HOOK,
        "o hook levou {tempo_do_hook:?}"
    );
    assert!(
        ambiente.atraso_dos_vetores().unwrap() > 0,
        "o índice terminou antes das medidas: elas não valem"
    );

    ambiente.vetores_em_dia();
    let (texto, erro) = s.chamar(
        "memoria_semelhantes",
        json!({"projeto": "p", "texto": "animal listrado com cria"}),
    );
    assert!(!erro, "{texto}");
    assert_eq!(
        caminhos(&texto).first().map(String::as_str),
        Some("notas/ultima"),
        "{texto}"
    );
}
