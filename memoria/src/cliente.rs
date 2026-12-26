//! O cliente: acha o servidor do diretório ou sobe um em segundo plano, e faz pedidos à porta com o token.

use std::fs;
use std::io;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use porta::http::{self, codificar};
use serde_json::{Value, json};

use crate::diretorio::{Diretorio, PROPOSITO};
use crate::servidor::Anuncio;

/// O mais que um cliente espera o servidor que ele subiu começar a responder.
const ESPERA_PELA_SUBIDA: Duration = Duration::from_millis(4_500);
const TEMPO_DE_PEDIDO: Duration = Duration::from_secs(10);
/// Uma conferência de que o servidor anunciado responde: curta, porque o anúncio pode ser de um processo morto.
const TEMPO_DE_CONFERENCIA: Duration = Duration::from_millis(500);

pub struct Cliente {
    pub anuncio: Anuncio,
    token: String,
    http: http::Cliente,
}

impl Cliente {
    /// O servidor no ar, ou um que este cliente sobe e espera responder.
    pub fn conectar(diretorio: &Diretorio) -> io::Result<Cliente> {
        Cliente::conectar_ate(diretorio, Instant::now() + ESPERA_PELA_SUBIDA)
    }

    /// Como `conectar`, mas sem esperar além de `prazo`: o servidor subido continua subindo depois dele.
    pub fn conectar_ate(diretorio: &Diretorio, prazo: Instant) -> io::Result<Cliente> {
        if let Some(cliente) = Cliente::no_ar(diretorio, prazo) {
            return Ok(cliente);
        }
        subir_em_segundo_plano(diretorio)?;
        // Outro cliente pode ter subido o servidor ao mesmo tempo: o que vale é haver um que responda.
        while Instant::now() < prazo {
            if let Some(cliente) = Cliente::no_ar(diretorio, prazo) {
                return Ok(cliente);
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "o servidor não respondeu a tempo; veja {}",
                diretorio.log().display()
            ),
        ))
    }

    /// Um cliente do servidor que o próprio processo serve, antes de ele se anunciar.
    pub fn de_anuncio(anuncio: Anuncio, token: String) -> Cliente {
        Cliente {
            anuncio,
            token,
            http: http::Cliente::novo(),
        }
    }

    /// O servidor anunciado, se ele responde com o token deste diretório. Um anúncio deixado por processo morto não
    /// responde e conta como nenhum.
    fn no_ar(diretorio: &Diretorio, prazo: Instant) -> Option<Cliente> {
        let anuncio: Anuncio =
            serde_json::from_slice(&fs::read(diretorio.servidor()).ok()?).ok()?;
        let token = diretorio.ler_token().ok()?;
        let cliente = Cliente::de_anuncio(anuncio, token);
        let prazo = prazo.min(Instant::now() + TEMPO_DE_CONFERENCIA);
        match cliente.pedir_ate("GET", "/saude", None, prazo) {
            Ok((200, _)) => Some(cliente),
            _ => None,
        }
    }

    pub fn pedir(
        &self,
        metodo: &str,
        alvo: &str,
        corpo: Option<&Value>,
    ) -> io::Result<(u16, Value)> {
        self.pedir_com_prazo(metodo, alvo, corpo, TEMPO_DE_PEDIDO)
    }

    /// Um pedido que desiste em `prazo`.
    pub fn pedir_ate(
        &self,
        metodo: &str,
        alvo: &str,
        corpo: Option<&Value>,
        prazo: Instant,
    ) -> io::Result<(u16, Value)> {
        let restante = prazo.saturating_duration_since(Instant::now());
        if restante.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "o prazo acabou"));
        }
        self.pedir_com_prazo(metodo, alvo, corpo, restante)
    }

    fn pedir_com_prazo(
        &self,
        metodo: &str,
        alvo: &str,
        corpo: Option<&Value>,
        tempo: Duration,
    ) -> io::Result<(u16, Value)> {
        let corpo = corpo.map(serde_json::to_vec).transpose()?;
        self.http.chamar(
            &self.anuncio.endereco,
            metodo,
            alvo,
            &self.token,
            corpo.as_deref(),
            tempo,
        )
    }
}

/// Pedidos à porta da memória, pela rede ou de dentro do servidor, pela rota que monta o briefing. Um status que não é
/// 200 volta como erro, com o motivo que a porta deu.
pub trait Pedidos {
    fn pedir_json(&self, metodo: &str, alvo: &str, corpo: Option<&Value>) -> Result<Value, String>;

    /// O valor vigente de uma relação, como a porta o dá (`{"t": …, "v": …}`), ou nulo.
    fn ler(&self, entidade: &str, relacao: &str) -> Result<Value, String> {
        let resposta = self.pedir_json(
            "GET",
            &format!(
                "/ler?entidade={}&relacao={relacao}&proposito={PROPOSITO}",
                codificar(entidade, false)
            ),
            None,
        )?;
        Ok(resposta["valor"].clone())
    }

    /// As entradas dos acontecimentos destes tipos ligados às origens, até `saltos` de distância, na ordem da
    /// travessia. Os orçamentos são largos: uma lista cortada esconderia páginas sem avisar ninguém.
    fn atravessar(
        &self,
        origens: &[String],
        tipos: &[&str],
        saltos: u32,
    ) -> Result<Vec<Value>, String> {
        self.atravessar_desde(origens, tipos, saltos, None)
            .map(|(entradas, _)| entradas)
    }

    /// Como `atravessar`, só com as ligações de `desde` em diante (limite incluído), quando há `desde`: o servidor
    /// filtra, e a sessão inteira não vem para ser filtrada depois (spec 70). O segundo valor diz se o servidor cortou a
    /// travessia (`interrompida` ou `acontecimentos_cortados`): quem avança um corte sobre ela perderia o que ficou de fora.
    fn atravessar_desde(
        &self,
        origens: &[String],
        tipos: &[&str],
        saltos: u32,
        desde: Option<i64>,
    ) -> Result<(Vec<Value>, bool), String> {
        let pedido = pedido_de_travessia(origens, tipos, saltos, desde);
        let resposta = self.pedir_json("POST", "/atravessar", Some(&pedido))?;
        Ok((
            resposta["detalhe"].as_array().cloned().unwrap_or_default(),
            travessia_cortada(&resposta),
        ))
    }

    /// A entrada do acontecimento que deu o valor vigente da relação, ou nulo.
    fn por_que(&self, entidade: &str, relacao: &str) -> Result<Value, String> {
        let resposta = self.pedir_json(
            "GET",
            &format!(
                "/por-que?entidade={}&relacao={relacao}&proposito={PROPOSITO}",
                codificar(entidade, false)
            ),
            None,
        )?;
        Ok(resposta["entrada"].clone())
    }

    /// Todas as entidades da espécie, em ordem, página a página.
    fn entidades(&self, especie: &str) -> Result<Vec<String>, String> {
        let mut todas = Vec::new();
        let mut depois: Option<String> = None;
        loop {
            let mut alvo = format!("/entidades?especie={especie}&proposito={PROPOSITO}&maximo=500");
            if let Some(depois) = &depois {
                alvo.push_str(&format!("&depois={}", codificar(depois, false)));
            }
            let resposta = self.pedir_json("GET", &alvo, None)?;
            todas.extend(
                resposta["entidades"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e["entidade"].as_str().map(str::to_string)),
            );
            match resposta["proximo"].as_str() {
                Some(proximo) => depois = Some(proximo.to_string()),
                None => return Ok(todas),
            }
        }
    }
}

/// O erro de um pedido que a porta não respondeu com 200.
pub fn recusa(status: u16, resposta: &Value) -> String {
    let motivo = resposta["motivo"]
        .as_str()
        .or(resposta["erro"].as_str())
        .map_or_else(|| resposta.to_string(), str::to_string);
    format!("a memória recusou ({status}): {motivo}")
}

fn conferir((status, resposta): (u16, Value)) -> Result<Value, String> {
    if status == 200 {
        Ok(resposta)
    } else {
        Err(recusa(status, &resposta))
    }
}

impl Pedidos for Cliente {
    fn pedir_json(&self, metodo: &str, alvo: &str, corpo: Option<&Value>) -> Result<Value, String> {
        conferir(
            self.pedir(metodo, alvo, corpo)
                .map_err(|e| format!("a memória não respondeu: {e}"))?,
        )
    }
}

/// Espera, até `limite`, o leitor de vizinhança alcançar o fim do registro. A travessia lê por ele, e ele acompanha o
/// registro depois da escrita: logo depois de uma escrita confirmada, a travessia ainda pode não a ver, e numa máquina
/// carregada esse atraso passa de segundos. Devolve se alcançou; sem alcançar no limite, quem chamou segue com o que a
/// travessia tiver, como antes.
pub fn esperar_a_vizinhanca(memoria: &impl Pedidos, limite: Duration) -> bool {
    let prazo = Instant::now() + limite;
    loop {
        let alcancou = memoria
            .pedir_json("GET", "/saude", None)
            .is_ok_and(|saude| saude["atraso"]["vizinhanca"].as_u64() == Some(0));
        if alcancou {
            return true;
        }
        if Instant::now() >= prazo {
            return false;
        }
        thread::sleep(INTERVALO_DA_VIZINHANCA);
    }
}

const INTERVALO_DA_VIZINHANCA: Duration = Duration::from_millis(20);

/// Um cliente cujos pedidos desistem todos no mesmo prazo: o do hook.
pub struct ComPrazo<'a> {
    pub cliente: &'a Cliente,
    pub prazo: Instant,
}

impl Pedidos for ComPrazo<'_> {
    fn pedir_json(&self, metodo: &str, alvo: &str, corpo: Option<&Value>) -> Result<Value, String> {
        conferir(
            self.cliente
                .pedir_ate(metodo, alvo, corpo, self.prazo)
                .map_err(|e| format!("a memória não respondeu: {e}"))?,
        )
    }
}

impl Pedidos for porta::Interna<'_> {
    fn pedir_json(&self, metodo: &str, alvo: &str, corpo: Option<&Value>) -> Result<Value, String> {
        conferir(self.pedir(metodo, alvo, corpo))
    }
}

/// `memoria servir` desligado do terminal: sem stdin, stdout nem stderr, num grupo de processos próprio. O que ele
/// tiver a dizer vai ao `servidor.log`.
fn subir_em_segundo_plano(diretorio: &Diretorio) -> io::Result<()> {
    let mut comando = Command::new(std::env::current_exe()?);
    comando
        .arg("servir")
        .env("MEMORIA_DIR", &diretorio.raiz)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    desligar_do_terminal(&mut comando);
    // O filho não é esperado: ele vive além deste processo.
    comando.spawn().map(drop)
}

#[cfg(unix)]
pub(crate) fn desligar_do_terminal(comando: &mut Command) {
    use std::os::unix::process::CommandExt;
    comando.process_group(0);
}

#[cfg(windows)]
pub(crate) fn desligar_do_terminal(comando: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    comando.creation_flags(DETACHED_PROCESS);
}

/// O corpo de `/atravessar`: `desde` só entra quando há.
fn pedido_de_travessia(
    origens: &[String],
    tipos: &[&str],
    saltos: u32,
    desde: Option<i64>,
) -> Value {
    let mut pedido = json!({
        "origens": origens,
        "proposito": PROPOSITO,
        "saltos": saltos,
        "tipos": tipos,
        "detalhe": true,
        "acontecimentos": 1_000_000,
        "entidades": 1_000_000,
        "tempo_ms": 5_000,
    });
    if let Some(desde) = desde {
        pedido["desde"] = json!(desde);
    }
    pedido
}

/// Se a resposta de `/atravessar` diz que o servidor parou antes de ler tudo.
pub(crate) fn travessia_cortada(resposta: &Value) -> bool {
    !resposta["interrompida"].is_null() || resposta["acontecimentos_cortados"] == json!(true)
}

#[cfg(test)]
mod testes_da_travessia {
    use super::*;

    #[test]
    fn pedido_leva_desde_so_quando_ha() {
        let origens = ["sessao:s1".to_string()];
        let sem = pedido_de_travessia(&origens, &["observacao_registrada"], 1, None);
        assert!(sem.get("desde").is_none());
        let com = pedido_de_travessia(&origens, &["observacao_registrada"], 1, Some(123_456));
        assert_eq!(com["desde"], json!(123_456));
        assert_eq!(com["detalhe"], json!(true));
    }

    #[test]
    fn travessia_cortada_pelo_tempo_ou_pelo_limite() {
        assert!(!travessia_cortada(
            &json!({"interrompida": null, "acontecimentos_cortados": false})
        ));
        assert!(travessia_cortada(&json!({"interrompida": "tempo"})));
        assert!(travessia_cortada(&json!({"acontecimentos_cortados": true})));
    }
}
