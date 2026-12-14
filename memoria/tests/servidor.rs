//! Spec 60-memoria-servidor-local, critérios C3 a C13: o binário `memoria` de verdade, cada teste com um
//! `MEMORIA_DIR` próprio.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use porta::http;
use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
/// Ociosidade curta: o servidor de cada teste encerra sozinho pouco depois do último pedido.
const OCIOSO_CURTO: f64 = 0.03;
const OCIOSO_LONGO: f64 = 30.0;

struct Ambiente {
    raiz: PathBuf,
    servidores: Vec<Child>,
}

impl Ambiente {
    fn novo(nome: &str, ocioso_minutos: f64) -> Ambiente {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!(
            "memoria-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&raiz);
        fs::create_dir_all(&raiz).unwrap();
        fs::write(
            raiz.join("configuracao.json"),
            json!({"ocioso_minutos": ocioso_minutos}).to_string(),
        )
        .unwrap();
        Ambiente {
            raiz,
            servidores: Vec::new(),
        }
    }

    fn comando(&self, subcomando: &str) -> Command {
        let mut comando = Command::new(MEMORIA);
        comando.arg(subcomando).env("MEMORIA_DIR", &self.raiz);
        comando
    }

    /// `memoria servir` como filho do teste.
    fn servir(&mut self) -> u32 {
        let filho = self
            .comando("servir")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = filho.id();
        self.servidores.push(filho);
        pid
    }

    fn ultimo(&mut self) -> &mut Child {
        self.servidores.last_mut().unwrap()
    }

    /// Espera o `servidor.json` do processo `pid` aparecer. Se o processo sai antes, o prazo não é esperado à toa:
    /// a falha diz como ele saiu e o que deixou no `servidor.log`.
    fn anuncio(&mut self, pid: u32) -> Value {
        let prazo = Instant::now() + Duration::from_secs(20);
        let mut saida = None;
        while Instant::now() < prazo && saida.is_none() {
            if let Ok(texto) = fs::read(self.raiz.join("servidor.json"))
                && let Ok(anuncio) = serde_json::from_slice::<Value>(&texto)
                && anuncio["pid"] == json!(pid)
            {
                return anuncio;
            }
            saida = self
                .servidores
                .iter_mut()
                .find(|filho| filho.id() == pid)
                .and_then(|filho| filho.try_wait().unwrap());
            thread::sleep(Duration::from_millis(20));
        }
        let log = fs::read_to_string(self.raiz.join("servidor.log")).unwrap_or_default();
        panic!("o servidor {pid} não se anunciou (saída: {saida:?}); servidor.log:\n{log}");
    }

    fn token(&self) -> String {
        fs::read_to_string(self.raiz.join("token"))
            .unwrap()
            .trim()
            .to_string()
    }

    fn pedir(
        &self,
        endereco: &str,
        metodo: &str,
        alvo: &str,
        corpo: Option<Value>,
    ) -> (u16, Value) {
        let corpo = corpo.map(|c| c.to_string());
        http::Cliente::novo()
            .chamar(
                endereco,
                metodo,
                alvo,
                &self.token(),
                corpo.as_deref().map(str::as_bytes),
                Duration::from_secs(10),
            )
            .unwrap()
    }

    /// `memoria estado`, com a saída num arquivo: um filho desligado não segura um pipe do teste.
    fn estado(&self) -> (ExitStatus, Duration, String) {
        let saida = self.raiz.join("estado.txt");
        let inicio = Instant::now();
        let status = self
            .comando("estado")
            .stdin(Stdio::null())
            .stdout(File::create(&saida).unwrap())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        (
            status,
            inicio.elapsed(),
            fs::read_to_string(&saida).unwrap(),
        )
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        for filho in &mut self.servidores {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        // Um servidor desligado (C9) encerra sozinho pela ociosidade curta; o diretório fica para ele até lá.
        thread::sleep(Duration::from_millis(50));
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

fn esperar_fim(filho: &mut Child, limite: Duration) -> ExitStatus {
    let prazo = Instant::now() + limite;
    loop {
        if let Some(status) = filho.try_wait().unwrap() {
            return status;
        }
        assert!(
            Instant::now() < prazo,
            "o servidor não encerrou em {limite:?}"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

fn registrar_projeto(a: &Ambiente, endereco: &str, nome: &str) {
    let (status, corpo) = a.pedir(
        endereco,
        "POST",
        "/escrever",
        Some(json!({
            "tipo": "projeto_registrado",
            "papeis": {"projeto": "projeto:teste"},
            "dados": {"nome": {"t": "texto", "v": nome}, "raiz": {"t": "texto", "v": "/tmp/teste"}},
            "autor": "memoria",
            "proposito": "lembrar",
        })),
    );
    assert_eq!(status, 200, "{corpo}");
}

fn nome_do_projeto(a: &Ambiente, endereco: &str) -> Value {
    let (status, corpo) = a.pedir(
        endereco,
        "GET",
        "/ler?entidade=projeto:teste&relacao=nome&proposito=lembrar",
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["valor"].clone()
}

fn trava_livre(raiz: &Path) -> bool {
    File::options()
        .write(true)
        .open(raiz.join("trava"))
        .unwrap()
        .try_lock()
        .is_ok()
}

/// C3: o domínio carrega no núcleo e declara as cinco espécies, cada uma com significado.
#[test]
fn c3_dominio_declara_as_especies() {
    let dominio = nucleo::Dominio::de_json(include_str!("../dominio.json")).unwrap();
    for especie in ["projeto", "sessao", "pagina", "observacao", "handoff"] {
        let declarada = dominio
            .especies
            .get(especie)
            .unwrap_or_else(|| panic!("falta a espécie {especie}"));
        assert!(
            !declarada.significado.trim().is_empty(),
            "{especie} sem significado"
        );
    }
}

/// C4: com `MEMORIA_DIR`, tudo do servidor fica nele.
#[test]
fn c4_o_diretorio_e_o_de_memoria_dir() {
    let mut a = Ambiente::novo("c4", OCIOSO_LONGO);
    let pid = a.servir();
    a.anuncio(pid);
    for arquivo in [
        "token",
        "trava",
        "servidor.json",
        "configuracao.json",
        "registro",
    ] {
        assert!(a.raiz.join(arquivo).exists(), "falta {arquivo}");
    }
}

/// C5: o token tem 32 bytes aleatórios; em unix, o arquivo é 0600 e o diretório 0700.
#[test]
fn c5_token_aleatorio_e_so_do_dono() {
    let mut a = Ambiente::novo("c5", OCIOSO_LONGO);
    let pid = a.servir();
    a.anuncio(pid);
    let token = a.token();
    assert_eq!(token.len(), 64);
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(modo(&a.raiz.join("token")), 0o600);
        assert_eq!(modo(&a.raiz.join("configuracao.json")), 0o600);
        assert_eq!(modo(&a.raiz), 0o700);
    }
}

/// C6: o servidor escuta em 127.0.0.1, e um pedido sem o token é recusado com 401.
#[test]
fn c6_so_na_maquina_e_401_sem_token() {
    let mut a = Ambiente::novo("c6", OCIOSO_LONGO);
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    assert!(endereco.starts_with("127.0.0.1:"), "{endereco}");
    let mut conexao = TcpStream::connect(&endereco).unwrap();
    write!(
        conexao,
        "GET /saude HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut resposta = String::new();
    conexao.read_to_string(&mut resposta).unwrap();
    assert!(resposta.starts_with("HTTP/1.1 401"), "{resposta}");
    assert_eq!(a.pedir(&endereco, "GET", "/saude", None).0, 200);
}

/// C7: um segundo `servir` no mesmo diretório sai com código diferente de 0, dizendo que já há servidor, e o
/// primeiro segue no ar.
#[test]
fn c7_segundo_servir_recusa() {
    let mut a = Ambiente::novo("c7", OCIOSO_LONGO);
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    let segundo = a.comando("servir").output().unwrap();
    assert!(!segundo.status.success());
    let mensagem = String::from_utf8_lossy(&segundo.stderr);
    assert!(mensagem.contains("já há servidor"), "{mensagem}");
    assert_eq!(a.anuncio(pid)["pid"], json!(pid));
    assert_eq!(a.pedir(&endereco, "GET", "/saude", None).0, 200);
}

/// C8: um `servidor.json` de processo morto não impede a subida.
#[test]
fn c8_anuncio_de_processo_morto_nao_impede() {
    let mut a = Ambiente::novo("c8", OCIOSO_LONGO);
    fs::write(
        a.raiz.join("servidor.json"),
        json!({"endereco": "127.0.0.1:1", "pid": 4_000_000, "versao": "0.0.0"}).to_string(),
    )
    .unwrap();
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    assert_eq!(a.pedir(&endereco, "GET", "/saude", None).0, 200);
}

/// C9: sem servidor, `memoria estado` sobe um em segundo plano e responde em até 5 s; o servidor continua depois
/// que o `estado` termina.
#[test]
fn c9_estado_sobe_o_servidor() {
    let a = Ambiente::novo("c9", OCIOSO_CURTO);
    let (status, tempo, saida) = a.estado();
    assert!(status.success(), "{saida}");
    assert!(tempo < Duration::from_secs(5), "levou {tempo:?}");
    let estado: Value = serde_json::from_str(&saida).unwrap();
    let anuncio: Value =
        serde_json::from_slice(&fs::read(a.raiz.join("servidor.json")).unwrap()).unwrap();
    assert_eq!(estado["endereco"], anuncio["endereco"]);
    let endereco = anuncio["endereco"].as_str().unwrap();
    assert_eq!(a.pedir(endereco, "GET", "/saude", None).0, 200);
    // Encerra pela ociosidade curta, e não com o fim do `estado`.
    let prazo = Instant::now() + Duration::from_secs(20);
    while a.raiz.join("servidor.json").exists() {
        assert!(Instant::now() < prazo, "o servidor desligado não encerrou");
        thread::sleep(Duration::from_millis(100));
    }
}

/// C10: sem pedido por `ocioso_minutos`, o servidor encerra sozinho e libera a trava.
#[test]
fn c10_ocioso_encerra_e_libera_a_trava() {
    let mut a = Ambiente::novo("c10", OCIOSO_CURTO);
    let pid = a.servir();
    a.anuncio(pid);
    assert!(!trava_livre(&a.raiz));
    let status = esperar_fim(a.ultimo(), Duration::from_secs(20));
    assert!(status.success());
    assert!(!a.raiz.join("servidor.json").exists());
    assert!(trava_livre(&a.raiz));
}

/// C10: o padrão de `ocioso_minutos` é 30.
#[test]
fn c10_ocioso_padrao_de_30_minutos() {
    let mut a = Ambiente::novo("c10-padrao", OCIOSO_LONGO);
    fs::remove_file(a.raiz.join("configuracao.json")).unwrap();
    let pid = a.servir();
    a.anuncio(pid);
    let configuracao: Value =
        serde_json::from_slice(&fs::read(a.raiz.join("configuracao.json")).unwrap()).unwrap();
    assert_eq!(configuracao["ocioso_minutos"], json!(30.0));
}

/// C11: o aceito antes do encerramento por ociosidade está lá quando o servidor sobe de novo.
#[test]
fn c11_aceito_sobrevive_a_ociosidade() {
    let mut a = Ambiente::novo("c11", OCIOSO_CURTO);
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    registrar_projeto(&a, &endereco, "lembrado");
    assert!(esperar_fim(a.ultimo(), Duration::from_secs(20)).success());
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    assert!(
        nome_do_projeto(&a, &endereco)
            .to_string()
            .contains("lembrado")
    );
}

/// C11: o aceito antes de um SIGTERM está lá quando o servidor sobe de novo, e o anúncio some.
#[cfg(unix)]
#[test]
fn c11_aceito_sobrevive_ao_sigterm() {
    let mut a = Ambiente::novo("c11-sigterm", OCIOSO_LONGO);
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    registrar_projeto(&a, &endereco, "lembrado");
    let kill = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    assert!(esperar_fim(a.ultimo(), Duration::from_secs(20)).success());
    assert!(!a.raiz.join("servidor.json").exists());
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    assert!(
        nome_do_projeto(&a, &endereco)
            .to_string()
            .contains("lembrado")
    );
}

/// C12: `memoria estado` mostra o diretório, o endereço, a versão, os totais e o atraso de cada leitor.
#[test]
fn c12_estado_mostra_o_que_ha() {
    let mut a = Ambiente::novo("c12", OCIOSO_LONGO);
    let pid = a.servir();
    let endereco = a.anuncio(pid)["endereco"].as_str().unwrap().to_string();
    let (status, _, saida) = a.estado();
    assert!(status.success(), "{saida}");
    let estado: Value = serde_json::from_str(&saida).unwrap();
    assert_eq!(PathBuf::from(estado["diretorio"].as_str().unwrap()), a.raiz);
    assert_eq!(estado["endereco"], json!(endereco));
    assert_eq!(estado["versao"], json!(env!("CARGO_PKG_VERSION")));
    for total in ["paginas", "sessoes", "observacoes"] {
        assert_eq!(estado[total], json!(0), "{total}");
    }
    let atraso = estado["atraso"].as_object().unwrap();
    for leitor in ["vizinhanca", "busca", "colunar", "avisos", "encaminhador"] {
        assert!(atraso[leitor].is_u64(), "{leitor}");
    }
}

/// C13: a configuração gerada não declara vetores, nós, réplica nem arrendamento.
#[test]
fn c13_configuracao_sem_nada_que_saia_da_maquina() {
    let mut a = Ambiente::novo("c13", OCIOSO_LONGO);
    let pid = a.servir();
    a.anuncio(pid);
    let configuracao: Value =
        serde_json::from_slice(&fs::read(a.raiz.join("configuracao.json")).unwrap()).unwrap();
    for chave in ["vetores", "nos", "replica_de", "arrendamento"] {
        assert!(configuracao.get(chave).is_none(), "declara {chave}");
    }
    assert_eq!(configuracao["endereco"], json!("127.0.0.1:0"));
}
