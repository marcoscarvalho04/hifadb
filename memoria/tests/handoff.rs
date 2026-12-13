//! Spec 63-memoria-briefing-e-handoff, critérios dos handoffs: `memoria mcp` de verdade como processo filho, cada
//! teste com um `MEMORIA_DIR` próprio. O estado que o núcleo guarda é conferido direto pela porta.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use porta::http::{self, codificar};
use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
const PROJETO: &str = "trabalho";
const OCIOSO_MINUTOS: f64 = 0.1;
/// O índice de vizinhança lê o registro depois da escrita: a lista espera por ele até aqui.
const ESPERA_DOS_INDICES: Duration = Duration::from_secs(15);

struct Sessao {
    raiz: PathBuf,
    memoria: PathBuf,
    filho: Child,
    entrada: ChildStdin,
    saida: BufReader<ChildStdout>,
    proximo_id: u64,
}

impl Sessao {
    fn nova(nome: &str) -> Sessao {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!(
            "memoria-handoff-{nome}-{}-{}",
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
        let mut filho = Command::new(MEMORIA)
            .arg("mcp")
            .env("MEMORIA_DIR", &memoria)
            .env("GIT_CEILING_DIRECTORIES", &raiz)
            .current_dir(&trabalho)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let entrada = filho.stdin.take().unwrap();
        let saida = BufReader::new(filho.stdout.take().unwrap());
        let mut sessao = Sessao {
            raiz,
            memoria,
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

    /// Abre um handoff e devolve o id que a ferramenta deu.
    fn abrir(&mut self, argumentos: Value) -> String {
        let (texto, erro) = self.chamar("memoria_handoff_abrir", argumentos);
        assert!(!erro, "{texto}");
        texto
            .lines()
            .find_map(|l| l.strip_prefix("handoff aberto: "))
            .unwrap_or_else(|| panic!("sem id: {texto}"))
            .to_string()
    }

    fn listar(&mut self) -> String {
        let (texto, erro) = self.chamar("memoria_handoff_listar", json!({}));
        assert!(!erro, "{texto}");
        texto
    }

    /// Lista até `pronto` aceitar: o índice de vizinhança chega depois da escrita.
    fn listar_ate(&mut self, pronto: impl Fn(&str) -> bool) -> String {
        let prazo = Instant::now() + ESPERA_DOS_INDICES;
        loop {
            let texto = self.listar();
            if pronto(&texto) {
                return texto;
            }
            assert!(Instant::now() < prazo, "não chegou a tempo: {texto}");
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// O valor vigente de uma relação, lido direto na porta do servidor que o `mcp` subiu.
    fn ler(&self, entidade: &str, relacao: &str) -> Value {
        let anuncio: Value =
            serde_json::from_slice(&fs::read(self.memoria.join("servidor.json")).unwrap()).unwrap();
        let token = fs::read_to_string(self.memoria.join("token")).unwrap();
        let (status, corpo) = http::Cliente::novo()
            .chamar(
                anuncio["endereco"].as_str().unwrap(),
                "GET",
                &format!(
                    "/ler?entidade={}&relacao={relacao}&proposito=lembrar",
                    codificar(entidade, false)
                ),
                token.trim(),
                None,
                Duration::from_secs(10),
            )
            .unwrap();
        assert_eq!(status, 200, "{corpo}");
        corpo["valor"].clone()
    }
}

impl Drop for Sessao {
    fn drop(&mut self) {
        let _ = self.filho.kill();
        let _ = self.filho.wait();
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// C9: abrir cria o handoff com o texto e o prazo de 7 dias por padrão, e devolve o id.
#[test]
fn c9_abrir() {
    let mut s = Sessao::nova("c9");
    let antes = agora();
    let id = s.abrir(json!({"texto": "falta revisar o parser"}));
    let depois = agora();
    let handoff = format!("handoff:{id}");
    assert_eq!(
        s.ler(&handoff, "texto_do_handoff")["v"],
        "falta revisar o parser"
    );
    assert_eq!(s.ler(&handoff, "aberto")["q"], 1);
    assert_eq!(
        s.ler(&handoff, "projeto")["v"],
        format!("projeto:{PROJETO}")
    );
    let sete_dias = 7 * 24 * 60 * 60 * 1_000;
    let prazo = s.ler(&handoff, "prazo")["v"].as_i64().unwrap();
    assert!(
        (antes + sete_dias..=depois + sete_dias).contains(&prazo),
        "{prazo}"
    );
    let curto = s.abrir(json!({"texto": "curto", "prazo_segundos": 60}));
    let prazo = s.ler(&format!("handoff:{curto}"), "prazo")["v"]
        .as_i64()
        .unwrap();
    assert!((prazo - agora() - 60_000).abs() < 5_000, "{prazo}");
    assert_ne!(id, curto);
}

/// C10 e C11: aceitar devolve o texto e fecha; a segunda aceitação é recusada pelo núcleo, pela invariante de
/// `aberto`, e o estado não muda.
#[test]
fn c10_c11_aceitar_uma_vez_so() {
    let mut s = Sessao::nova("c10");
    let id = s.abrir(json!({"texto": "retome a migração do índice"}));
    let (texto, erro) = s.chamar("memoria_handoff_aceitar", json!({"id": id, "sessao": "s2"}));
    assert!(!erro, "{texto}");
    assert!(texto.contains("retome a migração do índice"), "{texto}");
    assert!(
        texto.starts_with(&format!("<memoria handoff=\"{id}\"")),
        "{texto}"
    );
    assert_eq!(s.ler(&format!("handoff:{id}"), "aberto")["q"], 0);

    let (texto, erro) = s.chamar("memoria_handoff_aceitar", json!({"id": id}));
    assert!(erro, "{texto}");
    // O motivo é o texto da invariante `aberto_nunca_negativo`, dado pelo decisor.
    assert!(texto.contains("aberto nunca fica negativo"), "{texto}");
    assert!(texto.contains("(422)"), "{texto}");
    assert_eq!(s.ler(&format!("handoff:{id}"), "aberto")["q"], 0);

    let (texto, erro) = s.chamar("memoria_handoff_aceitar", json!({"id": "nao-existe"}));
    assert!(erro && texto.contains("não há handoff"), "{texto}");
}

/// C12: o handoff vencido sai da lista, e o próprio registro o fecha pelo prazo (`handoff_vencido`).
#[test]
fn c12_vencido_fora_da_lista() {
    let mut s = Sessao::nova("c12");
    let vence = s.abrir(json!({"texto": "este vence logo", "prazo_segundos": 1}));
    let fica = s.abrir(json!({"texto": "este fica"}));
    let lista = s.listar_ate(|t| t.contains(&fica));
    assert!(lista.contains(&vence), "{lista}");
    thread::sleep(Duration::from_millis(1_200));
    let lista = s.listar();
    assert!(
        !lista.contains(&vence) && !lista.contains("este vence logo"),
        "{lista}"
    );
    assert!(lista.contains("este fica"), "{lista}");
    // O vencimento é do núcleo: `aberto` vai a 0 sem ninguém aceitar.
    let prazo = Instant::now() + Duration::from_secs(10);
    while s.ler(&format!("handoff:{vence}"), "aberto")["q"] != 0 {
        assert!(Instant::now() < prazo, "o prazo não fechou o handoff");
        thread::sleep(Duration::from_millis(50));
    }
    let (texto, erro) = s.chamar("memoria_handoff_aceitar", json!({"id": vence}));
    assert!(erro, "{texto}");
}

/// C13: a lista traz os handoffs abertos do projeto, com id e texto, e não os aceitos nem os de outro projeto.
#[test]
fn c13_listar_abertos() {
    let mut s = Sessao::nova("c13");
    assert!(s.listar().contains("nenhum handoff aberto"));
    let a = s.abrir(json!({"texto": "primeiro pendente"}));
    let b = s.abrir(json!({"texto": "segundo pendente"}));
    let aceito = s.abrir(json!({"texto": "já retomado"}));
    let alheio = s.abrir(json!({"texto": "de outro projeto", "projeto": "outro"}));
    let (texto, erro) = s.chamar("memoria_handoff_aceitar", json!({"id": aceito}));
    assert!(!erro, "{texto}");
    let lista = s.listar_ate(|t| t.contains(&a) && t.contains(&b));
    assert!(
        lista.contains("primeiro pendente") && lista.contains("segundo pendente"),
        "{lista}"
    );
    assert!(
        !lista.contains(&aceito) && !lista.contains("já retomado"),
        "{lista}"
    );
    assert!(!lista.contains(&alheio), "{lista}");
    assert_eq!(lista.matches("<memoria handoff=").count(), 2, "{lista}");
}
