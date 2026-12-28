//! A porta do ecossistema (ARQUITETURA 2): HTTP/1.1 com JSON. Autentica o participante, confere que ele escreve em
//! nome próprio (P15) e lê só com propósito concedido (P18), e entrega tudo ao único decisor.

pub mod arrendamento;
mod avisos;
mod decisor;
pub mod http;
mod leitores;
mod malha;
pub mod nos;
mod titulares;
mod vetores;

pub use vetores::{Vetorizador, VetorizadorEmbutido};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, BufReader};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nucleo::cotas;
use nucleo::dominio::{FONTE_DO_CARTORIO, FONTE_DO_COFRE, PROPOSITO_DAS_COTAS};
use nucleo::{
    Acontecimento, Cartorio, Chave, Decisao, Dominio, Encaminhador, Entrada, Inscricao,
    Interrupcao, Orcamento, PorEntidade, Recusa, Resultado, Travessia, indice_da_particao,
    particao_do_acontecimento, particoes_dos_pedidos,
};
use serde::Deserialize;
use serde_json::{Value, json};

use arrendamento::{Arrendamento, Candidata, ConfiguracaoDeArrendamento};
use avisos::{LeitorDeAvisos, PedidoDeAvisos};
use decisor::{
    Abertura, AcaoDeCotas, INDISPONIVEL, INTERVALO_DOS_LEITORES, Ordem, Papel, PedidoDeFluxo,
};
use http::{Falha, Pedido};
use leitores::{Buscado, Leitores, Leitura, PedidoDeEntidades};
use malha::Malha;
use nos::{Mapa, No, Nos, ParticaoId, Vigente};
use vetores::{Consulta, LeitorDeVetores, Lidas, PedidoDeVetores, Servidor};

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
    /// Escritas por segundo a partir das quais uma entidade de relação com cotas aparece como quente (spec 40).
    #[serde(default = "limiar_de_cotas_padrao")]
    pub limiar_de_cotas: u64,
    /// A região deste nó (spec 41, ARQUITETURA 11).
    #[serde(default)]
    pub regiao: Option<String>,
    /// Fonte -> região: as fontes que só ficam em nós da sua região (residência de dados).
    #[serde(default)]
    pub residencia: BTreeMap<String, String>,
    /// O endereço do servidor de vetores (spec 58). Sem ele, `/semelhantes` responde 404.
    #[serde(default)]
    pub vetores: Option<String>,
}

/// A residência de dados (spec 41): a partição de uma fonte residente só fica em nó da região dela.
struct Residencia {
    regiao: Option<String>,
    fontes: BTreeMap<String, String>,
}

impl Residencia {
    fn conferir(&self, particao: &ParticaoId) -> Result<(), String> {
        let Some(exigida) = self.fontes.get(&particao.0) else {
            return Ok(());
        };
        if self.regiao.as_ref() == Some(exigida) {
            return Ok(());
        }
        Err(format!(
            "a fonte {} só fica na região {exigida}, e este nó está em {}: a partição {}/p{} não pode ficar aqui",
            particao.0,
            self.regiao.as_deref().unwrap_or("nenhuma região declarada"),
            particao.0,
            particao.1
        ))
    }
}

fn limiar_de_cotas_padrao() -> u64 {
    500
}

/// O que cada conexão precisa saber.
struct Contexto {
    ordens: Sender<Ordem>,
    /// A thread da vizinhança, da busca e da colunar (spec 28).
    leituras: Sender<Leitura>,
    /// A thread dos avisos (spec 50).
    avisos: Sender<PedidoDeAvisos>,
    /// A thread dos vetores, quem vetoriza as consultas e até onde o índice gravou, se o nó tem vetores (specs 58 e 65).
    vetores: Option<(Sender<PedidoDeVetores>, Arc<dyn Vetorizador>, Lidas)>,
    participantes: BTreeMap<String, Participante>,
    decidindo: Arc<AtomicBool>,
    /// Para onde mandar quem escreve numa réplica.
    decisor: Option<String>,
    dominio: Dominio,
    /// O mapa vigente: o da configuração, ou o último adotado (spec 38).
    mapa: Vigente,
    /// As partições que chegam de outro nó, cada uma com o sinal que para o puxador dela (spec 38).
    recebidas: Mutex<BTreeMap<ParticaoId, Arc<AtomicBool>>>,
    parando: Arc<AtomicBool>,
    /// O próprio contexto, para as threads que uma rota começa (o puxador da partição que chega).
    eu: std::sync::OnceLock<std::sync::Weak<Contexto>>,
    /// O que o encaminhador ainda não leu, contado pela thread dele a cada volta.
    atraso_do_encaminhador: AtomicU64,
    /// Quantas das escritas dos participantes foram decididas numa partição só (spec 39).
    agrupamento: Agrupamento,
    /// As entidades de relação com cotas mais escritas (spec 40).
    quentes: Quentes,
    residencia: Residencia,
    /// As conexões guardadas com os outros nós (spec 32).
    cliente: Arc<http::Cliente>,
    atendidas: Arc<Atendidas>,
    /// O cofre, só numa porta única (specs 53 e 54).
    cofre: Option<cofre::Cofre>,
    atividade: Arc<Atividade>,
    /// As rotas de quem embute a porta (spec 63), pelo caminho.
    rotas: Rotas,
}

/// Uma rota acrescentada por quem embute a porta (spec 63). Ela responde compondo as rotas da própria porta pela
/// `Interna`, sem passar pela rede, e com a identidade e os propósitos de quem a chamou.
pub type Rota = Arc<dyn Fn(&Pedido, &Interna) -> (u16, Value) + Send + Sync>;
/// Caminho -> rota acrescentada. Um caminho que a porta já atende continua sendo dela.
pub type Rotas = BTreeMap<String, Rota>;

/// As rotas da porta, chamadas de dentro de uma rota acrescentada com o token de quem a chamou.
pub struct Interna<'a> {
    pedido: &'a Pedido,
    contexto: &'a Contexto,
}

impl Interna<'_> {
    /// Um pedido às rotas da porta, como se viesse pela rede: `alvo` é o caminho com a consulta.
    pub fn pedir(&self, metodo: &str, alvo: &str, corpo: Option<&Value>) -> (u16, Value) {
        let Some((caminho, consulta)) = http::separar_alvo(alvo) else {
            return (400, erro("alvo com percent-encoding inválido"));
        };
        let cabecalhos = self
            .pedido
            .cabecalhos
            .get("authorization")
            .map(|token| HashMap::from([("authorization".to_string(), token.clone())]))
            .unwrap_or_default();
        let interno = Pedido {
            metodo: metodo.to_string(),
            caminho,
            consulta,
            cabecalhos,
            corpo: corpo
                .map(|c| serde_json::to_vec(c).unwrap_or_default())
                .unwrap_or_default(),
        };
        rotear(&interno, self.contexto)
    }
}

/// Quando chegou o último pedido: quem embute a porta decide se encerra por ociosidade (spec 60).
struct Atividade {
    inicio: Instant,
    /// Milissegundos desde `inicio` até o último pedido.
    ultimo_pedido: AtomicU64,
}

impl Atividade {
    fn nova() -> Atividade {
        Atividade {
            inicio: Instant::now(),
            ultimo_pedido: AtomicU64::new(0),
        }
    }

    fn registrar(&self) {
        let agora = self.inicio.elapsed().as_millis() as u64;
        self.ultimo_pedido.fetch_max(agora, Ordering::Relaxed);
    }

    fn ociosa_ha(&self) -> Duration {
        let ultimo = Duration::from_millis(self.ultimo_pedido.load(Ordering::Relaxed));
        self.inicio.elapsed().saturating_sub(ultimo)
    }
}

/// Os contadores do agrupamento desde que o nó subiu (spec 39, ARQUITETURA 15, questão 1).
#[derive(Default)]
struct Agrupamento {
    aceitas: AtomicU64,
    numa_particao: AtomicU64,
    recusadas_por_particao_unica: AtomicU64,
}

/// A meta da ARQUITETURA (3.5): mais de 90% das escritas decididas numa partição só.
const META_DO_AGRUPAMENTO: f64 = 0.9;

impl Agrupamento {
    /// Conta as decisões de um lote de participante: a escrita aceita é numa partição só quando todo pedido dela vai à
    /// partição da âncora.
    fn contar(&self, contexto: &Contexto, lote: &[Acontecimento], decisoes: &[Decisao]) {
        let mapa = contexto.mapa.atual();
        for (acontecimento, decisao) in lote.iter().zip(decisoes) {
            match decisao {
                Decisao::Aceita { .. } => {
                    self.aceitas.fetch_add(1, Ordering::Relaxed);
                    let ancora =
                        particao_do_acontecimento(&contexto.dominio, mapa.totais(), acontecimento);
                    let pedidos =
                        particoes_dos_pedidos(&contexto.dominio, mapa.totais(), acontecimento);
                    // Um pedido de partição que não se sabe não conta como a mesma.
                    if ancora.is_ok_and(|a| pedidos.iter().all(|p| p.as_ref() == Some(&a))) {
                        self.numa_particao.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Decisao::Recusada(recusa) if recusa.regra == "particao_unica" => {
                    self.recusadas_por_particao_unica
                        .fetch_add(1, Ordering::Relaxed);
                }
                Decisao::Recusada(_) => {}
            }
        }
    }

    fn json(&self) -> Value {
        let aceitas = self.aceitas.load(Ordering::Relaxed);
        let numa_particao = self.numa_particao.load(Ordering::Relaxed);
        let fracao = (aceitas > 0).then_some(numa_particao as f64 / aceitas as f64);
        json!({
            "aceitas": aceitas,
            "numa_particao": numa_particao,
            "recusadas_por_particao_unica": self.recusadas_por_particao_unica.load(Ordering::Relaxed),
            "fracao": fracao,
            "meta": META_DO_AGRUPAMENTO,
            "abaixo_da_meta": fracao.is_some_and(|f| f < META_DO_AGRUPAMENTO),
        })
    }
}

/// As escritas aceitas por entidade de relação com cotas, em janelas de 1 s (spec 40, ARQUITETURA 15, questão 2).
struct Quentes {
    limiar: u64,
    janelas: Mutex<Janelas>,
}

struct Janelas {
    inicio: Instant,
    /// (entidade, relação) -> escritas aceitas na janela aberta.
    aberta: HashMap<(String, String), u64>,
    /// As que passaram do limiar na última janela fechada.
    fechada: Vec<((String, String), u64)>,
}

const JANELA_DAS_QUENTES: Duration = Duration::from_secs(1);

impl Quentes {
    fn novas(limiar: u64) -> Quentes {
        Quentes {
            limiar,
            janelas: Mutex::new(Janelas {
                inicio: Instant::now(),
                aberta: HashMap::new(),
                fechada: Vec::new(),
            }),
        }
    }

    /// Fecha a janela aberta se ela já durou o bastante; uma janela que passou sem escrita nenhuma fecha vazia.
    fn andar(&self) -> MutexGuard<'_, Janelas> {
        let mut j = self
            .janelas
            .lock()
            .expect("as janelas não ficam envenenadas");
        let passou = j.inicio.elapsed();
        if passou >= JANELA_DAS_QUENTES {
            let aberta = std::mem::take(&mut j.aberta);
            j.fechada = if passou < 2 * JANELA_DAS_QUENTES {
                aberta
                    .into_iter()
                    .filter(|(_, n)| *n >= self.limiar)
                    .collect()
            } else {
                Vec::new()
            };
            j.fechada.sort();
            j.inicio = Instant::now();
        }
        j
    }

    /// O lote sem escrita aceita em relação com cotas não toma o lock.
    fn contar(&self, dominio: &Dominio, lote: &[Acontecimento], decisoes: &[Decisao]) {
        let contadas: Vec<(String, String)> = lote
            .iter()
            .zip(decisoes)
            .filter(|(_, decisao)| matches!(decisao, Decisao::Aceita { .. }))
            .filter_map(|(acontecimento, _)| {
                let (papel, relacao) = cotas::da_ancora(dominio, acontecimento)?;
                Some((
                    acontecimento.papeis.get(papel)?.clone(),
                    relacao.to_string(),
                ))
            })
            .collect();
        if contadas.is_empty() {
            return;
        }
        let mut j = self.andar();
        for chave in contadas {
            *j.aberta.entry(chave).or_default() += 1;
        }
    }

    fn json(&self) -> Value {
        let j = self.andar();
        let por_segundo = |n: u64| n as f64 / JANELA_DAS_QUENTES.as_secs_f64();
        json!({
            "limiar": self.limiar,
            "quentes": j.fechada.iter().map(|((entidade, relacao), n)| json!({
                "entidade": entidade, "relacao": relacao, "escritas_por_segundo": por_segundo(*n),
            })).collect::<Vec<_>>(),
        })
    }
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

impl Contexto {
    /// O contexto para uma thread que a rota começa e que vive além do pedido.
    fn para_thread(&self) -> Arc<Contexto> {
        self.eu
            .get()
            .and_then(std::sync::Weak::upgrade)
            .expect("o contexto existe enquanto a porta atende")
    }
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
    avisos: Sender<PedidoDeAvisos>,
    vetores: Option<Sender<PedidoDeVetores>>,
    parando: Arc<AtomicBool>,
    atendidas: Arc<Atendidas>,
    atividade: Arc<Atividade>,
    aceitador: Option<JoinHandle<()>>,
    decisor: Option<JoinHandle<()>>,
    auxiliares: Vec<JoinHandle<()>>,
}

impl Porta {
    pub fn iniciar(configuracao: Configuracao) -> io::Result<Porta> {
        Porta::iniciar_com_rotas(configuracao, Rotas::new())
    }

    /// Como `iniciar`, com as rotas de quem embute a porta.
    pub fn iniciar_com_rotas(configuracao: Configuracao, rotas: Rotas) -> io::Result<Porta> {
        Porta::iniciar_embutida(configuracao, rotas, None)
    }

    /// Como `iniciar_com_rotas`, com o vetorizador de quem embute a porta (spec 65). Ele vale no lugar do servidor de
    /// vetores da configuração.
    pub fn iniciar_embutida(
        mut configuracao: Configuracao,
        rotas: Rotas,
        vetorizador: Option<VetorizadorEmbutido>,
    ) -> io::Result<Porta> {
        let texto = std::fs::read_to_string(&configuracao.dominio)?;
        let dominio =
            Dominio::de_json(&texto).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        // O índice de titulares é de um disco só: com vários nós ou réplica, a porta não sobe (spec 53).
        let unica = configuracao.nos.is_none() && configuracao.replica_de.is_none();
        if !dominio.titulares.is_empty() && !unica {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                titulares::SO_PORTA_UNICA,
            ));
        }
        let cofre = if unica {
            // Os acontecimentos do cofre (esquecimento, leitura) precisam de partição.
            if dominio.tipos.values().any(|t| t.fonte == FONTE_DO_COFRE) {
                configuracao
                    .particoes
                    .entry(FONTE_DO_COFRE.into())
                    .or_insert(1);
            }
            Some(cofre::Cofre::abrir(&configuracao.diretorio)?)
        } else {
            None
        };
        let mapa = Vigente::abrir(
            Mapa::novo(configuracao.nos.as_ref(), &configuracao.particoes)?,
            &configuracao.diretorio,
        )?;
        // As partições locais, de quem decide ou da réplica que copia o nó, ficam na região da residência (spec 41).
        let residencia = Residencia {
            regiao: configuracao.regiao.clone(),
            fontes: configuracao.residencia.clone(),
        };
        for particao in mapa.atual().locais() {
            residencia
                .conferir(&particao)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        }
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
        // O canal dos avisos existe antes do decisor, que os acorda a cada escrita (specs 35 e 50).
        let (avisos, para_os_avisos) = mpsc::channel();
        let (leituras, para_os_leitores) = mpsc::channel();
        let vetores = vetorizador
            .or_else(|| {
                configuracao
                    .vetores
                    .clone()
                    .map(|endereco| Servidor::novo(endereco).embutido())
            })
            .map(|embutido| {
                let (canal, para_os_vetores) = mpsc::channel();
                (canal, para_os_vetores, embutido, Lidas::default())
            });
        let abertura = Abertura {
            avisos: avisos.clone(),
            diretorio: configuracao.diretorio.clone(),
            dominio: dominio.clone(),
            particoes: configuracao.particoes.clone(),
            locais: mapa.atual().locais(),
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
        let atividade = Arc::new(Atividade::nova());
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
            avisos: avisos.clone(),
            vetores: vetores.as_ref().map(|(canal, _, embutido, lidas)| {
                (
                    canal.clone(),
                    Arc::clone(&embutido.vetorizador),
                    lidas.clone(),
                )
            }),
            participantes: configuracao.participantes,
            decidindo: Arc::clone(&papel.decidindo),
            decisor: configuracao.replica_de.map(|o| o.endereco),
            dominio,
            mapa,
            recebidas: Mutex::new(BTreeMap::new()),
            parando: Arc::clone(&parando),
            eu: std::sync::OnceLock::new(),
            atraso_do_encaminhador: AtomicU64::new(0),
            agrupamento: Agrupamento::default(),
            quentes: Quentes::novas(configuracao.limiar_de_cotas),
            residencia,
            cliente,
            atendidas: Arc::clone(&atendidas),
            cofre,
            atividade: Arc::clone(&atividade),
            rotas,
        });
        let _ = contexto.eu.set(Arc::downgrade(&contexto));
        let todas = Malha::nova(
            Arc::clone(&contexto),
            configuracao.diretorio.clone(),
            contexto.mapa.atual().todas(),
        );
        let leitores = Leitores::abrir(todas)?;
        auxiliares.push(
            thread::Builder::new()
                .name("leitores".into())
                .spawn(move || leitores.rodar(para_os_leitores))?,
        );
        let leitor_de_avisos = LeitorDeAvisos::abrir(Malha::nova(
            Arc::clone(&contexto),
            configuracao.diretorio.clone(),
            contexto.mapa.atual().todas(),
        ))?;
        auxiliares.push(
            thread::Builder::new()
                .name("avisos".into())
                .spawn(move || leitor_de_avisos.rodar(para_os_avisos))?,
        );
        let vetores = match vetores {
            Some((canal, para_os_vetores, embutido, lidas)) => {
                let leitor = LeitorDeVetores::abrir(
                    Malha::nova(
                        Arc::clone(&contexto),
                        configuracao.diretorio.clone(),
                        contexto.mapa.atual().todas(),
                    ),
                    &embutido,
                    lidas,
                )?;
                auxiliares.push(
                    thread::Builder::new()
                        .name("vetores".into())
                        .spawn(move || leitor.rodar(para_os_vetores))?,
                );
                Some(canal)
            }
            None => None,
        };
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
            avisos,
            vetores,
            parando,
            atendidas,
            atividade,
            aceitador: Some(aceitador),
            decisor: Some(decisor),
            auxiliares,
        })
    }

    pub fn endereco(&self) -> SocketAddr {
        self.endereco
    }

    /// Há quanto tempo não chega pedido nenhum, ou, sem pedido algum, há quanto tempo a porta subiu.
    pub fn ociosa_ha(&self) -> Duration {
        self.atividade.ociosa_ha()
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
        let _ = self.avisos.send(PedidoDeAvisos::Parar);
        if let Some(vetores) = &self.vetores {
            let _ = vetores.send(PedidoDeVetores::Parar);
        }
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
        let mapa = contexto.mapa.atual();
        // O encaminhador lê as partições daqui pelo mapa da partida. Uma partição que sai daqui (spec 38) continua
        // lida por ele, agora no nó novo; depois de reiniciar, quem a lê é o nó novo, do começo, e a chave de cada
        // pedido faz a entrega repetida não ter segundo efeito.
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

/// O visualizador (spec 57): uma página só, dentro do binário.
const PAGINA_DO_VISUALIZADOR: &str = include_str!("ver.html");

fn atender_conexao(conexao: TcpStream, contexto: &Contexto) {
    let _ = conexao.set_read_timeout(Some(OCIOSIDADE));
    let _ = conexao.set_nodelay(true);
    let Ok(mut escrita) = conexao.try_clone() else {
        return;
    };
    let mut leitor = BufReader::new(conexao);
    loop {
        let lido = http::ler_pedido(&mut leitor);
        if lido.is_ok() {
            contexto.atividade.registrar();
        }
        let (status, corpo, fechar) = match lido {
            // Parando, o nó não responde: quem chamou leva o pedido à réplica (spec 32).
            Ok(_) if contexto.atendidas.parando.load(Ordering::SeqCst) => return,
            // A página do visualizador não pede token: os dados que ela mostra, sim (spec 57).
            Ok(pedido) if pedido.metodo == "GET" && pedido.caminho == "/ver" => {
                let fechar = pedido.fechar();
                if http::responder_pagina(&mut escrita, PAGINA_DO_VISUALIZADOR, fechar).is_err()
                    || fechar
                {
                    return;
                }
                continue;
            }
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

/// A resposta da travessia. Os grupos vêm primeiro; agrupando, as listas só vêm com `listar` (spec 49).
fn resultado_json(r: &Resultado, listas: bool) -> Value {
    let mut saida = json!({
        "grupos": r.grupos.iter().map(|g| json!({
            "chave": g.chave, "contagem": g.contagem, "soma": g.soma,
        })).collect::<Vec<_>>(),
        "grupos_cortados": r.grupos_cortados,
        "atravessados": r.atravessados,
        "proximo": r.proximo,
        "interrompida": r.interrompida.map(|i| match i {
            Interrupcao::Tempo => "tempo",
            Interrupcao::Entidades => "entidades",
        }),
        "ultimo_salto_completo": r.ultimo_salto_completo,
        "origem_sem_ligacoes": r.origem_sem_ligacoes,
        "origens_sem_ligacoes": r.origens_sem_ligacoes,
    });
    if listas {
        saida["entidades"] = json!(r.entidades);
        saida["acontecimentos"] = json!(r.acontecimentos);
        saida["acontecimentos_cortados"] = json!(r.acontecimentos_cortados);
        saida["detalhe"] = json!(r.detalhe);
    }
    saida["frescor"] = r
        .frescor
        .iter()
        .map(|((fonte, indice), m)| {
            json!({"fonte": fonte, "indice": indice, "posicao": m.posicao, "instante": m.instante})
        })
        .collect();
    saida
}

#[derive(Deserialize)]
struct PedidoDeTravessia {
    origem: Option<String>,
    /// Mais origens (spec 48).
    #[serde(default)]
    origens: Vec<String>,
    proposito: String,
    saltos: Option<u32>,
    tempo_ms: Option<u64>,
    entidades: Option<usize>,
    acontecimentos: Option<usize>,
    desde: Option<i64>,
    ate: Option<i64>,
    #[serde(default)]
    detalhe: bool,
    #[serde(default)]
    tipos: Vec<String>,
    com: Option<String>,
    #[serde(default)]
    pular: usize,
    /// `papel:<p>` ou `dado:<d>` (spec 45).
    agrupar_por: Option<String>,
    somar: Option<String>,
    #[serde(default)]
    maximo_de_grupos: usize,
    /// Dado -> valor: só os acontecimentos com esses valores (spec 49).
    #[serde(default)]
    onde: BTreeMap<String, String>,
    #[serde(default)]
    exceto: BTreeMap<String, String>,
    /// Agrupando, trazer também as listas.
    #[serde(default)]
    listar: bool,
}

fn agrupamento(
    por: Option<String>,
    somar: Option<String>,
) -> Result<Option<nucleo::Agrupamento>, Saida> {
    let Some(por) = por else {
        return Ok(None);
    };
    let chave = if let Some(p) = por.strip_prefix("papel:") {
        Chave::Papel(p.to_string())
    } else if let Some(d) = por.strip_prefix("dado:") {
        Chave::Dado(d.to_string())
    } else {
        return Err((
            400,
            erro("agrupar_por tem a forma papel:<papel> ou dado:<dado>"),
        ));
    };
    Ok(Some(nucleo::Agrupamento { por: chave, somar }))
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
    if contexto.mapa.atual().e_token_dos_nos(token) {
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

/// O valor vigente da relação de rótulo, lido no decisor; nulo sem valor ou com a partição em outro nó (spec 56).
fn rotulo_de(contexto: &Contexto, entidade: &str, relacao: &str) -> Result<Value, Saida> {
    let particao = particao_da_leitura(contexto, entidade, relacao)?;
    if !contexto.mapa.atual().local(&particao) {
        return Ok(Value::Null);
    }
    let (e, r) = (entidade.to_string(), relacao.to_string());
    let valor = pedir(&contexto.ordens, |resposta| Ordem::Ler(e, r, resposta))?;
    Ok(serde_json::to_value(valor).unwrap_or(Value::Null))
}

/// As entidades pelo sentido de um texto (spec 58). O texto é vetorizado aqui, na thread da conexão; o índice só
/// recebe o vetor.
fn semelhantes(contexto: &Contexto, quem: &Quem, pedido: &Pedido) -> Result<Saida, Saida> {
    let Some((vetores, vetorizador, _)) = &contexto.vetores else {
        return Err((404, erro("os vetores não estão configurados neste nó")));
    };
    let proposito = parametro(pedido, "proposito")?.to_string();
    quem.concedido(&proposito)?;
    let texto = parametro(pedido, "texto")?.to_string();
    let maximo = numero(pedido, "maximo", 10usize)?.clamp(1, 50);
    let especie = pedido.consulta.get("especie").cloned();
    let vetor = vetorizador
        .consulta(&texto)
        .map_err(|e| (503, erro(&format!("a consulta não foi vetorizada: {e}"))))?;
    let achados = pedir(vetores, |r| {
        PedidoDeVetores::Semelhantes(
            Consulta {
                vetor,
                proposito,
                especie,
                maximo,
            },
            r,
        )
    })?;
    let mut semelhantes = Vec::with_capacity(achados.len());
    for achado in achados {
        let rotulo = match contexto
            .dominio
            .especies
            .get(nucleo::dominio::especie_de(&achado.entidade))
            .and_then(|e| e.rotulo.as_ref())
        {
            Some(relacao) => rotulo_de(contexto, &achado.entidade, relacao)?,
            None => Value::Null,
        };
        semelhantes.push(
            json!({"entidade": achado.entidade, "relacao": achado.relacao,
            "valor": achado.valor, "semelhanca": achado.semelhanca, "rotulo": rotulo}),
        );
    }
    Ok((200, json!({ "semelhantes": semelhantes })))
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
        .atual()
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

/// Outro nó trouxe um pedido a quem não é dono: o mapa dele difere deste. O pedido para aqui, sem andar em círculo; a
/// versão do mapa daqui diz a quem chamou qual dos dois mapas é o mais novo (spec 38).
fn nao_e_daqui(contexto: &Contexto, particao: &ParticaoId) -> Saida {
    let mapa = contexto.mapa.atual();
    let dono = mapa.dono(particao);
    (
        421,
        json!({"erro": format!("a partição {}/p{} é do nó {dono}", particao.0, particao.1), "no": dono,
               "versao_do_mapa": mapa.versao()}),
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
    let mapa = contexto.mapa.atual();
    let token = mapa
        .token()
        .expect("só há outro nó quando há token dos nós");
    let mut ultima = None;
    let Some(no_do_mapa) = mapa.nos().get(no) else {
        return Err(io::Error::other(format!("o nó {no} não está no mapa")));
    };
    let enderecos = std::iter::once(&no_do_mapa.endereco).chain(&no_do_mapa.replicas);
    for endereco in enderecos {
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
        // O outro nó não é dono pelo mapa dele: um dos dois mapas é velho. Quem tem o mais velho adota o outro, e a
        // resposta diz a quem chamou que pode repetir (spec 38).
        Ok((421, mut resposta)) if resposta.get("versao_do_mapa").is_some() => {
            let deles = resposta["versao_do_mapa"].as_u64().unwrap_or(0);
            if reconciliar_mapa(contexto, no, deles) {
                resposta["mapa_reconciliado"] = json!(true);
            }
            (421, resposta)
        }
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
    for tentativa in 0..2 {
        let mapa = contexto.mapa.atual();
        if mapa.local(particao) {
            return Ok(None);
        }
        if matches!(quem, Quem::No) {
            return Err(nao_e_daqui(contexto, particao));
        }
        let saida = levar(
            contexto,
            mapa.dono(particao),
            &pedido.metodo,
            &http::alvo(pedido),
            None,
        );
        // Os mapas se acertaram: uma vez mais, pelo mapa de agora (spec 38).
        if tentativa == 0 && saida.0 == 421 && saida.1["mapa_reconciliado"] == json!(true) {
            continue;
        }
        return Ok(Some(saida));
    }
    unreachable!("a segunda tentativa sempre volta")
}

/// O domínio como o ecossistema o descreve a si mesmo: o que cada relação e cada acontecimento significa (spec 52).
fn dominio_json(dominio: &Dominio) -> Value {
    let mut relacoes: Vec<_> = dominio.relacoes.values().collect();
    relacoes.sort_by(|a, b| a.nome.cmp(&b.nome));
    let mut tipos: Vec<_> = dominio.tipos.values().collect();
    tipos.sort_by(|a, b| a.nome.cmp(&b.nome));
    json!({
        "relacoes": relacoes.iter().map(|r| json!({
            "nome": r.nome, "significado": r.significado, "tipo": r.tipo.nome(), "dona": r.dona,
        })).collect::<Vec<_>>(),
        "tipos": tipos.iter().map(|t| json!({
            "nome": t.nome,
            "significado": t.significado,
            "fonte": t.fonte,
            "papeis": t.papeis.iter().map(|p| json!({
                "papel": p, "significado": t.significado_dos_papeis.get(p),
            })).collect::<Vec<_>>(),
            "dados": t.significado_dos_dados,
            "efeitos": t.efeitos.iter().map(|e| json!({
                "papel": e.papel, "relacao": e.relacao, "campo": e.campo,
                "operacao": match e.operacao {
                    nucleo::dominio::Operacao::Atribuir => "=",
                    nucleo::dominio::Operacao::Somar => "+=",
                    nucleo::dominio::Operacao::Subtrair => "-=",
                },
            })).collect::<Vec<_>>(),
            "permissao": t.permissao.texto,
        })).collect::<Vec<_>>(),
    })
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
        "/buscar",
        "/agregar",
        "/inscrever",
        "/avisos",
        "/saude",
        "/mapa",
        "/mover",
        "/receber",
        "/cotas",
        "/dominio",
        "/titular",
        "/esquecer",
        "/cofre",
        "/especies",
        "/entidades",
        "/semelhantes",
    ];
    if !rotas.contains(&pedido.caminho.as_str()) {
        let Some(rota) = contexto.rotas.get(&pedido.caminho) else {
            return Err((404, erro("rota desconhecida")));
        };
        autenticar(pedido, contexto)?;
        return Ok(rota(pedido, &Interna { pedido, contexto }));
    }
    let quem = autenticar(pedido, contexto)?;
    let escreve = matches!(
        pedido.caminho.as_str(),
        "/escrever" | "/lote" | "/titular" | "/esquecer" | "/cofre"
    ) || (pedido.metodo == "POST" && pedido.caminho == "/cotas");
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
        ("GET", "/dominio") => Ok((200, dominio_json(&contexto.dominio))),
        ("GET", "/especies") => {
            let proposito = parametro(pedido, "proposito")?.to_string();
            quem.concedido(&proposito)?;
            let contagem = pedir(&contexto.leituras, |r| Leitura::Especies(proposito, r))?;
            let mut nomes: Vec<&String> = contagem.keys().collect();
            nomes.extend(contexto.dominio.especies.keys());
            nomes.sort();
            nomes.dedup();
            let especies: Vec<Value> = nomes
                .into_iter()
                .map(|e| {
                    let declarada = contexto.dominio.especies.get(e);
                    json!({"especie": e, "entidades": contagem.get(e).copied().unwrap_or(0),
                           "significado": declarada.map(|d| &d.significado),
                           "rotulo": declarada.and_then(|d| d.rotulo.as_ref())})
                })
                .collect();
            Ok((200, json!({"especies": especies})))
        }
        ("GET", "/entidades") => {
            let proposito = parametro(pedido, "proposito")?.to_string();
            quem.concedido(&proposito)?;
            let pedido_de_entidades = PedidoDeEntidades {
                especie: parametro(pedido, "especie")?.to_string(),
                proposito,
                depois: pedido.consulta.get("depois").cloned(),
                maximo: numero(pedido, "maximo", 50usize)?.clamp(1, 500),
            };
            let rotulo = contexto
                .dominio
                .especies
                .get(&pedido_de_entidades.especie)
                .and_then(|d| d.rotulo.clone());
            let (pagina, proximo) = pedir(&contexto.leituras, |r| {
                Leitura::Entidades(pedido_de_entidades, r)
            })?;
            let mut entidades = Vec::with_capacity(pagina.len());
            for (entidade, ligacoes) in pagina {
                let valor = match &rotulo {
                    Some(relacao) => rotulo_de(contexto, &entidade, relacao)?,
                    None => Value::Null,
                };
                entidades
                    .push(json!({"entidade": entidade, "ligacoes": ligacoes, "rotulo": valor}));
            }
            Ok((200, json!({"entidades": entidades, "proximo": proximo})))
        }
        ("GET", "/semelhantes") => semelhantes(contexto, &quem, pedido),
        ("POST", "/titular") => titulares::emitir(contexto, &quem, pedido),
        ("POST", "/esquecer") => titulares::esquecer(contexto, &quem, pedido),
        ("POST", "/cofre") => titulares::guardar(contexto, &quem, pedido),
        ("GET", "/cofre") => titulares::ler(contexto, &quem, pedido),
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
            if p.origem.is_none() && p.origens.is_empty() {
                return Err((400, erro("falta a origem: origem ou origens")));
            }
            let travessia = Travessia {
                origem: p.origem.unwrap_or_default(),
                origens: p.origens,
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
                tipos: p.tipos,
                com: p.com,
                pular: p.pular,
                agrupar: agrupamento(p.agrupar_por, p.somar)?,
                maximo_de_grupos: p.maximo_de_grupos,
                onde: p.onde,
                exceto: p.exceto,
            };
            let listas = travessia.agrupar.is_none() || p.listar;
            let resultado = pedir(&contexto.leituras, |resposta| {
                Leitura::Atravessar(travessia, resposta)
            })?;
            Ok((200, resultado_json(&resultado, listas)))
        }
        ("GET", "/buscar") => {
            let proposito = parametro(pedido, "proposito")?;
            quem.concedido(proposito)?;
            let buscado = Buscado {
                texto: parametro(pedido, "texto")?.to_string(),
                proposito: proposito.to_string(),
                relacao: pedido.consulta.get("relacao").cloned(),
                maximo: numero(pedido, "maximo", 50usize)?,
                com: pedido.consulta.get("com").cloned(),
            };
            let (achados, cortado) = pedir(&contexto.leituras, |resposta| {
                Leitura::Buscar(buscado, resposta)
            })?;
            // Parcial: nenhum valor tem todas as palavras, e cada achado diz as que lhe faltaram (spec 51).
            let parcial = achados.iter().any(|a| !a.faltaram.is_empty());
            Ok((
                200,
                json!({"achados": achados, "cortado": cortado, "parcial": parcial}),
            ))
        }
        ("GET", "/agregar") => {
            let proposito = parametro(pedido, "proposito")?;
            quem.concedido(proposito)?;
            let relacao = parametro(pedido, "relacao")?;
            if !contexto
                .dominio
                .relacoes
                .get(relacao)
                .is_some_and(|r| r.colunar())
            {
                return Err((
                    400,
                    erro(&format!(
                        "a relação {relacao} não está na projeção colunar: só as de perfil de uso quente_pontual ou historico_analitico"
                    )),
                ));
            }
            let ordem = match pedido.consulta.get("ordem").map(String::as_str) {
                None | Some("entidade") => nucleo::Ordem::Entidade,
                Some("valor") => nucleo::Ordem::Valor,
                Some("contagem") => nucleo::Ordem::Contagem,
                Some(_) => return Err((400, erro("ordem é entidade, valor ou contagem"))),
            };
            let instante = |nome: &str| -> Result<Option<i64>, Saida> {
                pedido
                    .consulta
                    .get(nome)
                    .map(|v| {
                        v.parse()
                            .map_err(|_| (400, erro(&format!("{nome} não é número"))))
                    })
                    .transpose()
            };
            let por_entidade = PorEntidade {
                relacao: relacao.to_string(),
                proposito: proposito.to_string(),
                desde: instante("desde")?,
                ate: instante("ate")?,
                valor: pedido.consulta.get("valor").cloned(),
                entidades: pedido
                    .consulta
                    .get("entidades")
                    .map(|e| e.split(',').map(|s| s.trim().to_string()).collect()),
                ordem,
                maximo: numero(pedido, "maximo", 50usize)?,
            };
            let r = pedir(&contexto.leituras, |resposta| {
                Leitura::Agregar(por_entidade, resposta)
            })?;
            Ok((
                200,
                json!({
                    "entidades": r.entidades.iter().map(|v| json!({
                        "entidade": v.entidade, "ultimo": v.ultimo, "contagem": v.contagem, "instante": v.instante,
                    })).collect::<Vec<_>>(),
                    "cortado": r.cortado,
                    "total": {"entidades": r.total_de_entidades, "soma": r.soma},
                }),
            ))
        }
        ("POST", "/inscrever") => {
            let participante = quem.participante()?;
            let inscricao: Inscricao = corpo(pedido)?;
            concedido(participante, &inscricao.proposito)?;
            let nome = nome_do_inscrito(participante);
            pedir(&contexto.avisos, |resposta| {
                PedidoDeAvisos::Inscrever(nome.clone(), inscricao, resposta)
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
            let avisos = pedir(&contexto.avisos, |resposta| {
                PedidoDeAvisos::Esperar(nome, desde, maximo, prazo, resposta)
            })?;
            Ok((200, json!({"avisos": avisos})))
        }
        ("GET", "/saude") => {
            let mut saude = pedir(ordens, Ordem::Saude)?;
            let atrasos = pedir(&contexto.leituras, Leitura::Atrasos)?;
            saude["atraso"]["vizinhanca"] = json!(atrasos.vizinhanca);
            saude["atraso"]["busca"] = json!(atrasos.busca);
            saude["atraso"]["colunar"] = json!(atrasos.colunar);
            saude["atraso"]["avisos"] = json!(pedir(&contexto.avisos, PedidoDeAvisos::Atraso)?);
            if let Some((_, _, lidas)) = &contexto.vetores {
                // O total de cada partição vem do decisor ou do nó dono: a malha não lê o diretório para isso.
                let todas = Malha::nova(
                    contexto.para_thread(),
                    PathBuf::new(),
                    contexto.mapa.atual().todas(),
                );
                saude["atraso"]["vetores"] = json!(lidas.atraso(&todas));
            }
            saude["atraso"]["encaminhador"] =
                json!(contexto.atraso_do_encaminhador.load(Ordering::SeqCst));
            saude["agrupamento"] = contexto.agrupamento.json();
            saude["cotas"] = contexto.quentes.json();
            let mapa = contexto.mapa.atual();
            if !mapa.este().is_empty() {
                saude["no"] = json!(mapa.este());
                saude["versao_do_mapa"] = json!(mapa.versao());
            }
            if let Some(regiao) = &contexto.residencia.regiao {
                saude["regiao"] = json!(regiao);
            }
            Ok((200, saude))
        }
        ("GET", "/cotas") => {
            quem.concedido(parametro(pedido, "proposito")?)?;
            let (entidade, relacao) = onde_estao_as_cotas(pedido, contexto, &quem)?;
            let (cotas, total) = pedir(ordens, |r| Ordem::LerCotas(entidade, relacao, r))?;
            Ok((
                200,
                json!({
                    "cotas": cotas.iter().map(|(e, v)| json!({"entidade": e, "valor": v})).collect::<Vec<_>>(),
                    "total": total,
                }),
            ))
        }
        ("POST", "/cotas") => {
            quem.concedido(PROPOSITO_DAS_COTAS)?;
            let acao = match parametro(pedido, "acao")? {
                "dividir" => AcaoDeCotas::Dividir,
                "juntar" => AcaoDeCotas::Juntar,
                "repor" => {
                    AcaoDeCotas::Repor(parametro(pedido, "minimo")?.parse().map_err(|_| {
                        (
                            400,
                            erro("minimo precisa ser um inteiro, em unidades da quantia"),
                        )
                    })?)
                }
                outra => return Err((400, erro(&format!("ação desconhecida: {outra}")))),
            };
            let (entidade, relacao) = onde_estao_as_cotas(pedido, contexto, &quem)?;
            let decisoes = pedir(ordens, |r| Ordem::MexerCotas(acao, entidade, relacao, r))?;
            Ok((
                200,
                Value::Array(decisoes.iter().map(decisao_json).collect()),
            ))
        }
        ("GET", "/mapa") => {
            so_nos(&quem)?;
            let mapa = contexto.mapa.atual();
            Ok((200, json!({"versao": mapa.versao(), "mapa": mapa.nos()})))
        }
        ("POST", "/mapa") => {
            so_nos(&quem)?;
            let novo: MapaNovo = corpo(pedido)?;
            match adotar_mapa(contexto, novo.versao, novo.mapa) {
                Ok(true) => Ok((200, json!({"versao": novo.versao}))),
                Ok(false) => Err((
                    409,
                    json!({"erro": "a versão do mapa não é maior que a deste nó",
                           "versao_do_mapa": contexto.mapa.atual().versao()}),
                )),
                Err(e) => Err((400, erro(&e.to_string()))),
            }
        }
        ("POST", "/mover") => {
            so_nos(&quem)?;
            let pedido_de_mudanca: Mudanca = corpo(pedido)?;
            mover(contexto, &pedido_de_mudanca)
        }
        ("POST", "/receber") => {
            so_nos(&quem)?;
            let recebimento: Recebimento = corpo(pedido)?;
            receber(contexto, recebimento)
        }
        ("GET", "/fluxo") => {
            // A réplica e os leitores de outros nós leem o fluxo; só o pedido da réplica conta como cópia, e o do nó
            // para onde a partição vai, como a cópia dele (spec 38).
            let replica = match &quem {
                Quem::No => false,
                Quem::Participante(p) if p.replica => true,
                Quem::Participante(p) => {
                    return Err((403, erro(&format!("{} não é réplica", p.nome))));
                }
            };
            let mudanca = matches!(quem, Quem::No) && numero(pedido, "mudanca", 0u8)? == 1;
            let esperar = numero(pedido, "esperar", 0u64)?.min(ESPERA_MAXIMA_DO_FLUXO_MS);
            let pedido_de_fluxo = PedidoDeFluxo {
                fonte: parametro(pedido, "fonte")?.to_string(),
                indice: numero(pedido, "indice", 0u32)?,
                desde: numero(pedido, "desde", 0u64)?,
                maximo: numero(pedido, "maximo", 1_000usize)?.min(10_000),
                replica,
                mudanca,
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

// ---------- mover partições entre nós (spec 38) ----------

/// O prazo de `POST /mover`: o destino precisa alcançar a origem dentro dele.
const PRAZO_DA_MUDANCA: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
struct MapaNovo {
    versao: u64,
    mapa: BTreeMap<String, No>,
}

#[derive(Deserialize)]
struct Mudanca {
    /// `"<fonte>/p<i>"`.
    particao: String,
    para: String,
}

#[derive(Deserialize)]
struct Recebimento {
    particao: String,
    de: String,
    #[serde(default)]
    cancelar: bool,
}

/// A entidade e a relação de `/cotas`, quando as cotas todas são deste nó. A rota vai ao dono da entidade (a cota 0):
/// o `Err` traz a resposta dele, ou a recusa (spec 40).
fn onde_estao_as_cotas(
    pedido: &Pedido,
    contexto: &Contexto,
    quem: &Quem,
) -> Result<(String, String), Saida> {
    let entidade = parametro(pedido, "entidade")?.to_string();
    let relacao = parametro(pedido, "relacao")?.to_string();
    let Some(n) = contexto
        .dominio
        .relacoes
        .get(&relacao)
        .and_then(|r| r.cotas)
    else {
        return Err((400, erro(&format!("{relacao} não declara cotas"))));
    };
    let particao = particao_da_leitura(contexto, &entidade, &relacao)?;
    if let Some(saida) = em_outro_no(pedido, contexto, quem, &particao)? {
        return Err(saida);
    }
    let mapa = contexto.mapa.atual();
    let total = mapa.totais()[&particao.0];
    for cota in cotas::nomes_em(&entidade, n, total) {
        let dela = (particao.0.clone(), indice_da_particao(&cota, total));
        if !mapa.local(&dela) {
            return Err((
                409,
                json!({"erro": format!("a cota {cota} está no nó {}: as cotas precisam estar num nó só", mapa.dono(&dela))}),
            ));
        }
    }
    Ok((entidade, relacao))
}

fn so_nos(quem: &Quem) -> Result<(), Saida> {
    match quem {
        Quem::No => Ok(()),
        Quem::Participante(_) => Err((403, erro("rota dos nós"))),
    }
}

fn ler_particao_de(contexto: &Contexto, texto: &str) -> Result<ParticaoId, Saida> {
    texto
        .split_once("/p")
        .and_then(|(fonte, indice)| Some((fonte.to_string(), indice.parse().ok()?)))
        .filter(|(fonte, indice)| {
            contexto
                .mapa
                .atual()
                .totais()
                .get(fonte)
                .is_some_and(|t| indice < t)
        })
        .ok_or_else(|| (400, erro(&format!("partição desconhecida: {texto}"))))
}

/// Adota o mapa se a versão é maior: grava, troca, e o decisor passa a decidir ou deixa de decidir conforme ele.
fn adotar_mapa(contexto: &Contexto, versao: u64, mapa: BTreeMap<String, No>) -> io::Result<bool> {
    if contexto.mapa.adotar(versao, mapa)?.is_none() {
        return Ok(false);
    }
    let locais = contexto.mapa.atual().locais();
    pedir(&contexto.ordens, |r| Ordem::Adotar(locais, r))
        .map_err(|(_, e)| io::Error::other(e.to_string()))?;
    eprintln!("mapa: adotou a versão {versao}");
    Ok(true)
}

/// O outro nó respondeu 421 com a versão `deles` do mapa. Quem tem o mais velho adota o do outro. Devolve se os dois
/// ficaram com o mesmo mapa.
fn reconciliar_mapa(contexto: &Contexto, no: &str, deles: u64) -> bool {
    let nossa = contexto.mapa.atual().versao();
    if deles > nossa {
        let Ok((200, corpo)) = chamar_no(contexto, no, "GET", "/mapa", None, ESPERA_DE_OUTRO_NO)
        else {
            return false;
        };
        let Ok(novo) = serde_json::from_value::<MapaNovo>(corpo) else {
            return false;
        };
        adotar_mapa(contexto, novo.versao, novo.mapa).is_ok()
    } else if deles < nossa {
        mandar_mapa(contexto, no)
    } else {
        false
    }
}

/// Manda o mapa daqui ao nó `no`. Devolve se ele ficou com este mapa.
fn mandar_mapa(contexto: &Contexto, no: &str) -> bool {
    let mapa = contexto.mapa.atual();
    let corpo = json!({"versao": mapa.versao(), "mapa": mapa.nos()}).to_string();
    match chamar_no(
        contexto,
        no,
        "POST",
        "/mapa",
        Some(corpo.as_bytes()),
        ESPERA_DE_OUTRO_NO,
    ) {
        Ok((200, _)) => true,
        // O outro já tinha esta versão.
        Ok((409, resposta)) => resposta["versao_do_mapa"].as_u64() == Some(mapa.versao()),
        _ => false,
    }
}

/// `POST /mover`, no dono da partição: o destino copia, a partição congela, o destino alcança o total, e o mapa novo
/// vale. Antes do mapa novo, uma falha devolve tudo como estava.
fn mover(contexto: &Contexto, mudanca: &Mudanca) -> Result<Saida, Saida> {
    let particao = ler_particao_de(contexto, &mudanca.particao)?;
    let mapa = contexto.mapa.atual();
    if particao.0 == FONTE_DO_CARTORIO {
        return Err((400, erro("o cartório não muda de nó")));
    }
    let Some(destino) = mapa.nos().get(&mudanca.para) else {
        return Err((
            400,
            erro(&format!("o nó {} não está no mapa", mudanca.para)),
        ));
    };
    if mudanca.para == mapa.este() {
        return Err((400, erro("a partição já é deste nó")));
    }
    if !mapa.local(&particao) {
        return Err((
            409,
            erro(&format!(
                "a partição {} é do nó {}",
                mudanca.particao,
                mapa.dono(&particao)
            )),
        ));
    }
    if !destino.replicas.is_empty() || !mapa.nos()[mapa.este()].replicas.is_empty() {
        return Err((
            400,
            erro("um nó com réplica não recebe nem entrega partições"),
        ));
    }
    let receber = |cancelar: bool| {
        let corpo = json!({"particao": mudanca.particao, "de": mapa.este(), "cancelar": cancelar});
        chamar_no(
            contexto,
            &mudanca.para,
            "POST",
            "/receber",
            Some(corpo.to_string().as_bytes()),
            ESPERA_DE_OUTRO_NO,
        )
    };
    match receber(false) {
        Ok((200, _)) => {}
        Ok((status, corpo)) => {
            return Err((
                503,
                json!({"erro": format!("o nó {} não recebeu a partição", mudanca.para), "status": status,
                       "resposta": corpo}),
            ));
        }
        Err(e) => {
            return Err((
                503,
                erro(&format!("o nó {} não respondeu: {e}", mudanca.para)),
            ));
        }
    }
    let prazo = Instant::now() + PRAZO_DA_MUDANCA;
    let alcancou = |congelar: Option<bool>| -> Result<(), Saida> {
        let mut primeira = true;
        loop {
            let (total, copia) = match (congelar, primeira) {
                (Some(c), true) => pedir(&contexto.ordens, |r| {
                    Ordem::Congelar(particao.clone(), c, r)
                })?,
                _ => pedir(&contexto.ordens, |r| Ordem::Copia(particao.clone(), r))?,
            };
            primeira = false;
            if copia >= total {
                return Ok(());
            }
            if Instant::now() >= prazo {
                return Err((
                    503,
                    erro(&format!(
                        "o nó {} não alcançou a partição no prazo ({copia} de {total})",
                        mudanca.para
                    )),
                ));
            }
            thread::sleep(Duration::from_millis(2));
        }
    };
    // O destino alcança primeiro com as escritas correndo; depois, com a partição congelada, só o resto.
    let copiado = alcancou(None).and_then(|()| alcancou(Some(true)));
    if let Err(saida) = copiado {
        let _ = pedir(&contexto.ordens, |r| {
            Ordem::Congelar(particao.clone(), false, r)
        });
        let _ = receber(true);
        return Err(saida);
    }
    let versao = mapa.versao() + 1;
    let novo = mapa.movendo(&particao, &mudanca.para);
    if let Err(e) = adotar_mapa(contexto, versao, novo) {
        let _ = pedir(&contexto.ordens, |r| {
            Ordem::Congelar(particao.clone(), false, r)
        });
        let _ = receber(true);
        return Err((500, erro(&format!("o mapa novo não foi gravado: {e}"))));
    }
    // O mapa novo já vale aqui. O destino primeiro, depois os outros; quem não receber agora acerta o mapa no
    // primeiro 421.
    let destino_tem = mandar_mapa(contexto, &mudanca.para);
    let outros: Vec<String> = mapa
        .nos()
        .keys()
        .filter(|n| *n != mapa.este() && **n != mudanca.para)
        .cloned()
        .collect();
    for outro in &outros {
        mandar_mapa(contexto, outro);
    }
    Ok((
        200,
        json!({"particao": mudanca.particao, "para": mudanca.para, "versao": versao,
               "destino_tem_o_mapa": destino_tem}),
    ))
}

/// `POST /receber`, no destino: abre a partição sem decidi-la e puxa o fluxo dela da origem até o mapa dá-la a este
/// nó. Com `cancelar`, para de puxar e fecha.
fn receber(contexto: &Contexto, recebimento: Recebimento) -> Result<Saida, Saida> {
    let particao = ler_particao_de(contexto, &recebimento.particao)?;
    contexto
        .residencia
        .conferir(&particao)
        .map_err(|e| (400, erro(&e)))?;
    let mapa = contexto.mapa.atual();
    if !mapa.nos().contains_key(&recebimento.de) {
        return Err((
            400,
            erro(&format!("o nó {} não está no mapa", recebimento.de)),
        ));
    }
    let mut recebidas = contexto
        .recebidas
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if recebimento.cancelar {
        if let Some(parar) = recebidas.remove(&particao) {
            parar.store(true, Ordering::SeqCst);
        }
        pedir(&contexto.ordens, |r| Ordem::DesistirDeReceber(particao, r))?;
        return Ok((200, json!({"cancelado": recebimento.particao})));
    }
    if mapa.local(&particao) {
        return Err((409, erro("a partição já é deste nó")));
    }
    pedir(&contexto.ordens, |r| Ordem::Receber(particao.clone(), r))?;
    if !recebidas.contains_key(&particao) {
        let parar = Arc::new(AtomicBool::new(false));
        recebidas.insert(particao.clone(), Arc::clone(&parar));
        let contexto = contexto.para_thread();
        let (particao, de) = (particao.clone(), recebimento.de.clone());
        thread::Builder::new()
            .name("recebedor".into())
            .spawn(move || puxar_particao(&contexto, &particao, &de, &parar))
            .map_err(|e| (500, erro(&e.to_string())))?;
    }
    Ok((200, json!({"recebendo": recebimento.particao})))
}

/// Puxa a partição que chega, do nó `de`, até ela ser deste nó pelo mapa, até cancelarem, ou ao parar. Cada pedido
/// conta lá como a cópia que este nó tem.
fn puxar_particao(contexto: &Contexto, particao: &ParticaoId, de: &str, parar: &AtomicBool) {
    let (fonte, indice) = particao;
    loop {
        if parar.load(Ordering::SeqCst)
            || contexto.parando.load(Ordering::SeqCst)
            || contexto.mapa.atual().local(particao)
        {
            break;
        }
        let Ok(totais) = pedir(&contexto.ordens, Ordem::Totais) else {
            break;
        };
        let Some(total) = totais
            .into_iter()
            .find(|(f, i, _)| f == fonte && i == indice)
            .map(|(_, _, t)| t)
        else {
            break;
        };
        let alvo = format!(
            "/fluxo?fonte={fonte}&indice={indice}&desde={total}&maximo=1000&esperar={}&mudanca=1",
            ESPERA_DO_PUXADOR.as_millis()
        );
        match chamar_no(
            contexto,
            de,
            "GET",
            &alvo,
            None,
            ESPERA_DO_PUXADOR + Duration::from_secs(2),
        ) {
            Ok((200, corpo)) => {
                let entradas: Vec<Entrada> =
                    serde_json::from_value(corpo["entradas"].clone()).unwrap_or_default();
                if !entradas.is_empty() {
                    let _ = pedir(&contexto.ordens, |r| Ordem::Replicar(entradas, r));
                }
            }
            // A origem não tem mais a partição, ou não responde: o mapa novo, ou o cancelamento, decide.
            _ => {
                if dormir(Duration::from_millis(50), parar) {
                    break;
                }
            }
        }
    }
    contexto
        .recebidas
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(particao);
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
    // Quem escreve não inventa o identificador de uma pessoa (spec 53): a recusa sai antes de decidir, e o resto do
    // lote segue.
    let recusas: Vec<Option<Recusa>> = lote
        .iter()
        .map(|a| match quem {
            Quem::Participante(_) => titulares::alheia(contexto, a),
            Quem::No => None,
        })
        .collect();
    if recusas.iter().any(Option::is_some) {
        let aceitaveis: Vec<Acontecimento> = lote
            .iter()
            .zip(&recusas)
            .filter(|(_, r)| r.is_none())
            .map(|(a, _)| a.clone())
            .collect();
        let mut decididas = if aceitaveis.is_empty() {
            Vec::new()
        } else {
            decidir_nos_donos(contexto, &aceitaveis, false)?
        }
        .into_iter();
        contexto
            .agrupamento
            .contar(contexto, &aceitaveis, decididas.as_slice());
        contexto
            .quentes
            .contar(&contexto.dominio, &aceitaveis, decididas.as_slice());
        return Ok(recusas
            .into_iter()
            .map(|r| match r {
                Some(r) => decisao_json(&Decisao::Recusada(r)),
                None => decisao_json(&decididas.next().expect("uma decisão por aceitável")),
            })
            .collect());
    }
    let decisoes = decidir_nos_donos(contexto, &lote, matches!(quem, Quem::No))?;
    if matches!(quem, Quem::Participante(_)) {
        contexto.agrupamento.contar(contexto, &lote, &decisoes);
        contexto.quentes.contar(&contexto.dominio, &lote, &decisoes);
    }
    Ok(decisoes.iter().map(decisao_json).collect())
}

/// Cada parte do lote vai ao nó dono da sua partição, e as decisões voltam na ordem do lote (spec 25). Um lote que
/// outro nó trouxe só tem partições daqui; se não, o mapa dele difere deste e o lote para com 421.
fn decidir_nos_donos(
    contexto: &Contexto,
    lote: &[Acontecimento],
    de_outro_no: bool,
) -> Result<Vec<Decisao>, Saida> {
    decidir_nos_donos_com(contexto, lote, de_outro_no, true)
}

/// Com `pode_repetir`, a parte que outro nó recusou com 421 é decidida de novo uma vez, se os mapas se acertaram:
/// ela não foi decidida lá (spec 38).
fn decidir_nos_donos_com(
    contexto: &Contexto,
    lote: &[Acontecimento],
    de_outro_no: bool,
    pode_repetir: bool,
) -> Result<Vec<Decisao>, Saida> {
    let mapa = contexto.mapa.atual();
    let mut decisoes: Vec<Option<Decisao>> = vec![None; lote.len()];
    let mut por_no: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, acontecimento) in lote.iter().enumerate() {
        match particao_do_acontecimento(&contexto.dominio, mapa.totais(), acontecimento) {
            Err(recusa) => decisoes[i] = Some(*recusa),
            Ok(particao) => {
                if de_outro_no && !mapa.local(&particao) {
                    return Err(nao_e_daqui(contexto, &particao));
                }
                por_no.entry(mapa.dono(&particao)).or_default().push(i);
            }
        }
    }
    let este = mapa.este();
    let resultados = thread::scope(|escopo| {
        let remotos: Vec<_> = por_no
            .iter()
            .filter(|(no, _)| **no != este)
            .map(|(&no, indices)| {
                let parte: Vec<&Acontecimento> = indices.iter().map(|&i| &lote[i]).collect();
                let corpo = serde_json::to_vec(&parte).expect("acontecimento vira JSON");
                let esperadas = indices.len();
                let fio = escopo.spawn(move || match levar_lote(contexto, no, &corpo, esperadas) {
                    Err((421, resposta))
                        if pode_repetir && resposta["mapa_reconciliado"] == json!(true) =>
                    {
                        let parte: Vec<Acontecimento> = parte.into_iter().cloned().collect();
                        decidir_nos_donos_com(contexto, &parte, de_outro_no, false)
                    }
                    resultado => resultado,
                });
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
