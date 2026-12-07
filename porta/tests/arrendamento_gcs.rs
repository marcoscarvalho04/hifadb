//! Spec 33-replica-entre-maquinas, critérios C1 a C7: o arrendamento num balde do GCS. O GCS aqui é falso, no mesmo
//! processo, com o que o arrendamento usa da API JSON: criar com `ifGenerationMatch`, listar por prefixo, ler o
//! conteúdo, e o token do servidor de metadados.

mod comum;

use std::collections::BTreeMap;
use std::io::BufReader;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use comum::*;
use porta::arrendamento::{Candidata, ConfiguracaoDeArrendamento, ConfiguracaoDoGcs};
use porta::http::{ler_pedido, responder};
use porta::{Configuracao, Origem, Participante, Porta};
use serde_json::{Value, json};

const BALDE: &str = "balde-de-teste";
/// A mínima no GCS: renova a cada 1 s, e cada renovação vale 3,2 s.
const DURACAO: u64 = porta::arrendamento::DURACAO_MINIMA_NO_GCS_MS;

#[derive(Default)]
struct Estado {
    /// Nome do objeto → geração e conteúdo.
    objetos: Mutex<BTreeMap<String, (u64, Value)>>,
    geracao: AtomicU64,
    fora_do_ar: AtomicBool,
    tokens_dados: AtomicUsize,
    /// Em quantos segundos vence o token dado.
    validade_do_token: AtomicU64,
}

struct GcsFalso {
    endereco: String,
    estado: Arc<Estado>,
}

impl GcsFalso {
    fn novo() -> GcsFalso {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = format!("http://{}", ouvinte.local_addr().unwrap());
        let estado = Arc::new(Estado::default());
        estado.validade_do_token.store(3600, Ordering::SeqCst);
        let atendido = Arc::clone(&estado);
        thread::spawn(move || {
            for conexao in ouvinte.incoming() {
                let Ok(conexao) = conexao else { return };
                let estado = Arc::clone(&atendido);
                thread::spawn(move || {
                    let mut escrita = conexao.try_clone().unwrap();
                    let mut leitor = BufReader::new(conexao);
                    while let Ok(pedido) = ler_pedido(&mut leitor) {
                        let (status, corpo) = atender(&estado, &pedido);
                        if responder(&mut escrita, status, &corpo, false).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        GcsFalso { endereco, estado }
    }

    fn configuracao(&self, dono: &str, duracao_ms: u64) -> ConfiguracaoDeArrendamento {
        ConfiguracaoDeArrendamento {
            diretorio: None,
            gcs: Some(ConfiguracaoDoGcs {
                balde: BALDE.into(),
                prefixo: "no-b".into(),
                api: self.endereco.clone(),
                metadados: self.endereco.clone(),
            }),
            duracao_ms,
            dono: dono.into(),
        }
    }

    fn candidata(&self, dono: &str) -> Arc<Candidata> {
        Candidata::nova(&self.configuracao(dono, DURACAO)).unwrap()
    }

    fn fora_do_ar(&self, fora: bool) {
        self.estado.fora_do_ar.store(fora, Ordering::SeqCst);
    }

    /// Outra gravação do objeto da época `n`, com o mesmo conteúdo: só a geração muda.
    fn regravar_por_fora(&self, n: u64) {
        let mut objetos = self.estado.objetos.lock().unwrap();
        let objeto = objetos
            .get_mut(&format!("no-b/epoca-{n:020}.json"))
            .unwrap();
        objeto.0 = self.estado.geracao.fetch_add(1, Ordering::SeqCst) + 1;
    }
}

fn atender(estado: &Estado, pedido: &porta::http::Pedido) -> (u16, Value) {
    if estado.fora_do_ar.load(Ordering::SeqCst) {
        return (503, json!({"error": "fora do ar"}));
    }
    let caminho = pedido.caminho.as_str();
    if caminho == "/computeMetadata/v1/instance/service-accounts/default/token" {
        if pedido.cabecalhos.get("metadata-flavor").map(String::as_str) != Some("Google") {
            return (403, json!({}));
        }
        let n = estado.tokens_dados.fetch_add(1, Ordering::SeqCst);
        let validade = estado.validade_do_token.load(Ordering::SeqCst);
        return (
            200,
            json!({"access_token": format!("ficha-{n}"), "expires_in": validade, "token_type": "Bearer"}),
        );
    }
    let autorizado = pedido
        .cabecalhos
        .get("authorization")
        .is_some_and(|a| a.starts_with("Bearer ficha-"));
    if !autorizado {
        return (401, json!({"error": "sem token"}));
    }
    let objetos_do_balde = format!("/storage/v1/b/{BALDE}/o");
    let mut objetos = estado.objetos.lock().unwrap();
    match (pedido.metodo.as_str(), caminho) {
        ("POST", c) if c == format!("/upload/storage/v1/b/{BALDE}/o") => {
            let nome = pedido.consulta["name"].clone();
            let condicao: u64 = pedido.consulta["ifGenerationMatch"].parse().unwrap();
            let atual = objetos.get(&nome).map_or(0, |(g, _)| *g);
            if condicao != atual {
                return (412, json!({"error": "conditionNotMet"}));
            }
            let geracao = estado.geracao.fetch_add(1, Ordering::SeqCst) + 1;
            objetos.insert(
                nome.clone(),
                (geracao, serde_json::from_slice(&pedido.corpo).unwrap()),
            );
            (
                200,
                json!({"name": nome, "generation": geracao.to_string()}),
            )
        }
        ("GET", c) if c == objetos_do_balde => {
            let prefixo = pedido.consulta.get("prefix").cloned().unwrap_or_default();
            let itens: Vec<Value> = objetos
                .keys()
                .filter(|n| n.starts_with(&prefixo))
                .map(|n| json!({"name": n}))
                .collect();
            if itens.is_empty() {
                (200, json!({}))
            } else {
                (200, json!({"items": itens}))
            }
        }
        ("GET", c) if c.starts_with(&format!("{objetos_do_balde}/")) => {
            let nome = &c[objetos_do_balde.len() + 1..];
            match objetos.get(nome) {
                Some((_, conteudo))
                    if pedido.consulta.get("alt").map(String::as_str) == Some("media") =>
                {
                    (200, conteudo.clone())
                }
                _ => (404, json!({"error": "não existe"})),
            }
        }
        _ => (404, json!({"error": "rota"})),
    }
}

fn emitir(a: &Ambiente, reais: i64) -> (u16, Value) {
    a.cliente().pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, reais)),
    )
}

fn decidindo(a: &Ambiente) -> bool {
    let (status, corpo) = a.cliente().pedir("GET", "/saude", Some("t-risco"), None);
    assert_eq!(status, 200);
    corpo["decidindo"] == json!(true)
}

fn com_replica_autorizada(c: &mut Configuracao) {
    c.participantes.insert(
        "t-replica".into(),
        Participante {
            nome: "sistema:replica".into(),
            propositos: Default::default(),
            replica: true,
        },
    );
}

#[test]
fn c1_diretorio_e_gcs_juntos_ou_nenhum_sao_recusados() {
    let gcs = GcsFalso::novo();
    let mut os_dois = gcs.configuracao("a", DURACAO);
    os_dois.diretorio = Some(std::env::temp_dir());
    let mut nenhum = gcs.configuracao("a", DURACAO);
    nenhum.gcs = None;
    let ambiente = Ambiente::novo();
    for arrendamento in [os_dois, nenhum] {
        assert!(Candidata::nova(&arrendamento).is_err());
        let mut configuracao = ambiente.configuracao.clone();
        configuracao.diretorio = ambiente.diretorio.join("outro");
        configuracao.arrendamento = Some(arrendamento);
        let recusa = Porta::iniciar(configuracao).err().expect("a porta subiu");
        assert_eq!(recusa.kind(), std::io::ErrorKind::InvalidInput, "{recusa}");
    }
    // Só o GCS, aceito; mas não com uma duração que renove mais de uma vez por segundo.
    assert!(Candidata::nova(&gcs.configuracao("a", DURACAO)).is_ok());
    assert!(Candidata::nova(&gcs.configuracao("a", DURACAO - 1)).is_err());
}

#[test]
fn c2_so_uma_candidata_toma_a_epoca() {
    let gcs = GcsFalso::novo();
    let disputas: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|dono| {
            let candidata = gcs.candidata(dono);
            thread::spawn(move || candidata.tomar(1).unwrap().is_some())
        })
        .collect();
    let vencedoras = disputas
        .into_iter()
        .map(|d| d.join().unwrap())
        .filter(|venceu| *venceu)
        .count();
    assert_eq!(vencedoras, 1);
}

#[test]
fn c3_epoca_maior_depoe_quem_renova() {
    let gcs = GcsFalso::novo();
    let mut dona = gcs.candidata("a").tomar(1).unwrap().unwrap();
    assert!(dona.renovar().unwrap());
    assert!(gcs.candidata("b").tomar(2).unwrap().is_some());
    assert!(!dona.renovar().unwrap());
}

#[test]
fn c4_geracao_mudada_depoe_quem_renova() {
    let gcs = GcsFalso::novo();
    let mut dona = gcs.candidata("a").tomar(1).unwrap().unwrap();
    assert!(dona.renovar().unwrap());
    gcs.regravar_por_fora(1);
    assert!(!dona.renovar().unwrap());
}

#[test]
fn c5_falha_passageira_ao_renovar_nao_depoe() {
    let gcs = GcsFalso::novo();
    let decisor = Ambiente::com(|c| c.arrendamento = Some(gcs.configuracao("a", DURACAO)));
    assert_eq!(emitir(&decisor, 1).0, 200);
    gcs.fora_do_ar(true);
    // Mais que uma volta de renovação sem o GCS, e menos que a validade.
    thread::sleep(Duration::from_millis(1_500));
    let (status, corpo) = emitir(&decisor, 2);
    assert_eq!(
        status, 200,
        "dentro da validade, o decisor continua: {corpo}"
    );
    gcs.fora_do_ar(false);
    // Passada a validade de antes da falha, só decide quem renovou depois dela.
    thread::sleep(Duration::from_millis(4_000));
    let (status, corpo) = emitir(&decisor, 3);
    assert_eq!(status, 200, "{corpo}");
}

#[test]
fn c6_sem_o_gcs_a_replica_nao_assume() {
    let gcs = GcsFalso::novo();
    let mut decisor = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.arrendamento = Some(gcs.configuracao("a", DURACAO));
    });
    let endereco = decisor.endereco().to_string();
    let replica = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replica_de = Some(Origem {
            endereco,
            token: "t-replica".into(),
        });
        c.arrendamento = Some(gcs.configuracao("b", DURACAO));
    });
    gcs.fora_do_ar(true);
    decisor.porta.take().unwrap().parar();
    // Um arrendamento e meio vencido, e o GCS sem responder.
    thread::sleep(Duration::from_millis(DURACAO * 3 / 2));
    assert!(!decidindo(&replica));
    gcs.fora_do_ar(false);
    let fim = Instant::now() + Duration::from_secs(10);
    while !decidindo(&replica) {
        assert!(
            Instant::now() < fim,
            "com o GCS de volta, a réplica não assumiu"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn c7_token_reusado_ate_60_s_antes_de_vencer() {
    let gcs = GcsFalso::novo();
    let candidata = gcs.candidata("a");
    candidata.mais_alta().unwrap();
    candidata.tomar(1).unwrap().unwrap();
    candidata.mais_alta().unwrap();
    assert_eq!(gcs.estado.tokens_dados.load(Ordering::SeqCst), 1);

    // Um token que vence em 30 s já está dentro da folga: cada uso pede outro.
    let curto = GcsFalso::novo();
    curto.estado.validade_do_token.store(30, Ordering::SeqCst);
    let candidata = curto.candidata("a");
    candidata.mais_alta().unwrap();
    candidata.mais_alta().unwrap();
    assert_eq!(curto.estado.tokens_dados.load(Ordering::SeqCst), 2);
}
