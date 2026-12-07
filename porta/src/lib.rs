//! A porta do ecossistema (ARQUITETURA 2): HTTP/1.1 com JSON. Autentica o participante, confere que ele escreve em
//! nome próprio (P15) e lê só com propósito concedido (P18), e entrega tudo ao único decisor.

pub mod arrendamento;
mod decisor;
pub mod http;
mod leitores;
mod malha;
pub mod nos;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, BufReader};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nucleo::dominio::FONTE_DO_CARTORIO;
use nucleo::{
    Acontecimento, Cartorio, Decisao, Dominio, Encaminhador, Entrada, Inscricao, Interrupcao,
    Orcamento, Recusa, Resultado, Travessia, indice_da_particao, particao_do_acontecimento,
};
use serde::Deserialize;
use serde_json::{Value, json};

use arrendamento::{Arrendamento, Candidata, ConfiguracaoDeArrendamento};
use decisor::{Abertura, INDISPONIVEL, INTERVALO_DOS_LEITORES, Ordem, Papel, PedidoDeFluxo};
use http::{Falha, Pedido};
use leitores::{Leitores, Leitura};
use malha::Malha;
use nos::{Mapa, Nos, ParticaoId};

/// O mais que um pedido de avisos espera com a conexão aberta.
const ESPERA_MAXIMA: Duration = Duration::from_secs(30);
/// Conexão parada há mais que isto é fechada.
const OCIOSIDADE: Duration = Duration::from_secs(60);
/// O mais que um pedido levado a outro nó espera a resposta: cobre a espera de avisos e a da réplica.
const ESPERA_DE_OUTRO_NO: Duration = Duration::from_secs(40);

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
    /// Com nós, esta porta decide só as partições que o mapa lhe dá e leva o resto ao nó dono (spec 25).
    #[serde(default)]
    pub nos: Option<Nos>,
}

/// O que cada conexão precisa saber.
struct Contexto {
    ordens: Sender<Ordem>,
    /// A thread da vizinhança e dos avisos (spec 28).
    leituras: Sender<Leitura>,
    participantes: BTreeMap<String, Participante>,
    decidindo: Arc<AtomicBool>,
    /// Para onde mandar quem escreve numa réplica.
    decisor: Option<String>,
    dominio: Dominio,
    mapa: Mapa,
    /// O que o encaminhador ainda não leu, contado pela thread dele a cada volta.
    atraso_do_encaminhador: AtomicU64,
    /// As conexões guardadas com os outros nós (spec 32).
    cliente: Arc<http::Cliente>,
    atendidas: Arc<Atendidas>,
}

/// As conexões que este nó atende. Ao parar, ele as fecha: um nó parado não responde mais por uma conexão que outro
/// nó guardou, e quem a guardou vê o fechamento antes de reusá-la (spec 32).
#[derive(Default)]
struct Atendidas {
    parando: AtomicBool,
    proxima: AtomicU64,
    abertas: Mutex<HashMap<u64, TcpStream>>,
}

impl Atendidas {
    fn abertas(&self) -> MutexGuard<'_, HashMap<u64, TcpStream>> {
        self.abertas.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registra a conexão; `None` se o nó já está parando.
    fn abrir(&self, conexao: &TcpStream) -> Option<u64> {
        let copia = conexao.try_clone().ok()?;
        let mut abertas = self.abertas();
        if self.parando.load(Ordering::SeqCst) {
            return None;
        }
        let id = self.proxima.fetch_add(1, Ordering::SeqCst);
        abertas.insert(id, copia);
        Some(id)
    }

    fn fechar(&self, id: u64) {
        self.abertas().remove(&id);
    }

    fn fechar_todas(&self) {
        let mut abertas = self.abertas();
        self.parando.store(true, Ordering::SeqCst);
        for (_, conexao) in abertas.drain() {
            let _ = conexao.shutdown(Shutdown::Both);
        }
    }
}

/// Quem fez o pedido: um participante, ou outro nó trazendo o pedido de um participante já conferido.
enum Quem<'a> {
    Participante(&'a Participante),
    No,
}

impl Configuracao {
    pub fn de_arquivo(caminho: &std::path::Path) -> io::Result<Configuracao> {
        serde_json::from_slice(&std::fs::read(caminho)?).map_err(io::Error::other)
    }
}

pub struct Porta {
    endereco: SocketAddr,
    ordens: Sender<Ordem>,
    leituras: Sender<Leitura>,
    parando: Arc<AtomicBool>,
    atendidas: Arc<Atendidas>,
    aceitador: Option<JoinHandle<()>>,
    decisor: Option<JoinHandle<()>>,
    auxiliares: Vec<JoinHandle<()>>,
}

impl Porta {
    pub fn iniciar(configuracao: Configuracao) -> io::Result<Porta> {
        let texto = std::fs::read_to_string(&configuracao.dominio)?;
        let dominio =
            Dominio::de_json(&texto).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let mapa = Mapa::novo(configuracao.nos.as_ref(), &configuracao.particoes)?;
        let replica = configuracao.replica_de.is_some();
        let papel = Papel {
            decidindo: Arc::new(AtomicBool::new(!replica)),
            pode_decidir_ate: Arc::new(AtomicI64::new(if replica { 0 } else { i64::MAX })),
            replicas_exigidas: configuracao.replicas_exigidas,
        };
        // Um decisor com arrendamento só sobe se tomar a época: dois decisores nunca aceitam ao mesmo tempo.
        let candidata = configuracao
            .arrendamento
            .as_ref()
            .map(Candidata::nova)
            .transpose()?;
        let parando = Arc::new(AtomicBool::new(false));
        // Se a porta não terminar de subir, a renovação para: um processo que não subiu não segura a época.
        let mut desistir = Desistir(Some(Arc::clone(&parando)));
        let mut auxiliares = Vec::new();
        if let (false, Some(candidata)) = (replica, &candidata) {
            let tomado = candidata.tomar_se_livre()?.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "outro decisor tem o arrendamento válido",
                )
            })?;
            papel
                .pode_decidir_ate
                .store(tomado.valido_ate(), Ordering::SeqCst);
            eprintln!("arrendamento: tomou a época {}", tomado.epoca);
            // A renovação começa já: abrir o ecossistema pode levar parte da validade, e cada renovação no GCS é
            // uma ida pela rede (spec 33).
            let (pode, parando) = (Arc::clone(&papel.pode_decidir_ate), Arc::clone(&parando));
            auxiliares.push(
                thread::Builder::new()
                    .name("arrendamento".into())
                    .spawn(move || renovar_enquanto(tomado, &pode, &parando))?,
            );
        }
        // O canal dos leitores existe antes do decisor, que os acorda a cada escrita (spec 35).
        let (leituras, para_os_leitores) = mpsc::channel();
        let abertura = Abertura {
            leitores: leituras.clone(),
            diretorio: configuracao.diretorio.clone(),
            dominio: dominio.clone(),
            particoes: configuracao.particoes.clone(),
            locais: mapa.locais(),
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
        let cliente = Arc::new(http::Cliente::novo());
        let atendidas = Arc::new(Atendidas::default());
        if let Some(origem) = configuracao.replica_de.clone() {
            let (ordens, papel, parando) = (ordens.clone(), papel.clone(), Arc::clone(&parando));
            let cliente = Arc::clone(&cliente);
            let candidata = candidata.clone();
            auxiliares.push(
                thread::Builder::new()
                    .name("replicador".into())
                    .spawn(move || {
                        replicar(&cliente, origem, &ordens, papel, candidata, &parando)
                    })?,
            );
        }
        let contexto = Arc::new(Contexto {
            ordens: ordens.clone(),
            leituras: leituras.clone(),
            participantes: configuracao.participantes,
            decidindo: Arc::clone(&papel.decidindo),
            decisor: configuracao.replica_de.map(|o| o.endereco),
            dominio,
            mapa,
            atraso_do_encaminhador: AtomicU64::new(0),
            cliente,
            atendidas: Arc::clone(&atendidas),
        });
        let todas = Malha::nova(
            Arc::clone(&contexto),
            configuracao.diretorio.clone(),
            contexto.mapa.todas(),
        );
        let leitores = Leitores::abrir(todas)?;
        auxiliares.push(
            thread::Builder::new()
                .name("leitores".into())
                .spawn(move || leitores.rodar(para_os_leitores))?,
        );
        let expedidor = Expedidor::abrir(&contexto, &configuracao.diretorio)?;
        {
            let (contexto, papel, parando) =
                (Arc::clone(&contexto), papel.clone(), Arc::clone(&parando));
            auxiliares.push(
                thread::Builder::new()
                    .name("expedidor".into())
                    .spawn(move || expedidor.rodar(&contexto, &papel, &parando))?,
            );
        }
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
                        // Registrada aqui, e não na thread dela: depois que o aceitador termina, toda conexão
                        // aceita está entre as que `encerrar` fecha.
                        let Some(id) = contexto.atendidas.abrir(&conexao) else {
                            break;
                        };
                        let iniciada = thread::Builder::new().name("conexao".into()).spawn({
                            let contexto = Arc::clone(&contexto);
                            move || {
                                atender_conexao(conexao, &contexto);
                                contexto.atendidas.fechar(id);
                            }
                        });
                        if iniciada.is_err() {
                            contexto.atendidas.fechar(id);
                        }
                    }
                })?
        };
        desistir.0 = None;
        Ok(Porta {
            endereco,
            ordens,
            leituras,
            parando,
            atendidas,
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
        let _ = self.leituras.send(Leitura::Parar);
        let _ = TcpStream::connect(self.endereco);
        if let Some(aceitador) = self.aceitador.take() {
            let _ = aceitador.join();
        }
        self.atendidas.fechar_todas();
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

/// Os leitores que escrevem em partições que podem estar em outro nó: o encaminhador, que lê as partições daqui, e
/// o cartório, que lê todas e roda só no nó dono de `cartorio/p0` (spec 26). Ficam fora da thread do decisor, porque
/// esperam a rede.
struct Expedidor {
    locais: Malha,
    encaminhador: Encaminhador,
    cartorio: Option<(Malha, Cartorio)>,
}

impl Expedidor {
    fn abrir(contexto: &Arc<Contexto>, diretorio: &std::path::Path) -> io::Result<Expedidor> {
        let mapa = &contexto.mapa;
        let locais = Malha::nova(
            Arc::clone(contexto),
            diretorio.to_path_buf(),
            mapa.locais().into_iter().collect(),
        );
        let encaminhador = Encaminhador::abrir(&locais)?;
        let dono_do_cartorio = (FONTE_DO_CARTORIO.to_string(), 0);
        let cartorio = if !contexto.dominio.acordos.is_empty()
            && mapa.totais().contains_key(FONTE_DO_CARTORIO)
            && mapa.local(&dono_do_cartorio)
        {
            let todas = Malha::nova(Arc::clone(contexto), diretorio.to_path_buf(), mapa.todas());
            let cartorio = Cartorio::abrir(&todas)?;
            Some((todas, cartorio))
        } else {
            None
        };
        Ok(Expedidor {
            locais,
            encaminhador,
            cartorio,
        })
    }

    /// Anda a cada intervalo, só enquanto este processo decide. Um erro (um nó que não responde) deixa a posição na
    /// última confirmada, e o trecho é entregue de novo na volta seguinte.
    fn rodar(mut self, contexto: &Contexto, papel: &Papel, parando: &AtomicBool) {
        while !dormir(INTERVALO_DOS_LEITORES, parando) {
            if !papel.pode_decidir() {
                continue;
            }
            let _ = self
                .encaminhador
                .processar_pendentes(&mut self.locais, 10_000);
            contexto
                .atraso_do_encaminhador
                .store(self.encaminhador.atraso(&self.locais), Ordering::SeqCst);
            if let Some((todas, cartorio)) = &mut self.cartorio {
                let _ = cartorio.processar_pendentes(todas, 10_000);
            }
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

/// Para as threads já iniciadas se `iniciar` não chegar ao fim.
struct Desistir(Option<Arc<AtomicBool>>);

impl Drop for Desistir {
    fn drop(&mut self) {
        if let Some(parando) = &self.0 {
            parando.store(true, Ordering::SeqCst);
        }
    }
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
            Ok(false) => {
                pode.store(0, Ordering::SeqCst);
                eprintln!(
                    "arrendamento: deposto da época {} (válida até {}, agora {})",
                    arrendado.epoca,
                    arrendado.valido_ate(),
                    arrendamento::agora_ms()
                );
                // Uma pausa longa (a máquina parada, o disco lento) depõe sem que ninguém assuma: sem retomar,
                // ninguém decidiria mais.
                match retomar(&arrendado, parando) {
                    Some(retomado) => {
                        eprintln!("arrendamento: retomou na época {}", retomado.epoca);
                        pode.store(retomado.valido_ate(), Ordering::SeqCst);
                        arrendado = retomado;
                    }
                    None => return,
                }
            }
            // Uma falha passageira (o GCS fora por um instante) não depõe: a validade que já havia continua
            // limitando quando se decide, e a volta seguinte tenta de novo (spec 33).
            Err(e) => eprintln!(
                "arrendamento: a renovação da época {} falhou: {e}",
                arrendado.epoca
            ),
        }
    }
}

/// Espera a época de quem foi deposto vencer e toma a seguinte. `None` se outra dona assumiu, ou ao parar.
fn retomar(deposto: &Arrendamento, parando: &AtomicBool) -> Option<Arrendamento> {
    loop {
        match deposto.retomar() {
            Ok(Some(retomado)) => return Some(retomado),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                eprintln!("arrendamento: não retoma: {e}");
                return None;
            }
            // A época ainda vale, outra dona ganhou a corrida pela seguinte, ou o registro falhou por um instante:
            // a volta seguinte decide.
            Ok(None) | Err(_) => {}
        }
        if dormir(
            Duration::from_millis(deposto.intervalo_de_renovacao_ms()),
            parando,
        ) {
            return None;
        }
    }
}

/// O mais que um pedido de fluxo espera entrada nova (spec 34).
const ESPERA_MAXIMA_DO_FLUXO_MS: u64 = 5_000;
/// Quanto cada puxador da réplica pede para esperar.
const ESPERA_DO_PUXADOR: Duration = Duration::from_secs(1);

/// A réplica puxa o fluxo do decisor de origem, uma thread por partição, e o entrega ao decisor local. Cada pedido fica
/// aberto lá até haver entrada nova (spec 34). Quando a época mais alta vence (o decisor de origem parou de renovar) e
/// todos os puxadores estão em dia, ela toma a seguinte e passa a decidir (spec 23).
fn replicar(
    cliente: &http::Cliente,
    origem: Origem,
    ordens: &Sender<Ordem>,
    papel: Papel,
    candidata: Option<Arc<Candidata>>,
    parando: &AtomicBool,
) {
    let Ok(particoes) = pedir(ordens, Ordem::Totais) else {
        return;
    };
    // Em dia: o último pedido do puxador voltou vazio ou falhou.
    let em_dia: Vec<AtomicBool> = particoes.iter().map(|_| AtomicBool::new(false)).collect();
    let parar_de_puxar = AtomicBool::new(false);
    thread::scope(|escopo| {
        for ((fonte, indice, _), em_dia) in particoes.iter().zip(&em_dia) {
            let (origem, parar) = (&origem, &parar_de_puxar);
            let puxador = thread::Builder::new()
                .name("puxador".into())
                .spawn_scoped(escopo, move || {
                    puxar(cliente, origem, ordens, (fonte, *indice), em_dia, parar)
                });
            if puxador.is_err() {
                parar_de_puxar.store(true, Ordering::SeqCst);
                return;
            }
        }
        // A réplica olha o arrendamento a cada intervalo de renovação, e não a cada volta: no GCS, cada olhada é uma
        // listagem paga e limitada (spec 33).
        let mut proxima_olhada = Instant::now();
        loop {
            if dormir(Duration::from_millis(10), parando) {
                parar_de_puxar.store(true, Ordering::SeqCst);
                return;
            }
            let todos_em_dia = em_dia.iter().all(|e| e.load(Ordering::SeqCst));
            let olhar = candidata
                .as_ref()
                .filter(|_| todos_em_dia && Instant::now() >= proxima_olhada);
            if let Some(candidata) = olhar {
                proxima_olhada = Instant::now() + Duration::from_millis(candidata.intervalo_ms());
            }
            // A réplica sucede um decisor: sem época nenhuma, ele ainda não subiu, e ela espera (spec 29). Assumir
            // aqui deixaria o decisor, que sobe depois, sem poder decidir.
            if let Some(candidata) = olhar
                && matches!(candidata.mais_alta(), Ok(Some(_)))
                && let Ok(Some(tomado)) = candidata.tomar_se_livre()
            {
                papel
                    .pode_decidir_ate
                    .store(tomado.valido_ate(), Ordering::SeqCst);
                // Daqui em diante, o decisor local recusa o que um puxador ainda traga (spec 34).
                papel.decidindo.store(true, Ordering::SeqCst);
                parar_de_puxar.store(true, Ordering::SeqCst);
                eprintln!("arrendamento: a réplica assumiu a época {}", tomado.epoca);
                renovar_enquanto(tomado, &papel.pode_decidir_ate, parando);
                return;
            }
        }
    });
}

/// Puxa uma partição até `parar`: cada pedido parte do total que o decisor local já tem, e conta como cópia.
fn puxar(
    cliente: &http::Cliente,
    origem: &Origem,
    ordens: &Sender<Ordem>,
    (fonte, indice): (&str, u32),
    em_dia: &AtomicBool,
    parar: &AtomicBool,
) {
    const MAXIMO: usize = 1_000;
    while !parar.load(Ordering::SeqCst) {
        let Ok(totais) = pedir(ordens, Ordem::Totais) else {
            return;
        };
        let Some(total) = totais
            .into_iter()
            .find(|(f, i, _)| f == fonte && *i == indice)
            .map(|(_, _, total)| total)
        else {
            return;
        };
        let alvo = format!(
            "/fluxo?fonte={fonte}&indice={indice}&desde={total}&maximo={MAXIMO}&esperar={}",
            ESPERA_DO_PUXADOR.as_millis()
        );
        let resposta = cliente.chamar(
            &origem.endereco,
            "GET",
            &alvo,
            &origem.token,
            None,
            ESPERA_DO_PUXADOR + Duration::from_secs(2),
        );
        let entradas = match resposta {
            Ok((200, corpo)) => serde_json::from_value::<Vec<Entrada>>(corpo["entradas"].clone())
                .unwrap_or_default(),
            // O decisor de origem não responde, ou recusa: nada a puxar agora.
            _ => {
                em_dia.store(true, Ordering::SeqCst);
                if dormir(Duration::from_millis(50), parar) {
                    return;
                }
                continue;
            }
        };
        if entradas.is_empty() {
            em_dia.store(true, Ordering::SeqCst);
            continue;
        }
        em_dia.store(false, Ordering::SeqCst);
        // Um trecho que não encaixa é puxado de novo a partir do total, na volta seguinte.
        let _ = pedir(ordens, |r| Ordem::Replicar(entradas, r));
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
            // Parando, o nó não responde: quem chamou leva o pedido à réplica (spec 32).
            Ok(_) if contexto.atendidas.parando.load(Ordering::SeqCst) => return,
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

/// Manda a ordem à thread dona (o decisor ou os leitores) e espera a resposta.
fn pedir<O, T>(
    ordens: &Sender<O>,
    montar: impl FnOnce(decisor::Resposta<T>) -> O,
) -> Result<T, Saida> {
    let (resposta, recebida) = mpsc::channel();
    ordens
        .send(montar(resposta))
        .map_err(|_| (503, erro("a porta está parando")))?;
    recebida
        .recv()
        .map_err(|_| (503, erro("a porta está parando")))?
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

/// O token do pedido: o de um participante, ou o dos nós.
fn autenticar<'a>(pedido: &Pedido, contexto: &'a Contexto) -> Result<Quem<'a>, Saida> {
    let token = pedido
        .cabecalhos
        .get("authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .ok_or((401, erro("participante não identificado")))?;
    if contexto.mapa.e_token_dos_nos(token) {
        return Ok(Quem::No);
    }
    contexto
        .participantes
        .get(token)
        .map(Quem::Participante)
        .ok_or((401, erro("participante não identificado")))
}

impl Quem<'_> {
    /// P18: o participante só lê com propósito concedido; o nó que trouxe o pedido já conferiu.
    fn concedido(&self, proposito: &str) -> Result<(), Saida> {
        match self {
            Quem::Participante(participante) => concedido(participante, proposito),
            Quem::No => Ok(()),
        }
    }

    /// As rotas que falam do próprio participante (inscrição, avisos, fluxo) não se levam a outro nó.
    fn participante(&self) -> Result<&Participante, Saida> {
        match self {
            Quem::Participante(participante) => Ok(participante),
            Quem::No => Err((403, erro("rota de participante, não de nó"))),
        }
    }
}

/// A partição dona do estado de (entidade, relação): a da entidade, na fonte dona da relação.
fn particao_da_leitura(
    contexto: &Contexto,
    entidade: &str,
    relacao: &str,
) -> Result<ParticaoId, Saida> {
    let relacao = contexto
        .dominio
        .relacoes
        .get(relacao)
        .ok_or_else(|| (400, erro(&format!("relação desconhecida: {relacao}"))))?;
    let total = contexto
        .mapa
        .totais()
        .get(&relacao.dona)
        .copied()
        .unwrap_or(0);
    if total == 0 {
        return Err((
            400,
            erro(&format!("a fonte {} não tem partições", relacao.dona)),
        ));
    }
    Ok((relacao.dona.clone(), indice_da_particao(entidade, total)))
}

/// Outro nó trouxe um pedido a quem não é dono: o mapa dele difere deste. O pedido para aqui, sem andar em círculo.
fn nao_e_daqui(contexto: &Contexto, particao: &ParticaoId) -> Saida {
    let dono = contexto.mapa.dono(particao);
    (
        421,
        json!({"erro": format!("a partição {}/p{} é do nó {dono}", particao.0, particao.1), "no": dono}),
    )
}

/// Chama o nó `no` com o token dos nós, pelos endereços do mapa, na ordem (spec 29). Um endereço sem ninguém ouvindo
/// é pulado, e uma réplica também: ela responde 421 com o endereço do decisor. O primeiro que responde de outro jeito
/// dá a resposta. Se nenhum responde, volta a última falha.
fn chamar_no(
    contexto: &Contexto,
    no: &str,
    metodo: &str,
    alvo: &str,
    corpo: Option<&[u8]>,
    tempo: Duration,
) -> io::Result<(u16, Value)> {
    let token = contexto
        .mapa
        .token()
        .expect("só há outro nó quando há token dos nós");
    let mut ultima = None;
    for endereco in contexto.mapa.enderecos(no) {
        match contexto
            .cliente
            .chamar(endereco, metodo, alvo, token, corpo, tempo)
        {
            Ok((421, resposta)) if resposta.get("decisor").is_some() => {
                ultima = Some(Ok((421, resposta)));
            }
            Ok(resposta) => return Ok(resposta),
            Err(e) => ultima = Some(Err(e)),
        }
    }
    ultima.unwrap_or_else(|| Err(io::Error::other(format!("o nó {no} não tem endereço"))))
}

/// Leva o pedido ao nó `no` e devolve a resposta de lá. Sai da thread da conexão: a do decisor nunca espera a rede.
fn levar(contexto: &Contexto, no: &str, metodo: &str, alvo: &str, corpo: Option<&[u8]>) -> Saida {
    match chamar_no(contexto, no, metodo, alvo, corpo, ESPERA_DE_OUTRO_NO) {
        // Só réplicas responderam: o nó está sem decisor agora (a troca ainda não terminou).
        Ok((421, _)) => (
            503,
            json!({"erro": format!("o nó {no} está sem decisor agora"), "no": no}),
        ),
        Ok(resposta) => resposta,
        Err(e) => (
            503,
            json!({"erro": format!("o nó {no} não respondeu: {e}"), "no": no}),
        ),
    }
}

/// Se a partição é de outro nó, a resposta de lá; se é daqui, `None`.
fn em_outro_no(
    pedido: &Pedido,
    contexto: &Contexto,
    quem: &Quem,
    particao: &ParticaoId,
) -> Result<Option<Saida>, Saida> {
    if contexto.mapa.local(particao) {
        return Ok(None);
    }
    if matches!(quem, Quem::No) {
        return Err(nao_e_daqui(contexto, particao));
    }
    let dono = contexto.mapa.dono(particao);
    Ok(Some(levar(
        contexto,
        dono,
        &pedido.metodo,
        &http::alvo(pedido),
        None,
    )))
}

fn responder(pedido: &Pedido, contexto: &Contexto) -> Result<Saida, Saida> {
    let ordens = &contexto.ordens;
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
    let quem = autenticar(pedido, contexto)?;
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
            let decisao = escrever(contexto, &quem, vec![acontecimento])?
                .pop()
                .expect("uma decisão por acontecimento");
            let status = if decisao["aceita"] == json!(true) {
                200
            } else {
                422
            };
            Ok((status, decisao))
        }
        ("POST", "/lote") => {
            let lote: Vec<Acontecimento> = corpo(pedido)?;
            Ok((200, Value::Array(escrever(contexto, &quem, lote)?)))
        }
        ("GET", "/ler") => {
            quem.concedido(parametro(pedido, "proposito")?)?;
            let (e, r) = (
                parametro(pedido, "entidade")?.to_string(),
                parametro(pedido, "relacao")?.to_string(),
            );
            let particao = particao_da_leitura(contexto, &e, &r)?;
            if let Some(saida) = em_outro_no(pedido, contexto, &quem, &particao)? {
                return Ok(saida);
            }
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
            quem.concedido(parametro(pedido, "proposito")?)?;
            let (e, r) = (
                parametro(pedido, "entidade")?.to_string(),
                parametro(pedido, "relacao")?.to_string(),
            );
            let particao = particao_da_leitura(contexto, &e, &r)?;
            if let Some(saida) = em_outro_no(pedido, contexto, &quem, &particao)? {
                return Ok(saida);
            }
            let entrada = pedir(ordens, |resposta| Ordem::PorQue(e, r, resposta))?;
            Ok((200, json!({"entrada": entrada})))
        }
        ("POST", "/atravessar") => {
            let p: PedidoDeTravessia = corpo(pedido)?;
            quem.concedido(&p.proposito)?;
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
            let resultado = pedir(&contexto.leituras, |resposta| {
                Leitura::Atravessar(travessia, resposta)
            })?;
            Ok((200, resultado_json(&resultado)))
        }
        ("POST", "/inscrever") => {
            let participante = quem.participante()?;
            let inscricao: Inscricao = corpo(pedido)?;
            concedido(participante, &inscricao.proposito)?;
            let nome = nome_do_inscrito(participante);
            pedir(&contexto.leituras, |resposta| {
                Leitura::Inscrever(nome.clone(), inscricao, resposta)
            })
            .map_err(|(_, e)| (400, e))?;
            Ok((200, json!({"inscrito": nome})))
        }
        ("GET", "/avisos") => {
            let participante = quem.participante()?;
            let desde = numero(pedido, "desde", 0u64)?;
            let maximo = numero(pedido, "maximo", 1_000usize)?;
            let esperar =
                Duration::from_millis(numero(pedido, "esperar", 0u64)?).min(ESPERA_MAXIMA);
            let nome = nome_do_inscrito(participante);
            let prazo = Instant::now() + esperar;
            let avisos = pedir(&contexto.leituras, |resposta| {
                Leitura::Avisos(nome, desde, maximo, prazo, resposta)
            })?;
            Ok((200, json!({"avisos": avisos})))
        }
        ("GET", "/saude") => {
            let mut saude = pedir(ordens, Ordem::Saude)?;
            let (vizinhanca, avisos) = pedir(&contexto.leituras, Leitura::Atrasos)?;
            saude["atraso"]["vizinhanca"] = json!(vizinhanca);
            saude["atraso"]["avisos"] = json!(avisos);
            saude["atraso"]["encaminhador"] =
                json!(contexto.atraso_do_encaminhador.load(Ordering::SeqCst));
            if !contexto.mapa.este().is_empty() {
                saude["no"] = json!(contexto.mapa.este());
            }
            Ok((200, saude))
        }
        ("GET", "/fluxo") => {
            // A réplica e os leitores de outros nós leem o fluxo; só o pedido da réplica conta como cópia.
            let replica = match &quem {
                Quem::No => false,
                Quem::Participante(p) if p.replica => true,
                Quem::Participante(p) => {
                    return Err((403, erro(&format!("{} não é réplica", p.nome))));
                }
            };
            let esperar = numero(pedido, "esperar", 0u64)?.min(ESPERA_MAXIMA_DO_FLUXO_MS);
            let pedido_de_fluxo = PedidoDeFluxo {
                fonte: parametro(pedido, "fonte")?.to_string(),
                indice: numero(pedido, "indice", 0u32)?,
                desde: numero(pedido, "desde", 0u64)?,
                maximo: numero(pedido, "maximo", 1_000usize)?.min(10_000),
                replica,
                ate: (esperar > 0).then(|| Instant::now() + Duration::from_millis(esperar)),
            };
            let (entradas, total) =
                pedir(ordens, |resposta| Ordem::Fluxo(pedido_de_fluxo, resposta))
                    .map_err(|(_, e)| (400, e))?;
            Ok((200, json!({"entradas": entradas, "total": total})))
        }
        _ => Err((405, erro("método não permitido nesta rota"))),
    }
}

/// Ninguém escreve em nome de outro (P15): o autor de cada acontecimento é o participante autenticado. Outro nó traz
/// acontecimentos já conferidos.
fn escrever(
    contexto: &Contexto,
    quem: &Quem,
    lote: Vec<Acontecimento>,
) -> Result<Vec<Value>, Saida> {
    if let Quem::Participante(participante) = quem
        && let Some(alheio) = lote.iter().find(|a| a.autor != participante.nome)
    {
        return Err((
            403,
            erro(&format!(
                "{} não escreve em nome de {}",
                participante.nome, alheio.autor
            )),
        ));
    }
    let decisoes = decidir_nos_donos(contexto, &lote, matches!(quem, Quem::No))?;
    Ok(decisoes.iter().map(decisao_json).collect())
}

/// Cada parte do lote vai ao nó dono da sua partição, e as decisões voltam na ordem do lote (spec 25). Um lote que
/// outro nó trouxe só tem partições daqui; se não, o mapa dele difere deste e o lote para com 421.
fn decidir_nos_donos(
    contexto: &Contexto,
    lote: &[Acontecimento],
    de_outro_no: bool,
) -> Result<Vec<Decisao>, Saida> {
    let mut decisoes: Vec<Option<Decisao>> = vec![None; lote.len()];
    let mut por_no: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, acontecimento) in lote.iter().enumerate() {
        match particao_do_acontecimento(&contexto.dominio, contexto.mapa.totais(), acontecimento) {
            Err(recusa) => decisoes[i] = Some(*recusa),
            Ok(particao) => {
                if de_outro_no && !contexto.mapa.local(&particao) {
                    return Err(nao_e_daqui(contexto, &particao));
                }
                por_no
                    .entry(contexto.mapa.dono(&particao))
                    .or_default()
                    .push(i);
            }
        }
    }
    let este = contexto.mapa.este();
    let resultados = thread::scope(|escopo| {
        let remotos: Vec<_> = por_no
            .iter()
            .filter(|(no, _)| **no != este)
            .map(|(&no, indices)| {
                let parte: Vec<&Acontecimento> = indices.iter().map(|&i| &lote[i]).collect();
                let corpo = serde_json::to_vec(&parte).expect("acontecimento vira JSON");
                let esperadas = indices.len();
                let fio = escopo.spawn(move || levar_lote(contexto, no, &corpo, esperadas));
                (indices, fio)
            })
            .collect();
        let mut resultados = Vec::new();
        if let Some(indices) = por_no.get(este) {
            let parte = indices.iter().map(|&i| lote[i].clone()).collect();
            let local = pedir(&contexto.ordens, |resposta| {
                Ordem::Escrever(parte, resposta)
            });
            resultados.push((indices, local));
        }
        for (indices, fio) in remotos {
            let remoto = fio
                .join()
                .unwrap_or_else(|_| Err((500, erro("a thread que levava o lote falhou"))));
            resultados.push((indices, remoto));
        }
        resultados
    });
    // Uma parte que falhou faz o lote falhar; as partes decididas ficam, e quem chamou repete com as mesmas chaves.
    for (indices, resultado) in resultados {
        for (&i, decisao) in indices.iter().zip(resultado?) {
            decisoes[i] = Some(decisao);
        }
    }
    Ok(decisoes
        .into_iter()
        .map(|d| d.expect("toda posição do lote decidida"))
        .collect())
}

/// A decisão como `decisao_json` a escreve, lida de volta.
fn decisao_de_json(valor: &Value) -> Option<Decisao> {
    if valor["aceita"] == json!(true) {
        let efeitos = valor["efeitos"]
            .as_array()?
            .iter()
            .map(|e| {
                Some((
                    e["entidade"].as_str()?.to_string(),
                    e["relacao"].as_str()?.to_string(),
                    serde_json::from_value(e["valor"].clone()).ok()?,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        return Some(Decisao::Aceita {
            id: valor["id"].as_str().map(String::from),
            efeitos,
        });
    }
    Some(Decisao::Recusada(Recusa {
        regra: valor["regra"].as_str()?.to_string(),
        versao: u32::try_from(valor["versao"].as_u64()?).ok()?,
        motivo: valor["motivo"].as_str()?.to_string(),
        detalhes: valor["detalhes"].as_object().cloned().unwrap_or_default(),
    }))
}

/// Leva uma parte do lote ao nó dono e devolve as decisões de lá, uma por acontecimento.
fn levar_lote(
    contexto: &Contexto,
    no: &str,
    corpo: &[u8],
    esperadas: usize,
) -> Result<Vec<Decisao>, Saida> {
    match levar(contexto, no, "POST", "/lote", Some(corpo)) {
        (200, Value::Array(decisoes)) if decisoes.len() == esperadas => decisoes
            .iter()
            .map(decisao_de_json)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                (
                    502,
                    json!({"erro": format!("o nó {no} devolveu uma decisão ilegível"), "no": no}),
                )
            }),
        (200, _) => Err((
            502,
            json!({"erro": format!("o nó {no} devolveu outra quantidade de decisões"), "no": no}),
        )),
        saida => Err(saida),
    }
}
