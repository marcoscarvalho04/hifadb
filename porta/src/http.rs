//! O mínimo de HTTP/1.1 que a porta fala: pedido com `Content-Length`, resposta JSON, conexão mantida.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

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

fn linha(leitor: &mut BufReader<TcpStream>, lidos: &mut usize) -> Result<String, Falha> {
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
    let (caminho, consulta) = alvo.split_once('?').unwrap_or((alvo, ""));
    let mut pares = BTreeMap::new();
    for par in consulta.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = par.split_once('=').unwrap_or((par, ""));
        pares.insert(
            decodificar(k).ok_or(Falha::Malformado)?,
            decodificar(v).ok_or(Falha::Malformado)?,
        );
    }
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
        caminho: decodificar(caminho).ok_or(Falha::Malformado)?,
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
    let conexao = if fechar { "close" } else { "keep-alive" };
    let mut saida = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: {conexao}\r\n\r\n",
        razao(status),
        corpo.len()
    )
    .into_bytes();
    saida.extend_from_slice(&corpo);
    fluxo.write_all(&saida)?;
    fluxo.flush()
}

/// Cliente mínimo, para a réplica puxar o fluxo: um GET com o token, conexão fechada no fim.
pub fn obter(
    endereco: &str,
    alvo: &str,
    token: &str,
    tempo: std::time::Duration,
) -> io::Result<(u16, Value)> {
    chamar(endereco, "GET", alvo, token, None, tempo)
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

fn codificar(texto: &str, caminho: bool) -> String {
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
const ESPERA_PARA_CONECTAR: std::time::Duration = std::time::Duration::from_millis(250);

/// O endereço de rede de `endereco` (`host:porta`), em até `prazo`. A biblioteca padrão não tem prazo para resolver
/// nomes: a resolução roda numa thread à parte, que termina sozinha quando o sistema responde.
fn resolver(endereco: &str, prazo: std::time::Duration) -> io::Result<std::net::SocketAddr> {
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

/// Um pedido com o token e, se houver, um corpo JSON; conexão fechada no fim. Devolve o status e o corpo.
pub fn chamar(
    endereco: &str,
    metodo: &str,
    alvo: &str,
    token: &str,
    corpo: Option<&[u8]>,
    tempo: std::time::Duration,
) -> io::Result<(u16, Value)> {
    // Prazo curto para achar o nó e conectar: um nome que não resolve (o container parado) pode levar segundos para
    // falhar, e um endereço sem ninguém ouvindo também.
    let prazo = tempo.min(ESPERA_PARA_CONECTAR);
    let alvo_de_rede = resolver(endereco, prazo)?;
    let mut conexao = TcpStream::connect_timeout(&alvo_de_rede, prazo)?;
    conexao.set_nodelay(true)?;
    conexao.set_read_timeout(Some(tempo))?;
    conexao.set_write_timeout(Some(tempo))?;
    let corpo = corpo.unwrap_or_default();
    let mut saida = format!(
        "{metodo} {alvo} HTTP/1.1\r\nHost: no\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        corpo.len()
    )
    .into_bytes();
    saida.extend_from_slice(corpo);
    conexao.write_all(&saida)?;
    let mut bytes = Vec::new();
    conexao.read_to_end(&mut bytes)?;
    let fim = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "resposta sem cabeçalho"))?;
    let cabecalho = String::from_utf8_lossy(&bytes[..fim]);
    let status = cabecalho
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "resposta sem status"))?;
    let corpo = serde_json::from_slice(&bytes[fim + 4..]).unwrap_or(Value::Null);
    Ok((status, corpo))
}
