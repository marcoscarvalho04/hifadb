//! O mínimo de HTTP/1.1 que a porta fala: pedido com `Content-Length`, resposta JSON, conexão mantida, dos dois lados.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

pub const LIMITE_DO_CORPO: usize = 1 << 20;
const LIMITE_DO_CABECALHO: usize = 64 << 10;

pub struct Pedido {
    pub metodo: String,
    pub caminho: String,
    pub consulta: BTreeMap<String, String>,
    /// Nomes em minúsculas.
    pub cabecalhos: HashMap<String, String>,
    pub corpo: Vec<u8>,
}

impl Pedido {
    /// HTTP/1.1 mantém a conexão, a menos que o pedido diga o contrário.
    pub fn fechar(&self) -> bool {
        self.cabecalhos
            .get("connection")
            .is_some_and(|c| c.eq_ignore_ascii_case("close"))
    }
}

#[derive(Debug)]
pub enum Falha {
    /// O outro lado fechou entre pedidos: não há o que responder.
    Fechada,
    Malformado,
    Grande,
    Io(io::Error),
}

fn linha(leitor: &mut impl BufRead, lidos: &mut usize) -> Result<String, Falha> {
    let mut bytes = Vec::new();
    let n = leitor
        .by_ref()
        .take((LIMITE_DO_CABECALHO - *lidos) as u64 + 1)
        .read_until(b'\n', &mut bytes)
        .map_err(Falha::Io)?;
    *lidos += n;
    if *lidos > LIMITE_DO_CABECALHO {
        return Err(Falha::Grande);
    }
    let texto = String::from_utf8(bytes).map_err(|_| Falha::Malformado)?;
    Ok(texto.trim_end_matches(['\r', '\n']).to_string())
}

fn decodificar(texto: &str) -> Option<String> {
    let bytes = texto.as_bytes();
    let mut saida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                saida.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                saida.push(b' ');
                i += 1;
            }
            b => {
                saida.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(saida).ok()
}

/// Lê um pedido inteiro. Corpo acima de `LIMITE_DO_CORPO` volta `Grande` sem ser lido.
/// O caminho e a consulta de um alvo (`/ler?entidade=a%2Fb`), já decodificados; `None` se o percent-encoding é
/// inválido.
pub fn separar_alvo(alvo: &str) -> Option<(String, BTreeMap<String, String>)> {
    let (caminho, consulta) = alvo.split_once('?').unwrap_or((alvo, ""));
    let mut pares = BTreeMap::new();
    for par in consulta.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = par.split_once('=').unwrap_or((par, ""));
        pares.insert(decodificar(k)?, decodificar(v)?);
    }
    Some((decodificar(caminho)?, pares))
}

pub fn ler_pedido(leitor: &mut BufReader<TcpStream>) -> Result<Pedido, Falha> {
    let mut lidos = 0;
    let inicial = linha(leitor, &mut lidos)?;
    if inicial.is_empty() && lidos == 0 {
        return Err(Falha::Fechada);
    }
    let mut partes = inicial.split(' ');
    let (Some(metodo), Some(alvo), Some(versao)) = (partes.next(), partes.next(), partes.next())
    else {
        return Err(Falha::Malformado);
    };
    if !versao.starts_with("HTTP/1.") {
        return Err(Falha::Malformado);
    }
    let (caminho, pares) = separar_alvo(alvo).ok_or(Falha::Malformado)?;
    let mut cabecalhos = HashMap::new();
    loop {
        let l = linha(leitor, &mut lidos)?;
        if l.is_empty() {
            break;
        }
        let (nome, valor) = l.split_once(':').ok_or(Falha::Malformado)?;
        cabecalhos.insert(nome.trim().to_ascii_lowercase(), valor.trim().to_string());
    }
    let tamanho: usize = match cabecalhos.get("content-length") {
        Some(n) => n.parse().map_err(|_| Falha::Malformado)?,
        None => 0,
    };
    if tamanho > LIMITE_DO_CORPO {
        return Err(Falha::Grande);
    }
    let mut corpo = vec![0; tamanho];
    leitor.read_exact(&mut corpo).map_err(Falha::Io)?;
    Ok(Pedido {
        metodo: metodo.to_string(),
        caminho,
        consulta: pares,
        cabecalhos,
        corpo,
    })
}

fn razao(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        412 => "Precondition Failed",
        421 => "Misdirected Request",
        422 => "Unprocessable Content",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Internal Server Error",
    }
}

pub fn responder(
    fluxo: &mut TcpStream,
    status: u16,
    corpo: &Value,
    fechar: bool,
) -> io::Result<()> {
    let corpo = serde_json::to_vec(corpo).map_err(io::Error::other)?;
    responder_com(
        fluxo,
        status,
        "Content-Type: application/json\r\n",
        &corpo,
        fechar,
    )
}

/// A política da página do visualizador (spec 57): nada de fora, e pedidos só à própria porta.
const POLITICA_DA_PAGINA: &str = "default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; \
    form-action 'none'; frame-ancestors 'none'";

/// A página HTML, com a política que impede carregar algo de fora ou falar com outra origem.
pub fn responder_pagina(fluxo: &mut TcpStream, pagina: &str, fechar: bool) -> io::Result<()> {
    let cabecalhos = format!(
        "Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: {POLITICA_DA_PAGINA}\r\n\
         X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n"
    );
    responder_com(fluxo, 200, &cabecalhos, pagina.as_bytes(), fechar)
}

fn responder_com(
    fluxo: &mut TcpStream,
    status: u16,
    cabecalhos: &str,
    corpo: &[u8],
    fechar: bool,
) -> io::Result<()> {
    let conexao = if fechar { "close" } else { "keep-alive" };
    let mut saida = format!(
        "HTTP/1.1 {status} {}\r\n{cabecalhos}Content-Length: {}\r\nConnection: {conexao}\r\n\r\n",
        razao(status),
        corpo.len()
    )
    .into_bytes();
    saida.extend_from_slice(corpo);
    fluxo.write_all(&saida)?;
    fluxo.flush()
}

/// O alvo de um pedido (caminho e consulta) escrito de novo, para levá-lo a outro nó.
pub fn alvo(pedido: &Pedido) -> String {
    let mut alvo = codificar(&pedido.caminho, true);
    for (i, (k, v)) in pedido.consulta.iter().enumerate() {
        alvo.push(if i == 0 { '?' } else { '&' });
        alvo.push_str(&codificar(k, false));
        alvo.push('=');
        alvo.push_str(&codificar(v, false));
    }
    alvo
}

/// Um texto em percent-encoding, para ir no caminho (`caminho`, que mantém `/`) ou num valor da consulta.
pub fn codificar(texto: &str, caminho: bool) -> String {
    let mut saida = String::with_capacity(texto.len());
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'.' | b'_' | b'~')
            || (caminho && b == b'/')
        {
            saida.push(b as char);
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

/// O mais que se espera para achar o endereço de um nó e para conectar a ele.
const ESPERA_PARA_CONECTAR: Duration = Duration::from_millis(250);

/// O endereço de rede de `endereco` (`host:porta`), em até `prazo`. A biblioteca padrão não tem prazo para resolver
/// nomes: a resolução roda numa thread à parte, que termina sozinha quando o sistema responde.
fn resolver(endereco: &str, prazo: Duration) -> io::Result<SocketAddr> {
    if let Ok(alvo) = endereco.parse() {
        return Ok(alvo);
    }
    let (resposta, recebida) = std::sync::mpsc::channel();
    let nome = endereco.to_string();
    std::thread::Builder::new()
        .name("resolver".into())
        .spawn(move || {
            let alvo = std::net::ToSocketAddrs::to_socket_addrs(&nome)
                .and_then(|mut alvos| alvos.next().ok_or_else(|| io::Error::other("sem destino")));
            let _ = resposta.send(alvo);
        })?;
    recebida.recv_timeout(prazo).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("o nome {endereco} não resolveu em {prazo:?}"),
        ))
    })
}

/// Por quanto tempo uma conexão ociosa ainda é reusada: metade dos 60 s em que o servidor fecha a dele, para que ele
/// não a feche no instante em que o cliente a reusa.
const OCIOSA_NO_MAXIMO: Duration = Duration::from_secs(30);
/// Quantas conexões ociosas ficam guardadas por endereço.
const GUARDADAS_POR_ENDERECO: usize = 32;

/// O cliente com que um nó fala com os outros (spec 32). Guarda as conexões ociosas por endereço, e o endereço
/// resolvido de cada nome. Um pedido enviado nunca é repetido aqui: sem saber se o outro lado o decidiu, quem repete é
/// quem chamou, com as chaves de idempotência.
#[derive(Default)]
pub struct Cliente {
    guardadas: Mutex<HashMap<String, Vec<Guardada>>>,
    resolvidos: Mutex<HashMap<String, SocketAddr>>,
}

struct Guardada {
    conexao: TcpStream,
    desde: Instant,
}

fn travar<T>(trava: &Mutex<T>) -> MutexGuard<'_, T> {
    trava.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Cliente {
    pub fn novo() -> Cliente {
        Cliente::default()
    }

    /// Um pedido com o token e, se houver, um corpo JSON. Devolve o status e o corpo.
    pub fn chamar(
        &self,
        endereco: &str,
        metodo: &str,
        alvo: &str,
        token: &str,
        corpo: Option<&[u8]>,
        tempo: Duration,
    ) -> io::Result<(u16, Value)> {
        let conexao = match self.reusar(endereco) {
            Some(conexao) => conexao,
            None => self.conectar(endereco, tempo)?,
        };
        // Um erro daqui em diante descarta a conexão, que fecha ao sair de escopo.
        let (status, corpo, manter) = trocar(
            &conexao,
            metodo,
            alvo,
            token,
            corpo.unwrap_or_default(),
            tempo,
        )?;
        if manter {
            self.guardar(endereco, conexao);
        }
        Ok((status, corpo))
    }

    /// A conexão guardada mais recente que ainda serve. As que o outro lado fechou e as ociosas demais fecham aqui,
    /// sem que nada seja enviado por elas.
    fn reusar(&self, endereco: &str) -> Option<TcpStream> {
        loop {
            let guardada = travar(&self.guardadas).get_mut(endereco)?.pop()?;
            if guardada.desde.elapsed() < OCIOSA_NO_MAXIMO && aberta(&guardada.conexao) {
                return Some(guardada.conexao);
            }
        }
    }

    fn guardar(&self, endereco: &str, conexao: TcpStream) {
        let mut guardadas = travar(&self.guardadas);
        let lista = guardadas.entry(endereco.to_string()).or_default();
        lista.retain(|guardada| guardada.desde.elapsed() < OCIOSA_NO_MAXIMO);
        // Acima do teto, a conexão fecha ao sair de escopo.
        if lista.len() < GUARDADAS_POR_ENDERECO {
            lista.push(Guardada {
                conexao,
                desde: Instant::now(),
            });
        }
    }

    fn conectar(&self, endereco: &str, tempo: Duration) -> io::Result<TcpStream> {
        // Prazo curto para achar o nó e conectar: um nome que não resolve (o container parado) pode levar segundos para
        // falhar, e um endereço sem ninguém ouvindo também.
        let prazo = tempo.min(ESPERA_PARA_CONECTAR);
        let guardado = travar(&self.resolvidos).get(endereco).copied();
        let alvo = match guardado {
            Some(alvo) => alvo,
            None => resolver(endereco, prazo)?,
        };
        match TcpStream::connect_timeout(&alvo, prazo) {
            Ok(conexao) => {
                conexao.set_nodelay(true)?;
                travar(&self.resolvidos).insert(endereco.to_string(), alvo);
                Ok(conexao)
            }
            Err(e) => {
                // O container que volta pode voltar com outro IP: na próxima vez, o nome é resolvido de novo.
                travar(&self.resolvidos).remove(endereco);
                Err(e)
            }
        }
    }
}

/// Se o outro lado ainda não fechou a conexão: uma leitura sem bloquear que não acha nada para ler.
fn aberta(conexao: &TcpStream) -> bool {
    if conexao.set_nonblocking(true).is_err() {
        return false;
    }
    let mut byte = [0; 1];
    let vazia = matches!(conexao.peek(&mut byte), Err(e) if e.kind() == io::ErrorKind::WouldBlock);
    conexao.set_nonblocking(false).is_ok() && vazia
}

impl From<Falha> for io::Error {
    fn from(falha: Falha) -> io::Error {
        match falha {
            Falha::Io(e) => e,
            Falha::Fechada => io::Error::new(io::ErrorKind::UnexpectedEof, "a conexão fechou"),
            Falha::Malformado | Falha::Grande => {
                io::Error::new(io::ErrorKind::InvalidData, "resposta HTTP malformada")
            }
        }
    }
}

/// Envia o pedido e lê a resposta dele. O terceiro valor diz se a conexão serve para o próximo pedido.
fn trocar(
    conexao: &TcpStream,
    metodo: &str,
    alvo: &str,
    token: &str,
    corpo: &[u8],
    tempo: Duration,
) -> io::Result<(u16, Value, bool)> {
    conexao.set_read_timeout(Some(tempo))?;
    conexao.set_write_timeout(Some(tempo))?;
    let mut saida = format!(
        "{metodo} {alvo} HTTP/1.1\r\nHost: no\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
        corpo.len()
    )
    .into_bytes();
    saida.extend_from_slice(corpo);
    let mut escrita = conexao;
    escrita.write_all(&saida)?;
    ler_resposta(&mut BufReader::new(conexao))
}

/// Uma resposta inteira, lida pelo `Content-Length`; sem ele, até o outro lado fechar.
fn ler_resposta(leitor: &mut impl BufRead) -> io::Result<(u16, Value, bool)> {
    let malformada = || io::Error::new(io::ErrorKind::InvalidData, "resposta HTTP malformada");
    let mut lidos = 0;
    let inicial = linha(leitor, &mut lidos)?;
    if inicial.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "a conexão fechou sem resposta",
        ));
    }
    let status = inicial
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(malformada)?;
    let (mut tamanho, mut manter) = (None, true);
    loop {
        let cabecalho = linha(leitor, &mut lidos)?;
        if cabecalho.is_empty() {
            break;
        }
        let (nome, valor) = cabecalho.split_once(':').ok_or_else(malformada)?;
        let valor = valor.trim();
        if nome.eq_ignore_ascii_case("content-length") {
            tamanho = Some(valor.parse::<usize>().map_err(|_| malformada())?);
        } else if nome.eq_ignore_ascii_case("connection") && valor.eq_ignore_ascii_case("close") {
            manter = false;
        }
    }
    let mut corpo = Vec::new();
    match tamanho {
        Some(tamanho) => {
            corpo.resize(tamanho, 0);
            leitor.read_exact(&mut corpo)?;
        }
        None => {
            manter = false;
            leitor.read_to_end(&mut corpo)?;
        }
    }
    Ok((
        status,
        serde_json::from_slice(&corpo).unwrap_or(Value::Null),
        manter,
    ))
}

#[cfg(test)]
mod testes {
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use serde_json::json;

    use super::*;

    const SEGUNDO: Duration = Duration::from_secs(1);

    /// O que o servidor de teste faz com um pedido.
    enum Acao {
        Responder,
        /// Responde mantendo a conexão, e fecha logo depois.
        ResponderEFechar,
        /// Responde com `Connection: close`, mas não fecha.
        AnunciarQueFecha,
        /// Fecha sem responder.
        Calar,
        Atrasar(Duration),
    }

    struct Servidor {
        endereco: SocketAddr,
        aceitas: Arc<AtomicUsize>,
        pedidos: Arc<AtomicUsize>,
    }

    impl Servidor {
        fn nome(&self) -> String {
            self.endereco.to_string()
        }

        fn aceitas(&self) -> usize {
            self.aceitas.load(Ordering::SeqCst)
        }
    }

    /// `acao(n)` diz o que fazer com o n-ésimo pedido, contado de 1 em todas as conexões. A resposta traz o alvo do
    /// pedido, para quem chamou saber que ela é a sua.
    fn servidor(acao: impl Fn(usize) -> Acao + Send + Sync + 'static) -> Servidor {
        // Onde `localhost` resolve primeiro, para o nome chegar a ele (no Windows, é o ::1).
        let local = std::net::ToSocketAddrs::to_socket_addrs("localhost:0")
            .unwrap()
            .next()
            .unwrap();
        let ouvinte = TcpListener::bind(local).unwrap();
        let endereco = ouvinte.local_addr().unwrap();
        let aceitas = Arc::new(AtomicUsize::new(0));
        let pedidos = Arc::new(AtomicUsize::new(0));
        let acao = Arc::new(acao);
        let (contadas, recebidos) = (Arc::clone(&aceitas), Arc::clone(&pedidos));
        thread::spawn(move || {
            for conexao in ouvinte.incoming() {
                let Ok(conexao) = conexao else { return };
                contadas.fetch_add(1, Ordering::SeqCst);
                let (recebidos, acao) = (Arc::clone(&recebidos), Arc::clone(&acao));
                thread::spawn(move || {
                    let mut escrita = conexao.try_clone().unwrap();
                    let mut leitor = BufReader::new(conexao);
                    while let Ok(pedido) = ler_pedido(&mut leitor) {
                        let n = recebidos.fetch_add(1, Ordering::SeqCst) + 1;
                        let corpo = json!({"alvo": pedido.caminho});
                        match acao(n) {
                            Acao::Responder => responder(&mut escrita, 200, &corpo, false).unwrap(),
                            Acao::ResponderEFechar => {
                                responder(&mut escrita, 200, &corpo, false).unwrap();
                                return;
                            }
                            Acao::AnunciarQueFecha => {
                                responder(&mut escrita, 200, &corpo, true).unwrap()
                            }
                            Acao::Calar => return,
                            Acao::Atrasar(espera) => {
                                thread::sleep(espera);
                                let _ = responder(&mut escrita, 200, &corpo, false);
                            }
                        }
                    }
                });
            }
        });
        Servidor {
            endereco,
            aceitas,
            pedidos,
        }
    }

    fn pedir(cliente: &Cliente, endereco: &str, alvo: &str, tempo: Duration) -> io::Result<Value> {
        let (status, corpo) = cliente.chamar(endereco, "GET", alvo, "t", None, tempo)?;
        assert_eq!(status, 200);
        Ok(corpo)
    }

    fn guardadas(cliente: &Cliente, endereco: &str) -> usize {
        travar(&cliente.guardadas).get(endereco).map_or(0, Vec::len)
    }

    #[test]
    fn c1_dez_pedidos_seguidos_saem_por_uma_conexao() {
        let s = servidor(|_| Acao::Responder);
        let cliente = Cliente::novo();
        for i in 0..10 {
            let alvo = format!("/p{i}");
            assert_eq!(
                pedir(&cliente, &s.nome(), &alvo, SEGUNDO).unwrap(),
                json!({"alvo": alvo})
            );
        }
        assert_eq!(s.aceitas(), 1);
    }

    #[test]
    fn c2_conexao_fechada_pelo_outro_lado_e_trocada_sem_erro() {
        let s = servidor(|n| {
            if n == 1 {
                Acao::ResponderEFechar
            } else {
                Acao::Responder
            }
        });
        let cliente = Cliente::novo();
        pedir(&cliente, &s.nome(), "/primeiro", SEGUNDO).unwrap();
        // Espera o fechamento chegar a este lado.
        let limite = Instant::now() + SEGUNDO;
        while aberta(&travar(&cliente.guardadas)[&s.nome()][0].conexao) {
            assert!(Instant::now() < limite, "o servidor não fechou a conexão");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            pedir(&cliente, &s.nome(), "/segundo", SEGUNDO).unwrap(),
            json!({"alvo": "/segundo"})
        );
        assert_eq!(s.aceitas(), 2);
    }

    #[test]
    fn c3_conexao_ociosa_demais_nao_e_reusada() {
        let s = servidor(|_| Acao::Responder);
        let cliente = Cliente::novo();
        pedir(&cliente, &s.nome(), "/primeiro", SEGUNDO).unwrap();
        travar(&cliente.guardadas).get_mut(&s.nome()).unwrap()[0].desde =
            Instant::now().checked_sub(Duration::from_secs(31)).unwrap();
        pedir(&cliente, &s.nome(), "/segundo", SEGUNDO).unwrap();
        assert_eq!(s.aceitas(), 2);
    }

    #[test]
    fn c4_pedido_enviado_nao_e_enviado_de_novo() {
        let s = servidor(|n| if n == 1 { Acao::Responder } else { Acao::Calar });
        let cliente = Cliente::novo();
        pedir(&cliente, &s.nome(), "/primeiro", SEGUNDO).unwrap();
        assert!(pedir(&cliente, &s.nome(), "/segundo", SEGUNDO).is_err());
        thread::sleep(Duration::from_millis(200));
        assert_eq!(s.pedidos.load(Ordering::SeqCst), 2);
        assert_eq!(s.aceitas(), 1);
    }

    #[test]
    fn c5_pedidos_simultaneos_saem_por_conexoes_diferentes() {
        let s = servidor(|_| Acao::Atrasar(Duration::from_millis(200)));
        let cliente = Cliente::novo();
        thread::scope(|escopo| {
            for i in 0..8 {
                let (cliente, nome) = (&cliente, s.nome());
                escopo.spawn(move || {
                    let alvo = format!("/p{i}");
                    assert_eq!(
                        pedir(cliente, &nome, &alvo, SEGUNDO).unwrap(),
                        json!({"alvo": alvo})
                    );
                });
            }
        });
        assert_eq!(s.aceitas(), 8);
    }

    #[test]
    fn c6_resposta_com_connection_close_nao_guarda_a_conexao() {
        let s = servidor(|_| Acao::AnunciarQueFecha);
        let cliente = Cliente::novo();
        pedir(&cliente, &s.nome(), "/primeiro", SEGUNDO).unwrap();
        assert_eq!(guardadas(&cliente, &s.nome()), 0);
        pedir(&cliente, &s.nome(), "/segundo", SEGUNDO).unwrap();
        assert_eq!(s.aceitas(), 2);
    }

    #[test]
    fn c7_prazo_estourado_nao_guarda_a_conexao() {
        let s = servidor(|n| {
            if n == 1 {
                Acao::Atrasar(Duration::from_millis(300))
            } else {
                Acao::Responder
            }
        });
        let cliente = Cliente::novo();
        assert!(pedir(&cliente, &s.nome(), "/lento", Duration::from_millis(100)).is_err());
        assert_eq!(guardadas(&cliente, &s.nome()), 0);
        // A resposta atrasada do primeiro não chega a quem fez o segundo.
        assert_eq!(
            pedir(&cliente, &s.nome(), "/segundo", SEGUNDO).unwrap(),
            json!({"alvo": "/segundo"})
        );
        assert_eq!(s.aceitas(), 2);
    }

    #[test]
    fn c8_nome_resolvido_e_guardado() {
        let s = servidor(|_| Acao::AnunciarQueFecha);
        let cliente = Cliente::novo();
        let por_nome = format!("localhost:{}", s.endereco.port());
        pedir(&cliente, &por_nome, "/primeiro", SEGUNDO).unwrap();
        assert!(travar(&cliente.resolvidos).contains_key(&por_nome));
        // Um nome que não resolve, com o endereço já guardado: as duas conexões novas saem sem resolver.
        let inexistente = "no-que-nao-existe.invalid:7000";
        travar(&cliente.resolvidos).insert(inexistente.into(), s.endereco);
        for alvo in ["/segundo", "/terceiro"] {
            assert_eq!(
                pedir(&cliente, inexistente, alvo, SEGUNDO).unwrap(),
                json!({"alvo": alvo})
            );
        }
        assert_eq!(s.aceitas(), 3);
    }

    #[test]
    fn c9_conexao_recusada_esquece_o_endereco() {
        let sem_ninguem = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let cliente = Cliente::novo();
        let nome = "no-que-voltou.invalid:7000";
        travar(&cliente.resolvidos).insert(nome.into(), sem_ninguem);
        assert!(pedir(&cliente, nome, "/qualquer", SEGUNDO).is_err());
        assert!(!travar(&cliente.resolvidos).contains_key(nome));
    }

    #[test]
    fn c10_no_maximo_32_conexoes_ociosas_por_endereco() {
        let s = servidor(|_| Acao::Responder);
        let cliente = Cliente::novo();
        for _ in 0..40 {
            cliente.guardar(&s.nome(), TcpStream::connect(s.endereco).unwrap());
        }
        assert_eq!(guardadas(&cliente, &s.nome()), GUARDADAS_POR_ENDERECO);
    }
}
