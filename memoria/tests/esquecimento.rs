//! Spec 64-memoria-esquecimento: `memoria servir`, `memoria mcp`, `memoria hook`, `memoria varrer`, `memoria esquecer`
//! e `memoria estado` de verdade, cada teste com um `MEMORIA_DIR` próprio. O tempo do mundo é controlado pelos dias da
//! varredura na configuração, em frações de dia, e pelos prazos dados às páginas.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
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
const ESPERA: Duration = Duration::from_secs(15);

/// Segundos como fração de dia, para os dias da varredura na configuração.
fn dias(segundos: f64) -> f64 {
    segundos / 86_400.0
}

struct Ambiente {
    raiz: PathBuf,
    memoria: PathBuf,
    trabalho: PathBuf,
    servidor: Option<Child>,
    endereco: String,
    token: String,
}

impl Ambiente {
    fn novo(nome: &str, configuracao: Value) -> Ambiente {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!(
            "memoria-esquecimento-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&raiz);
        let memoria = raiz.join("memoria");
        let trabalho = raiz.join(PROJETO);
        fs::create_dir_all(&memoria).unwrap();
        fs::create_dir_all(&trabalho).unwrap();
        let mut configuracao = configuracao;
        configuracao["ocioso_minutos"] = json!(OCIOSO_MINUTOS);
        fs::write(memoria.join("configuracao.json"), configuracao.to_string()).unwrap();
        let mut ambiente = Ambiente {
            raiz,
            memoria,
            trabalho,
            servidor: None,
            endereco: String::new(),
            token: String::new(),
        };
        ambiente.servir();
        ambiente
    }

    fn comando(&self, subcomando: &str) -> Command {
        let mut comando = Command::new(MEMORIA);
        comando
            .arg(subcomando)
            .env("MEMORIA_DIR", &self.memoria)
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

    /// Um subcomando que imprime JSON no stdout.
    fn executar(&self, argumentos: &[&str]) -> Value {
        let saida = self
            .comando(argumentos[0])
            .args(&argumentos[1..])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            saida.status.success(),
            "{argumentos:?}: {}",
            String::from_utf8_lossy(&saida.stderr)
        );
        serde_json::from_slice(&saida.stdout).unwrap()
    }

    /// `memoria hook` com a entrada no stdin; devolve o stdout.
    fn hook(&self, entrada: Value) -> String {
        let mut entrada = entrada;
        entrada["cwd"] = json!(self.trabalho);
        entrada["transcript_path"] = json!("/x/t.jsonl");
        let mut filho = self
            .comando("hook")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let _ = filho
            .stdin
            .take()
            .unwrap()
            .write_all(entrada.to_string().as_bytes());
        let saida = filho.wait_with_output().unwrap();
        assert!(saida.status.success());
        String::from_utf8(saida.stdout).unwrap()
    }

    fn prompt(&self, sessao: &str, texto: &str) {
        self.hook(
            json!({"session_id": sessao, "hook_event_name": "UserPromptSubmit", "prompt": texto}),
        );
    }

    /// O briefing que o `SessionStart` de uma sessão nova escreve.
    fn briefing(&self, sessao: &str) -> String {
        let saida = self.hook(
            json!({"session_id": sessao, "hook_event_name": "SessionStart", "source": "startup"}),
        );
        let json: Value = serde_json::from_str(saida.trim())
            .unwrap_or_else(|e| panic!("o stdout não é JSON ({e}): {saida}"));
        json["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .to_string()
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

    fn escrever(&self, acontecimentos: Vec<Value>) {
        let (status, corpo) = self.pedir("POST", "/lote", Some(Value::Array(acontecimentos)));
        assert_eq!(status, 200, "{corpo}");
        for decisao in corpo.as_array().unwrap() {
            assert_eq!(decisao["aceita"], json!(true), "{decisao}");
        }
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

    fn arquivada(&self, caminho: &str) -> bool {
        self.ler(&format!("pagina:{PROJETO}/{caminho}"), "arquivada")["v"] == json!(true)
    }

    fn atravessar(&self, origem: &str, tipos: &[&str]) -> Value {
        let (status, corpo) = self.pedir(
            "POST",
            "/atravessar",
            Some(json!({
                "origem": origem, "proposito": "lembrar", "saltos": 1, "tipos": tipos, "detalhe": true,
                "acontecimentos": 100_000, "entidades": 100_000, "tempo_ms": 10_000,
            })),
        );
        assert_eq!(status, 200, "{corpo}");
        corpo
    }

    /// Espera o índice de vizinhança ter `quantos` acontecimentos dos tipos ligados à origem.
    fn esperar_indice(&self, origem: &str, tipos: &[&str], quantos: usize) {
        esperar(&format!("{quantos} {tipos:?} em {origem}"), || {
            self.atravessar(origem, tipos)["acontecimentos"]
                .as_array()
                .map_or(0, Vec::len)
                >= quantos
        });
    }

    /// As referências ao cofre das observações da sessão.
    fn referencias(&self, sessao: &str) -> Vec<String> {
        let corpo = self.atravessar(&format!("sessao:{sessao}"), &["observacao_registrada"]);
        corpo["detalhe"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["dados"]["conteudo"]["v"].as_str().map(str::to_string))
            .collect()
    }

    fn cofre(&self, referencia: &str) -> (u16, Value) {
        self.pedir(
            "GET",
            &format!(
                "/cofre?referencia={}&proposito=lembrar",
                codificar(referencia, false)
            ),
            None,
        )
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

    fn escrever(&mut self, caminho: &str, tipo: &str, corpo: &str) {
        self.chamar(
            "memoria_escrever_pagina",
            json!({"caminho": caminho, "titulo": format!("Título de {caminho}"), "corpo": corpo, "tipo": tipo}),
        );
    }

    fn buscar(&mut self, texto: &str) -> String {
        self.chamar("memoria_buscar", json!({"texto": texto}))
    }

    fn recentes(&mut self) -> String {
        self.chamar("memoria_recentes", json!({"maximo": 50}))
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
        thread::sleep(Duration::from_millis(50));
    }
}

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Todo arquivo sob `raiz` que contém os bytes de `texto`.
fn arquivos_com(raiz: &Path, texto: &str) -> Vec<PathBuf> {
    let mut achados = Vec::new();
    let Ok(entradas) = fs::read_dir(raiz) else {
        return achados;
    };
    for caminho in entradas.filter_map(|e| e.ok().map(|e| e.path())) {
        if caminho.is_dir() {
            achados.extend(arquivos_com(&caminho, texto));
        } else if let Ok(bytes) = fs::read(&caminho)
            && bytes
                .windows(texto.len())
                .any(|janela| janela == texto.as_bytes())
        {
            achados.push(caminho);
        }
    }
    achados
}

/// C1: cada `memoria_ler_pagina` soma 1 aos acessos e registra o instante do acesso; as buscas não contam.
#[test]
fn c1_leitura_conta_acesso() {
    let a = Ambiente::novo("c1", json!({}));
    let mut mcp = a.mcp();
    mcp.escrever("notas/lida", "nota", "uma nota para ler");
    let pagina = format!("pagina:{PROJETO}/notas/lida");
    assert!(a.ler(&pagina, "acessos").is_null());
    let antes = agora();
    mcp.chamar("memoria_ler_pagina", json!({"caminho": "notas/lida"}));
    mcp.chamar("memoria_ler_pagina", json!({"caminho": "notas/lida"}));
    let depois = agora();
    esperar("dois acessos", || {
        a.ler(&pagina, "acessos")["q"] == json!(2)
    });
    let acessado_em = a.ler(&pagina, "acessado_em")["v"].as_i64().unwrap();
    assert!((antes..=depois).contains(&acessado_em), "{acessado_em}");
    // Buscar não é acesso.
    mcp.buscar("nota");
    mcp.chamar("memoria_recentes", json!({}));
    mcp.chamar("memoria_ler_pagina", json!({"caminho": "notas/lida"}));
    esperar("três acessos", || {
        a.ler(&pagina, "acessos")["q"] == json!(3)
    });
    thread::sleep(Duration::from_millis(1_500));
    assert_eq!(a.ler(&pagina, "acessos")["q"], json!(3));
}

/// C2: a página com `expira` no passado sai de `memoria_buscar`, `memoria_recentes` e do briefing; e o próprio
/// registro a arquiva pelo prazo (`ao_vencer` igual a `pagina_arquivada`).
#[test]
fn c2_expirada_fora_das_respostas() {
    let a = Ambiente::novo("c2", json!({}));
    let mut mcp = a.mcp();
    let texto = mcp.chamar(
        "memoria_escrever_pagina",
        json!({"caminho": "regras/vence", "titulo": "Regra que vence", "corpo": "palavraquevence",
               "tipo": "regra", "expira_segundos": 2}),
    );
    assert!(texto.contains("expira em:"), "{texto}");
    mcp.escrever("regras/fica", "regra", "palavraquefica");
    a.esperar_indice(&format!("projeto:{PROJETO}"), &["pagina_escrita"], 2);
    assert!(mcp.buscar("palavraquevence").contains("regras/vence"));
    assert!(mcp.recentes().contains("regras/vence"));
    assert!(a.briefing("s-antes").contains("palavraquevence"));

    thread::sleep(Duration::from_millis(2_200));
    let busca = mcp.buscar("palavraquevence");
    assert!(!busca.contains("regras/vence"), "{busca}");
    let recentes = mcp.recentes();
    assert!(!recentes.contains("regras/vence"), "{recentes}");
    assert!(recentes.contains("regras/fica"), "{recentes}");
    esperar("o arquivamento pelo prazo", || a.arquivada("regras/vence"));
    a.esperar_indice(
        &format!("projeto:{PROJETO}"),
        &["pagina_com_prazo", "pagina_arquivada"],
        2,
    );
    let briefing = a.briefing("s-depois");
    assert!(!briefing.contains("palavraquevence"), "{briefing}");
    assert!(briefing.contains("palavraquefica"), "{briefing}");
    assert!(!a.arquivada("regras/fica"));
}

/// C3, C4 e C5: `memoria varrer` arquiva a sessão e a nota sem acesso há mais que os dias configurados, cada tipo com
/// os seus; nunca regra, decisão, procedimento, armadilha nem página fixada; e não a nota velha acessada há pouco.
#[test]
fn c3_c4_c5_varredura() {
    let a = Ambiente::novo(
        "c3",
        json!({"sessao_dias_sem_acesso": dias(2.0), "nota_dias_sem_acesso": dias(5.0)}),
    );
    let mut mcp = a.mcp();
    mcp.escrever("sessoes/velha", "sessao", "sessão que esfria");
    mcp.escrever("notas/fria", "nota", "nota que esfria");
    mcp.escrever("notas/lida", "nota", "nota velha mas lida");
    for tipo in ["regra", "decisao", "procedimento", "armadilha"] {
        mcp.escrever(&format!("{tipo}s/x"), tipo, "nunca esfria");
    }
    mcp.escrever("notas/fixada", "nota", "nota fixada");
    mcp.escrever("sessoes/fixada", "sessao", "sessão fixada");
    let fixar = |caminho: &str| {
        json!({
            "tipo": "pagina_fixada",
            "papeis": {"pagina": format!("pagina:{PROJETO}/{caminho}"), "projeto": format!("projeto:{PROJETO}")},
            "dados": {"fixada": {"t": "booleano", "v": true}},
            "autor": "memoria",
            "proposito": "lembrar",
        })
    };
    a.escrever(vec![fixar("notas/fixada"), fixar("sessoes/fixada")]);
    let escrita = Instant::now();
    a.esperar_indice(&format!("projeto:{PROJETO}"), &["pagina_escrita"], 9);

    // Passados os 2 s da sessão e não os 5 da nota.
    thread::sleep(Duration::from_millis(2_500).saturating_sub(escrita.elapsed()));
    let varrida = a.executar(&["varrer"]);
    assert_eq!(varrida["arquivadas"], 1, "{varrida}");
    assert!(a.arquivada("sessoes/velha"));
    assert!(!a.arquivada("notas/fria"));

    // Passados os 5 s da nota: a lida agora fica, a fria vai.
    thread::sleep(Duration::from_millis(5_500).saturating_sub(escrita.elapsed()));
    mcp.chamar("memoria_ler_pagina", json!({"caminho": "notas/lida"}));
    esperar("o acesso à nota lida", || {
        a.ler(&format!("pagina:{PROJETO}/notas/lida"), "acessos")["q"] == json!(1)
    });
    let varrida = a.executar(&["varrer"]);
    assert_eq!(varrida["arquivadas"], 1, "{varrida}");
    assert!(a.arquivada("notas/fria"));
    // C5
    assert!(!a.arquivada("notas/lida"));
    // C4
    for caminho in [
        "regras/x",
        "decisaos/x",
        "procedimentos/x",
        "armadilhas/x",
        "notas/fixada",
        "sessoes/fixada",
    ] {
        assert!(!a.arquivada(caminho), "{caminho}");
    }
}

/// C6, C7 e C8: a página arquivada sai de `memoria_buscar`, `memoria_recentes` e do briefing; `memoria_ler_pagina`
/// pelo caminho ainda a devolve, marcada; `memoria_restaurar` a devolve às respostas.
#[test]
fn c6_c7_c8_arquivada_e_restaurada() {
    let a = Ambiente::novo(
        "c6",
        json!({"sessao_dias_sem_acesso": dias(2.0), "nota_dias_sem_acesso": dias(2.0)}),
    );
    a.hook(
        json!({"session_id": "s-velha", "hook_event_name": "SessionStart", "source": "startup"}),
    );
    a.prompt("s-velha", "o que a sessão velha fez");
    a.hook(json!({"session_id": "s-velha", "hook_event_name": "SessionEnd"}));
    let mut mcp = a.mcp();
    mcp.escrever("notas/fria", "nota", "palavrafria");
    let escrita = Instant::now();
    a.esperar_indice(&format!("projeto:{PROJETO}"), &["pagina_escrita"], 2);
    assert!(a.briefing("s-antes").contains("Sessão s-velha"));
    assert!(mcp.buscar("palavrafria").contains("notas/fria"));
    assert!(mcp.recentes().contains("notas/fria"));

    thread::sleep(Duration::from_millis(2_500).saturating_sub(escrita.elapsed()));
    let varrida = a.executar(&["varrer"]);
    assert_eq!(varrida["arquivadas"], 2, "{varrida}");
    a.esperar_indice(&format!("projeto:{PROJETO}"), &["pagina_arquivada"], 2);
    // C6
    let briefing = a.briefing("s-depois");
    assert!(!briefing.contains("Sessão s-velha"), "{briefing}");
    let busca = mcp.buscar("palavrafria");
    assert!(!busca.contains("notas/fria"), "{busca}");
    let recentes = mcp.recentes();
    assert!(
        !recentes.contains("notas/fria") && !recentes.contains("sessoes/s-velha"),
        "{recentes}"
    );
    // C7
    let lida = mcp.chamar("memoria_ler_pagina", json!({"caminho": "notas/fria"}));
    assert!(lida.contains("palavrafria"), "{lida}");
    assert!(lida.contains("arquivada: sim"), "{lida}");
    // C8
    let restaurada = mcp.chamar("memoria_restaurar", json!({"caminho": "notas/fria"}));
    assert!(restaurada.contains("restaurada"), "{restaurada}");
    assert!(!a.arquivada("notas/fria"));
    assert!(mcp.buscar("palavrafria").contains("notas/fria"));
    assert!(mcp.recentes().contains("notas/fria"));
    let lida = mcp.chamar("memoria_ler_pagina", json!({"caminho": "notas/fria"}));
    assert!(!lida.contains("arquivada: sim"), "{lida}");
    // O arquivamento e a restauração ficam no registro: nada se apagou.
    let pagina = format!("pagina:{PROJETO}/notas/fria");
    esperar("o histórico da página", || {
        a.atravessar(&pagina, &["pagina_arquivada", "pagina_restaurada"])["acontecimentos"]
            .as_array()
            .is_some_and(|l| l.len() == 2)
    });
}

/// C9 e C11: depois de `memoria esquecer --sessao`, nenhuma leitura devolve o conteúdo das observações da sessão, a
/// resposta diz quantas foram, e o texto delas não aparece em claro em nenhum arquivo do diretório. Uma sessão foi
/// encerrada pelo `SessionEnd` e a outra fechada como interrompida: as duas já têm a página `sessoes/<id>` com o
/// primeiro e o último prompt.
#[test]
fn c9_c11_esquecer_sessao() {
    let a = Ambiente::novo("c9", json!({}));
    let projeto = format!("projeto:{PROJETO}");
    let inicio = |sessao: &str| {
        a.hook(
            json!({"session_id": sessao, "hook_event_name": "SessionStart", "source": "startup"}),
        );
    };
    let fim = |sessao: &str| {
        a.hook(json!({"session_id": sessao, "hook_event_name": "SessionEnd", "reason": "exit"}));
    };
    let comando = |sessao: &str, texto: &str| {
        a.hook(json!({
            "session_id": sessao, "hook_event_name": "PostToolUse", "tool_name": "Bash",
            "tool_input": {"command": format!("echo {texto}")}, "tool_response": {"stdout": ""},
        }));
    };
    // s-interrompida fica aberta sem `SessionEnd`: o `SessionStart` de s-encerrada a fecha como interrompida.
    inicio("s-interrompida");
    a.prompt("s-interrompida", "MARCA-INTERROMPIDA-UM primeiro prompt");
    comando("s-interrompida", "MARCA-INTERROMPIDA-TRES");
    a.prompt("s-interrompida", "MARCA-INTERROMPIDA-DOIS último prompt");
    a.esperar_indice(&projeto, &["sessao_iniciada"], 1);
    inicio("s-encerrada");
    a.prompt("s-encerrada", "MARCA-ENCERRADA-UM primeiro prompt");
    comando("s-encerrada", "MARCA-ENCERRADA-TRES");
    a.prompt("s-encerrada", "MARCA-ENCERRADA-DOIS último prompt");
    fim("s-encerrada");
    a.esperar_indice(&projeto, &["sessao_iniciada"], 2);
    inicio("s-fica");
    a.prompt("s-fica", "MARCA-QUE-FICA prompt de outra sessão");
    fim("s-fica");
    for (sessao, observacoes) in [("s-interrompida", 3), ("s-encerrada", 3), ("s-fica", 1)] {
        a.esperar_indice(
            &format!("sessao:{sessao}"),
            &["observacao_registrada"],
            observacoes,
        );
    }
    assert_eq!(
        a.ler("sessao:s-interrompida", "estado_da_sessao")["v"],
        "interrompida"
    );
    assert_eq!(
        a.ler("sessao:s-encerrada", "estado_da_sessao")["v"],
        "encerrada"
    );
    let esquecidas = ["s-interrompida", "s-encerrada"];
    let marcas = |sessao: &str| {
        let nome = sessao.trim_start_matches("s-").to_uppercase();
        ["UM", "DOIS", "TRES"].map(|n| format!("MARCA-{nome}-{n}"))
    };
    let mut mcp = a.mcp();
    let mut referencias = Vec::new();
    for sessao in esquecidas {
        let observacoes = a.referencias(sessao);
        assert_eq!(observacoes.len(), 3);
        let trechos = a.ler(&format!("sessao:{sessao}"), "trechos_de_prompt")["v"]
            .as_str()
            .unwrap()
            .to_string();
        for referencia in observacoes.iter().chain([&trechos]) {
            assert_eq!(a.cofre(referencia).0, 200);
        }
        referencias.extend(observacoes);
        referencias.push(trechos);
        // A leitura da página junta ao corpo os trechos decifrados do cofre.
        let pagina = ler_pagina(&mut mcp, sessao);
        let [um, dois, _] = marcas(sessao);
        assert!(pagina.contains("- prompts: 2"), "{pagina}");
        assert!(pagina.contains(&um) && pagina.contains(&dois), "{pagina}");
        assert!(!arquivos_com(&a.memoria, &um).is_empty());
    }

    for sessao in esquecidas {
        let resposta = a.executar(&["esquecer", "--sessao", sessao]);
        assert_eq!(resposta["observacoes"], 3, "{resposta}");
        assert_eq!(resposta["sessao"], sessao);
        assert_eq!(a.ler(&format!("sessao:{sessao}"), "esquecida")["v"], true);
    }
    // C9: o cofre não devolve mais o conteúdo de nenhuma delas, nem os trechos da página.
    for referencia in &referencias {
        let (status, corpo) = a.cofre(referencia);
        assert_eq!(status, 410, "{corpo}");
        assert!(corpo.get("texto").is_none(), "{corpo}");
    }
    for sessao in esquecidas {
        let pagina = ler_pagina(&mut mcp, sessao);
        assert!(pagina.contains("- prompts: 2"), "{pagina}");
        for marca in marcas(sessao) {
            assert!(!pagina.contains(&marca), "{marca} em:\n{pagina}");
            // A resposta sem achado repete o texto buscado entre aspas; fora dele, a marca não pode aparecer.
            let busca = mcp.buscar(&marca).replace(&format!("\"{marca}\""), "");
            assert!(!busca.contains(&marca), "{busca}");
        }
    }
    // A outra sessão não foi tocada.
    let outra = a.referencias("s-fica");
    assert_eq!(a.cofre(&outra[0]).0, 200);
    assert!(ler_pagina(&mut mcp, "s-fica").contains("MARCA-QUE-FICA"));
    // C11: os bytes não estão em claro em arquivo nenhum; os da outra sessão estão.
    for marca in esquecidas.iter().flat_map(|s| marcas(s)) {
        let achados = arquivos_com(&a.memoria, &marca);
        assert!(achados.is_empty(), "{marca} em {achados:?}");
    }
    assert!(!arquivos_com(&a.memoria, "MARCA-QUE-FICA").is_empty());
}

fn ler_pagina(mcp: &mut Mcp, sessao: &str) -> String {
    mcp.chamar(
        "memoria_ler_pagina",
        json!({"caminho": format!("sessoes/{sessao}")}),
    )
}

/// C10 e C13: `memoria esquecer --projeto` esquece todas as sessões do projeto e arquiva as páginas dele, e não as de
/// outro; `memoria estado` mostra quantas páginas estão arquivadas e quantas sessões foram esquecidas.
#[test]
fn c10_c13_esquecer_projeto_e_estado() {
    let a = Ambiente::novo("c10", json!({}));
    for sessao in ["s-a", "s-b"] {
        a.hook(
            json!({"session_id": sessao, "hook_event_name": "SessionStart", "source": "startup"}),
        );
        a.prompt(sessao, &format!("MARCA-DO-PROJETO {sessao}"));
    }
    let mut mcp = a.mcp();
    mcp.escrever("notas/n", "nota", "nota do projeto");
    mcp.escrever("regras/r", "regra", "regra do projeto");
    mcp.chamar(
        "memoria_escrever_pagina",
        json!({"caminho": "notas/alheia", "titulo": "Alheia", "corpo": "de outro projeto", "tipo": "nota",
               "projeto": "outro"}),
    );
    a.esperar_indice(&format!("projeto:{PROJETO}"), &["sessao_iniciada"], 2);
    // O `SessionStart` de s-b fechou s-a como interrompida: a página sessoes/s-a também é do projeto.
    a.esperar_indice(&format!("projeto:{PROJETO}"), &["pagina_escrita"], 3);
    a.esperar_indice("sessao:s-b", &["observacao_registrada"], 1);
    let referencias: Vec<String> = ["s-a", "s-b"]
        .iter()
        .flat_map(|s| a.referencias(s))
        .collect();
    assert_eq!(referencias.len(), 2);
    let estado = a.executar(&["estado"]);
    assert_eq!(estado["paginas_arquivadas"], 0, "{estado}");
    assert_eq!(estado["sessoes_esquecidas"], 0, "{estado}");

    let resposta = a.executar(&["esquecer", "--projeto", PROJETO]);
    assert_eq!(resposta["sessoes"], 2, "{resposta}");
    assert_eq!(resposta["observacoes"], 2, "{resposta}");
    assert_eq!(resposta["paginas_arquivadas"], 3, "{resposta}");
    for referencia in &referencias {
        assert_eq!(a.cofre(referencia).0, 410);
    }
    assert!(a.arquivada("notas/n"));
    assert!(a.arquivada("regras/r"));
    assert!(a.arquivada("sessoes/s-a"));
    assert!(a.ler("pagina:outro/notas/alheia", "arquivada").is_null());
    for sessao in ["s-a", "s-b"] {
        assert_eq!(a.ler(&format!("sessao:{sessao}"), "esquecida")["v"], true);
    }
    // s-a foi fechada como interrompida e s-b não: o prompt de nenhuma das duas fica em claro.
    for sessao in ["s-a", "s-b"] {
        let marca = format!("MARCA-DO-PROJETO {sessao}");
        assert!(arquivos_com(&a.memoria, &marca).is_empty(), "{marca}");
    }
    // C13
    let estado = a.executar(&["estado"]);
    assert_eq!(estado["paginas_arquivadas"], 3, "{estado}");
    assert_eq!(estado["sessoes_esquecidas"], 2, "{estado}");
}

/// C12: a varredura roda ao subir o servidor.
#[test]
fn c12_varredura_ao_subir() {
    let mut a = Ambiente::novo("c12", json!({"nota_dias_sem_acesso": dias(1.0)}));
    a.escrever(vec![json!({
        "tipo": "pagina_escrita",
        "papeis": {"pagina": format!("pagina:{PROJETO}/notas/velha"), "projeto": format!("projeto:{PROJETO}")},
        "dados": {
            "projeto": {"t": "referencia", "v": format!("projeto:{PROJETO}")},
            "caminho": {"t": "texto", "v": "notas/velha"},
            "titulo": {"t": "texto", "v": "Velha"},
            "corpo": {"t": "texto", "v": "nota que esfria com o servidor fora"},
            "tipo": {"t": "texto", "v": "nota"},
            "agente": {"t": "texto", "v": "teste"},
        },
        "autor": "memoria",
        "proposito": "lembrar",
    })]);
    a.esperar_indice(&format!("projeto:{PROJETO}"), &["pagina_escrita"], 1);
    a.parar();
    thread::sleep(Duration::from_millis(1_500));
    a.servir();
    esperar("a varredura da subida", || a.arquivada("notas/velha"));
}
