//! A porta do ecossistema (ARQUITETURA 2): HTTP/1.1 com JSON. Autentica o participante, confere que ele escreve em
//! nome próprio (P15) e lê só com propósito concedido (P18), e entrega tudo ao único decisor.

pub mod arrendamento;
mod decisor;
pub mod http;

use std::collections::{BTreeMap, HashSet};
use std::io::{self, BufReader};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nucleo::{
    Acontecimento, Decisao, Dominio, Entrada, Inscricao, Interrupcao, Orcamento, Resultado,
    Travessia,
};
use serde::Deserialize;
use serde_json::{Value, json};

use arrendamento::{Arrendamento, ConfiguracaoDeArrendamento};
use decisor::{Abertura, INDISPONIVEL, Ordem, Papel};
use http::{Falha, Pedido};

/// O mais que um pedido de avisos espera com a conexão aberta.
const ESPERA_MAXIMA: Duration = Duration::from_secs(30);
/// Conexão parada há mais que isto é fechada.
const OCIOSIDADE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Deserialize)]
pub struct Participante {
    pub nome: String,
    #[serde(default)]
    pub propositos: HashSet<String>,
    /// Pode puxar o fluxo do registro (spec 23).
    #[serde(default)]
    pub replica: bool,
}

/// O decisor de quem esta porta é réplica, e o token com que ela puxa o fluxo.
#[derive(Clone, Debug, Deserialize)]
pub struct Origem {
    pub endereco: String,
    pub token: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Configuracao {
    pub endereco: String,
    pub diretorio: PathBuf,
    pub dominio: PathBuf,
    pub particoes: BTreeMap<String, u32>,
    /// Token -> participante.
    pub participantes: BTreeMap<String, Participante>,
    /// Com origem, esta porta é réplica: puxa o fluxo e serve leituras (spec 23).
    #[serde(default)]
    pub replica_de: Option<Origem>,
    /// Quantas réplicas precisam ter uma escrita antes de ela ser respondida como aceita (0 ou 1).
    #[serde(default)]
    pub replicas_exigidas: usize,
    /// Com arrendamento, só decide quem tem a época mais alta válida.
    #[serde(default)]
    pub arrendamento: Option<ConfiguracaoDeArrendamento>,
}

/// O que cada conexão precisa saber.
struct Contexto {
    ordens: Sender<Ordem>,
    participantes: BTreeMap<String, Participante>,
    decidindo: Arc<AtomicBool>,
    /// Para onde mandar quem escreve numa réplica.
    decisor: Option<String>,
}

impl Configuracao {
    pub fn de_arquivo(caminho: &std::path::Path) -> io::Result<Configuracao> {
        serde_json::from_slice(&std::fs::read(caminho)?).map_err(io::Error::other)
    }
}

pub struct Porta {
    endereco: SocketAddr,
    ordens: Sender<Ordem>,
    parando: Arc<AtomicBool>,
    aceitador: Option<JoinHandle<()>>,
    decisor: Option<JoinHandle<()>>,
    auxiliares: Vec<JoinHandle<()>>,
}

impl Porta {
    pub fn iniciar(configuracao: Configuracao) -> io::Result<Porta> {
        let texto = std::fs::read_to_string(&configuracao.dominio)?;
        let dominio =
            Dominio::de_json(&texto).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let replica = configuracao.replica_de.is_some();
        let papel = Papel {
            decidindo: Arc::new(AtomicBool::new(!replica)),
            pode_decidir_ate: Arc::new(AtomicI64::new(if replica { 0 } else { i64::MAX })),
            replicas_exigidas: configuracao.replicas_exigidas,
        };
        // Um decisor com arrendamento só sobe se tomar a época: dois decisores nunca aceitam ao mesmo tempo.
        let mut arrendado = None;
        if let (false, Some(arrendamento)) = (replica, &configuracao.arrendamento) {
            let tomado = arrendamento::tomar_se_livre(arrendamento)?.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "outro decisor tem o arrendamento válido",
                )
            })?;
            papel
                .pode_decidir_ate
                .store(tomado.valido_ate(), Ordering::SeqCst);
            arrendado = Some(tomado);
        }
        let abertura = Abertura {
            diretorio: configuracao.diretorio.clone(),
            dominio,
            particoes: configuracao.particoes.clone(),
            papel: papel.clone(),
        };
        let (ordens, recebidas) = mpsc::channel();
        let (pronto, aberto) = mpsc::channel();
        let decisor = thread::Builder::new()
            .name("decisor".into())
            .spawn(move || decisor::rodar(abertura, recebidas, pronto))?;
        aberto
            .recv()
            .map_err(io::Error::other)?
            .map_err(io::Error::other)?;

        let ouvinte = TcpListener::bind(&configuracao.endereco)?;
        let endereco = ouvinte.local_addr()?;
        let parando = Arc::new(AtomicBool::new(false));
        let mut auxiliares = Vec::new();
        if let Some(arrendado) = arrendado {
            let (pode, parando) = (Arc::clone(&papel.pode_decidir_ate), Arc::clone(&parando));
            auxiliares.push(
                thread::Builder::new()
                    .name("arrendamento".into())
                    .spawn(move || renovar_enquanto(arrendado, &pode, &parando))?,
            );
        }
        if let Some(origem) = configuracao.replica_de.clone() {
            let (ordens, papel, parando) = (ordens.clone(), papel.clone(), Arc::clone(&parando));
            let arrendamento = configuracao.arrendamento.clone();
            auxiliares.push(
                thread::Builder::new()
                    .name("replicador".into())
                    .spawn(move || replicar(origem, &ordens, papel, arrendamento, &parando))?,
            );
        }
        let contexto = Arc::new(Contexto {
            ordens: ordens.clone(),
            participantes: configuracao.participantes,
            decidindo: Arc::clone(&papel.decidindo),
            decisor: configuracao.replica_de.map(|o| o.endereco),
        });
        let aceitador = {
            let parando = Arc::clone(&parando);
            thread::Builder::new()
                .name("aceitador".into())
                .spawn(move || {
                    for conexao in ouvinte.incoming() {
                        if parando.load(Ordering::SeqCst) {
                            break;
                        }
                        let Ok(conexao) = conexao else { continue };
                        let contexto = Arc::clone(&contexto);
                        let _ = thread::Builder::new()
                            .name("conexao".into())
                            .spawn(move || atender_conexao(conexao, &contexto));
                    }
                })?
        };
        Ok(Porta {
            endereco,
            ordens,
            parando,
            aceitador: Some(aceitador),
            decisor: Some(decisor),
            auxiliares,
        })
    }

    pub fn endereco(&self) -> SocketAddr {
        self.endereco
    }

    /// Para de aceitar conexões; o decisor responde o que já chegou e fecha o ecossistema.
    pub fn parar(mut self) {
        self.encerrar();
    }

    /// Espera o decisor terminar (ele só termina com `parar`).
    pub fn esperar(mut self) {
        if let Some(decisor) = self.decisor.take() {
            let _ = decisor.join();
        }
    }

    fn encerrar(&mut self) {
        self.parando.store(true, Ordering::SeqCst);
        let _ = self.ordens.send(Ordem::Parar);
        let _ = TcpStream::connect(self.endereco);
        if let Some(aceitador) = self.aceitador.take() {
            let _ = aceitador.join();
        }
        for auxiliar in self.auxiliares.drain(..) {
            let _ = auxiliar.join();
        }
        if let Some(decisor) = self.decisor.take() {
            let _ = decisor.join();
        }
    }
}

impl Drop for Porta {
    fn drop(&mut self) {
        if self.decisor.is_some() {
            self.encerrar();
        }
    }
}

/// Dorme em passos curtos, para parar logo quando pedirem. Devolve se pediram para parar.
fn dormir(tempo: Duration, parando: &AtomicBool) -> bool {
    let fim = Instant::now() + tempo;
    while Instant::now() < fim {
        if parando.load(Ordering::SeqCst) {
            return true;
        }
        thread::sleep(Duration::from_millis(5).min(fim - Instant::now()));
    }
    parando.load(Ordering::SeqCst)
}

/// Renova o arrendamento até parar ou ser deposto; deposto, este processo não decide mais.
fn renovar_enquanto(mut arrendado: Arrendamento, pode: &AtomicI64, parando: &AtomicBool) {
    loop {
        if dormir(
            Duration::from_millis(arrendado.intervalo_de_renovacao_ms()),
            parando,
        ) {
            return;
        }
        match arrendado.renovar() {
            Ok(true) => pode.store(arrendado.valido_ate(), Ordering::SeqCst),
            _ => {
                pode.store(0, Ordering::SeqCst);
                return;
            }
        }
    }
}

/// A réplica puxa o fluxo de cada partição a partir do que já tem e o entrega ao decisor local. Quando a época mais
/// alta vence (o decisor de origem parou de renovar), ela toma a seguinte e passa a decidir (spec 23).
fn replicar(
    origem: Origem,
    ordens: &Sender<Ordem>,
    papel: Papel,
    arrendamento: Option<ConfiguracaoDeArrendamento>,
    parando: &AtomicBool,
) {
    const MAXIMO: usize = 1_000;
    loop {
        if parando.load(Ordering::SeqCst) {
            return;
        }
        let Ok(totais) = pedir(ordens, Ordem::Totais) else {
            return;
        };
        let mut puxadas = 0;
        for (fonte, indice, total) in totais {
            let alvo =
                format!("/fluxo?fonte={fonte}&indice={indice}&desde={total}&maximo={MAXIMO}");
            let corpo = match http::obter(
                &origem.endereco,
                &alvo,
                &origem.token,
                Duration::from_secs(2),
            ) {
                Ok((200, corpo)) => corpo,
                Ok(_) => continue,
                // O decisor não responde: as outras partições também não vão responder nesta volta.
                Err(_) => break,
            };
            let Ok(entradas) = serde_json::from_value::<Vec<Entrada>>(corpo["entradas"].clone())
            else {
                continue;
            };
            if entradas.is_empty() {
                continue;
            }
            puxadas += entradas.len();
            if pedir(ordens, |r| Ordem::Replicar(entradas, r)).is_err() {
                // Um trecho que não encaixa é puxado de novo a partir do total, na volta seguinte.
                continue;
            }
        }
        if puxadas > 0 {
            continue;
        }
        if let Some(configuracao) = &arrendamento
            && let Ok(Some(tomado)) = arrendamento::tomar_se_livre(configuracao)
        {
            papel
                .pode_decidir_ate
                .store(tomado.valido_ate(), Ordering::SeqCst);
            papel.decidindo.store(true, Ordering::SeqCst);
            renovar_enquanto(tomado, &papel.pode_decidir_ate, parando);
            return;
        }
        if dormir(Duration::from_millis(10), parando) {
            return;
        }
    }
}

fn atender_conexao(conexao: TcpStream, contexto: &Contexto) {
    let _ = conexao.set_read_timeout(Some(OCIOSIDADE));
    let _ = conexao.set_nodelay(true);
    let Ok(mut escrita) = conexao.try_clone() else {
        return;
    };
    let mut leitor = BufReader::new(conexao);
    loop {
        let (status, corpo, fechar) = match http::ler_pedido(&mut leitor) {
            Ok(pedido) => {
                let (status, corpo) = rotear(&pedido, contexto);
                (status, corpo, pedido.fechar())
            }
            Err(Falha::Fechada) | Err(Falha::Io(_)) => return,
            Err(Falha::Malformado) => (400, erro("pedido HTTP malformado"), true),
            Err(Falha::Grande) => (413, erro("corpo ou cabeçalho grande demais"), true),
        };
        if http::responder(&mut escrita, status, &corpo, fechar).is_err() || fechar {
            return;
        }
    }
}

fn erro(motivo: &str) -> Value {
    json!({"erro": motivo})
}

type Saida = (u16, Value);

/// Manda a ordem ao decisor e espera a resposta.
fn pedir<T>(
    ordens: &Sender<Ordem>,
    montar: impl FnOnce(decisor::Resposta<T>) -> Ordem,
) -> Result<T, Saida> {
    let (resposta, recebida) = mpsc::channel();
    ordens
        .send(montar(resposta))
        .map_err(|_| (503, erro("o decisor parou")))?;
    recebida
        .recv()
        .map_err(|_| (503, erro("o decisor parou")))?
        .map_err(|e| match e.strip_prefix(INDISPONIVEL) {
            Some(motivo) => (503, erro(motivo)),
            None => (500, erro(&e)),
        })
}

fn corpo<T: for<'de> Deserialize<'de>>(pedido: &Pedido) -> Result<T, Saida> {
    serde_json::from_slice(&pedido.corpo).map_err(|e| (400, erro(&format!("JSON inválido: {e}"))))
}

fn parametro<'a>(pedido: &'a Pedido, nome: &str) -> Result<&'a str, Saida> {
    pedido
        .consulta
        .get(nome)
        .map(String::as_str)
        .ok_or_else(|| (400, erro(&format!("falta o parâmetro {nome}"))))
}

fn numero<T: std::str::FromStr>(pedido: &Pedido, nome: &str, padrao: T) -> Result<T, Saida> {
    match pedido.consulta.get(nome) {
        None => Ok(padrao),
        Some(v) => v
            .parse()
            .map_err(|_| (400, erro(&format!("{nome} não é número")))),
    }
}

fn concedido(participante: &Participante, proposito: &str) -> Result<(), Saida> {
    if participante.propositos.contains(proposito) {
        Ok(())
    } else {
        Err((
            403,
            erro(&format!(
                "propósito não concedido a {}: {proposito}",
                participante.nome
            )),
        ))
    }
}

/// O inscrito é o próprio participante. A conversão é injetiva: fora de `[a-z0-9]`, cada byte vira `_` e dois dígitos
/// hexadecimais, então `agente:risco` (`agente_3arisco`) e `agente-risco` (`agente_2drisco`) não se confundem.
fn nome_do_inscrito(participante: &Participante) -> String {
    let mut nome = String::new();
    for b in participante.nome.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() {
            nome.push(b as char);
        } else {
            nome.push_str(&format!("_{b:02x}"));
        }
    }
    nome
}

fn decisao_json(decisao: &Decisao) -> Value {
    match decisao {
        Decisao::Aceita { id, efeitos } => json!({
            "aceita": true,
            "id": id,
            "efeitos": efeitos.iter().map(|(e, r, v)| json!({"entidade": e, "relacao": r, "valor": v}))
                .collect::<Vec<_>>(),
        }),
        Decisao::Recusada(r) => json!({
            "aceita": false, "regra": r.regra, "versao": r.versao, "motivo": r.motivo, "detalhes": r.detalhes,
        }),
    }
}

fn resultado_json(r: &Resultado) -> Value {
    json!({
        "entidades": r.entidades,
        "acontecimentos": r.acontecimentos,
        "acontecimentos_cortados": r.acontecimentos_cortados,
        "detalhe": r.detalhe,
        "interrompida": r.interrompida.map(|i| match i {
            Interrupcao::Tempo => "tempo",
            Interrupcao::Entidades => "entidades",
        }),
        "ultimo_salto_completo": r.ultimo_salto_completo,
        "frescor": r.frescor.iter().map(|((fonte, indice), m)| json!({
            "fonte": fonte, "indice": indice, "posicao": m.posicao, "instante": m.instante,
        })).collect::<Vec<_>>(),
    })
}

#[derive(Deserialize)]
struct PedidoDeTravessia {
    origem: String,
    proposito: String,
    saltos: Option<u32>,
    tempo_ms: Option<u64>,
    entidades: Option<usize>,
    acontecimentos: Option<usize>,
    desde: Option<i64>,
    ate: Option<i64>,
    #[serde(default)]
    detalhe: bool,
}

fn rotear(pedido: &Pedido, contexto: &Contexto) -> Saida {
    match responder(pedido, contexto) {
        Ok(saida) | Err(saida) => saida,
    }
}

fn responder(pedido: &Pedido, contexto: &Contexto) -> Result<Saida, Saida> {
    let ordens = &contexto.ordens;
    let participantes = &contexto.participantes;
    let rotas = [
        "/fluxo",
        "/escrever",
        "/lote",
        "/ler",
        "/por-que",
        "/atravessar",
        "/inscrever",
        "/avisos",
        "/saude",
    ];
    if !rotas.contains(&pedido.caminho.as_str()) {
        return Err((404, erro("rota desconhecida")));
    }
    let participante = pedido
        .cabecalhos
        .get("authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(|token| participantes.get(token.trim()))
        .ok_or((401, erro("participante não identificado")))?;
    let escreve = matches!(pedido.caminho.as_str(), "/escrever" | "/lote");
    if escreve && !contexto.decidindo.load(Ordering::SeqCst) {
        return Err((
            421,
            json!({"erro": "esta porta é réplica: escreva no decisor", "decisor": contexto.decisor}),
        ));
    }
    match (pedido.metodo.as_str(), pedido.caminho.as_str()) {
        ("POST", "/escrever") => {
            let acontecimento: Acontecimento = corpo(pedido)?;
            let decisoes = escrever(ordens, participante, vec![acontecimento])?;
            let status = if decisoes[0].aceita() { 200 } else { 422 };
            Ok((status, decisao_json(&decisoes[0])))
        }
        ("POST", "/lote") => {
            let lote: Vec<Acontecimento> = corpo(pedido)?;
            let decisoes = escrever(ordens, participante, lote)?;
            Ok((
                200,
                Value::Array(decisoes.iter().map(decisao_json).collect()),
            ))
        }
        ("GET", "/ler") => {
            concedido(participante, parametro(pedido, "proposito")?)?;
            let (e, r) = (
                parametro(pedido, "entidade")?.to_string(),
                parametro(pedido, "relacao")?.to_string(),
            );
            let Some(ate) = pedido.consulta.get("ate").cloned() else {
                let valor = pedir(ordens, |resposta| Ordem::Ler(e, r, resposta))?;
                return Ok((200, json!({"valor": valor})));
            };
            // Ler pelo menos até a própria escrita (ARQUITETURA 11): espera a posição, nunca devolve valor velho.
            let esperar =
                Duration::from_millis(numero(pedido, "esperar", 1_000u64)?).min(ESPERA_MAXIMA);
            let prazo = Instant::now() + esperar;
            match pedir(ordens, |resposta| Ordem::LerAte(e, r, ate, prazo, resposta))? {
                Ok(valor) => Ok((200, json!({"valor": valor}))),
                Err(posicao) => Err((
                    504,
                    json!({"erro": "a posição pedida não chegou no prazo", "posicao": posicao}),
                )),
            }
        }
        ("GET", "/por-que") => {
            concedido(participante, parametro(pedido, "proposito")?)?;
            let (e, r) = (
                parametro(pedido, "entidade")?.to_string(),
                parametro(pedido, "relacao")?.to_string(),
            );
            let entrada = pedir(ordens, |resposta| Ordem::PorQue(e, r, resposta))?;
            Ok((200, json!({"entrada": entrada})))
        }
        ("POST", "/atravessar") => {
            let p: PedidoDeTravessia = corpo(pedido)?;
            concedido(participante, &p.proposito)?;
            let padrao = Orcamento::default();
            let travessia = Travessia {
                origem: p.origem,
                proposito: p.proposito,
                orcamento: Orcamento {
                    tempo: p.tempo_ms.map_or(padrao.tempo, Duration::from_millis),
                    saltos: p.saltos.unwrap_or(padrao.saltos),
                    entidades: p.entidades.unwrap_or(padrao.entidades),
                    acontecimentos: p.acontecimentos.unwrap_or(padrao.acontecimentos),
                },
                desde: p.desde,
                ate: p.ate,
                detalhe: p.detalhe,
            };
            let resultado = pedir(ordens, |resposta| Ordem::Atravessar(travessia, resposta))?;
            Ok((200, resultado_json(&resultado)))
        }
        ("POST", "/inscrever") => {
            let inscricao: Inscricao = corpo(pedido)?;
            concedido(participante, &inscricao.proposito)?;
            let nome = nome_do_inscrito(participante);
            pedir(ordens, |resposta| {
                Ordem::Inscrever(nome.clone(), inscricao, resposta)
            })
            .map_err(|(_, e)| (400, e))?;
            Ok((200, json!({"inscrito": nome})))
        }
        ("GET", "/avisos") => {
            let desde = numero(pedido, "desde", 0u64)?;
            let maximo = numero(pedido, "maximo", 1_000usize)?;
            let esperar =
                Duration::from_millis(numero(pedido, "esperar", 0u64)?).min(ESPERA_MAXIMA);
            let nome = nome_do_inscrito(participante);
            let prazo = Instant::now() + esperar;
            let avisos = pedir(ordens, |resposta| {
                Ordem::Avisos(nome, desde, maximo, prazo, resposta)
            })?;
            Ok((200, json!({"avisos": avisos})))
        }
        ("GET", "/saude") => Ok((200, pedir(ordens, Ordem::Saude)?)),
        ("GET", "/fluxo") => {
            if !participante.replica {
                return Err((403, erro(&format!("{} não é réplica", participante.nome))));
            }
            let fonte = parametro(pedido, "fonte")?.to_string();
            let indice = numero(pedido, "indice", 0u32)?;
            let desde = numero(pedido, "desde", 0u64)?;
            let maximo = numero(pedido, "maximo", 1_000usize)?.min(10_000);
            let entradas = pedir(ordens, |resposta| {
                Ordem::Fluxo(fonte, indice, desde, maximo, resposta)
            })
            .map_err(|(_, e)| (400, e))?;
            Ok((200, json!({"entradas": entradas})))
        }
        _ => Err((405, erro("método não permitido nesta rota"))),
    }
}

/// Ninguém escreve em nome de outro (P15): o autor de cada acontecimento é o participante autenticado.
fn escrever(
    ordens: &Sender<Ordem>,
    participante: &Participante,
    lote: Vec<Acontecimento>,
) -> Result<Vec<Decisao>, Saida> {
    if let Some(alheio) = lote.iter().find(|a| a.autor != participante.nome) {
        return Err((
            403,
            erro(&format!(
                "{} não escreve em nome de {}",
                participante.nome, alheio.autor
            )),
        ));
    }
    if lote.is_empty() {
        return Ok(Vec::new());
    }
    pedir(ordens, |resposta| Ordem::Escrever(lote, resposta))
}
