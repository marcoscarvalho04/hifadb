//! Spec 29-replica-em-container, no mesmo processo: o nó B com uma réplica que disputa o arrendamento com ele, e o nó A
//! levando a ela o que é do nó B depois da troca. Os nós falam por TCP, como nos containers.
//!
//! O nó A tem `marketplace/p0`; o nó B (e a réplica dele), `banco/p0`.

mod comum;
mod varios_nos;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use comum::*;
use porta::arrendamento::ConfiguracaoDeArrendamento;
use porta::{Configuracao, Origem, Participante, Porta};
use serde_json::{Value, json};
use varios_nos::*;

const TOTAIS: [(&str, u32); 2] = [("banco", 1), ("marketplace", 1)];
const DURACAO_MS: u64 = 600;

struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "porta-troca-entre-nos-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&p);
        // Existe desde o início, como o volume compartilhado dos containers.
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }

    fn arrendamento(&self, dono: &str) -> ConfiguracaoDeArrendamento {
        ConfiguracaoDeArrendamento {
            diretorio: self.0.clone(),
            duracao_ms: DURACAO_MS,
            dono: dono.into(),
        }
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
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

struct Trio {
    a: Ambiente,
    b: Ambiente,
    replica: Ambiente,
    eb: String,
    _pasta: Pasta,
}

fn trio() -> Trio {
    trio_na_ordem(false)
}

/// Com `replica_primeiro`, a réplica sobe antes do nó B.
fn trio_na_ordem(replica_primeiro: bool) -> Trio {
    let pasta = Pasta::nova();
    let (ea, eb, er) = (endereco_livre(), endereco_livre(), endereco_livre());
    let mapa: [(&str, &str, &[&str]); 2] =
        [("a", &ea, &["marketplace/p0"]), ("b", &eb, &["banco/p0"])];
    let replicas = [("b", er.as_str())];
    let dominio = dominio_da_compra();
    let subir_b = || {
        no_com("b", &dominio, &TOTAIS, &mapa, &replicas, |c| {
            com_replica_autorizada(c);
            c.replicas_exigidas = 1;
            c.arrendamento = Some(pasta.arrendamento("b"));
        })
    };
    let subir_replica = || {
        no_com("b", &dominio, &TOTAIS, &mapa, &replicas, |c| {
            com_replica_autorizada(c);
            c.endereco = er.clone();
            c.replica_de = Some(Origem {
                endereco: eb.clone(),
                token: "t-replica".into(),
            });
            c.arrendamento = Some(pasta.arrendamento("b-replica"));
        })
    };
    let (b, replica) = if replica_primeiro {
        let replica = subir_replica();
        // Mais que um arrendamento inteiro sem decisor: se a réplica fosse tomar a época, já teria tomado.
        std::thread::sleep(std::time::Duration::from_millis(2 * DURACAO_MS));
        (subir_b(), replica)
    } else {
        let b = subir_b();
        (b, subir_replica())
    };
    let a = no_com("a", &dominio, &TOTAIS, &mapa, &replicas, |_| {});
    Trio {
        a,
        b,
        replica,
        eb,
        _pasta: pasta,
    }
}

fn emitir(no: &Ambiente, reais: i64) -> (u16, Value) {
    escrever(no, "t-emissor", &emissao(CARTAO, reais))
}

/// Duas emissões aceitas pelo nó A antes da parada, o total do nó B na hora, e a troca: o nó B para, e a escrita
/// mandada ao nó A volta aceita quando a réplica assume. Devolve o total antes da parada e a resposta da escrita.
fn troca(trio: &mut Trio) -> (u64, Value) {
    assert_eq!(emitir(&trio.a, 100).0, 200);
    assert_eq!(emitir(&trio.a, 7).0, 200);
    let antes = entradas(&trio.b, "banco", 0);
    trio.b.porta.take().unwrap().parar();
    let resposta = std::cell::RefCell::new(None);
    esperar(
        "a réplica assumir e aceitar a escrita levada pelo nó A",
        || {
            let (status, corpo) = emitir(&trio.a, 8);
            let aceita = status == 200;
            if aceita {
                *resposta.borrow_mut() = Some(corpo);
            }
            aceita
        },
    );
    (antes, resposta.into_inner().unwrap())
}

#[test]
fn c1_replica_recusa_escrita_com_o_endereco_do_decisor() {
    let trio = trio();
    let (status, corpo) = emitir(&trio.replica, 100);
    assert_eq!(status, 421, "{corpo}");
    assert_eq!(corpo["decisor"], json!(trio.eb));
}

#[test]
fn c2_replica_acompanha_o_no_b() {
    let trio = trio();
    for reais in [100, 7, 3] {
        assert_eq!(emitir(&trio.a, reais).0, 200);
    }
    let total = entradas(&trio.b, "banco", 0);
    assert_eq!(total, 3);
    esperar("a réplica chegar ao total do nó B", || {
        entradas(&trio.replica, "banco", 0) == total
    });
}

#[test]
fn c3_escrita_levada_pelo_no_a_e_aceita_depois_da_troca() {
    let mut trio = trio();
    let (_, corpo) = troca(&mut trio);
    assert_eq!(corpo["aceita"], json!(true), "{corpo}");
}

#[test]
fn c4_o_confirmado_antes_da_parada_continua_la() {
    let mut trio = trio();
    let (antes, _) = troca(&mut trio);
    assert_eq!(antes, 2);
    // As duas emissões aceitas antes da parada, na ordem, no registro da nova decisora.
    let (status, corpo) = trio.replica.cliente().pedir(
        "GET",
        "/fluxo?fonte=banco&indice=0&desde=0&maximo=10",
        Some("t-replica"),
        None,
    );
    assert_eq!(status, 200, "{corpo}");
    let limites: Vec<&Value> = corpo["entradas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["dados"]["limite"])
        .collect();
    assert_eq!(limites[..2], [&brl(100), &brl(7)], "{corpo}");
    // E o nó A lê o valor da última escrita, aceita pela réplica.
    assert_eq!(valor(&trio.a, CARTAO, "limite_disponivel"), brl(8));
}

#[test]
fn c5_numeracao_continua_depois_da_troca() {
    let mut trio = trio();
    let (antes, corpo) = troca(&mut trio);
    assert_eq!(corpo["id"], json!(format!("banco/p0/{}", antes + 1)));
}

#[test]
fn c6_replica_diz_que_decide_depois_da_troca() {
    let mut trio = trio();
    assert_eq!(saude(&trio.replica)["decidindo"], json!(false));
    troca(&mut trio);
    assert_eq!(saude(&trio.replica)["decidindo"], json!(true));
}

#[test]
fn c7_com_o_no_b_parado_o_no_a_aceita_o_que_e_dele() {
    let mut trio = trio();
    trio.b.porta.take().unwrap().parar();
    let (status, corpo) = escrever(&trio.a, "t-checkout", &pedido_da_compra());
    assert_eq!(status, 200, "{corpo}");
}

#[test]
fn c8_inscrito_no_a_recebe_aviso_do_que_a_replica_aceitou() {
    let mut trio = trio();
    let inscricao = json!({"relacao": "limite_disponivel", "proposito": "atendimento"});
    let (status, _) =
        trio.a
            .cliente()
            .pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao));
    assert_eq!(status, 200);
    troca(&mut trio);
    esperar("o aviso do limite 8, aceito pela réplica", || {
        let (_, corpo) =
            trio.a
                .cliente()
                .pedir("GET", "/avisos?desde=0&esperar=0", Some("t-risco"), None);
        corpo["avisos"].as_array().unwrap().iter().any(|a| {
            a["entidade"] == CARTAO && a["relacao"] == "limite_disponivel" && a["valor"] == brl(8)
        })
    });
}

#[test]
fn c9_o_no_b_nao_volta_como_decisor_com_a_replica_decidindo() {
    let mut trio = trio();
    troca(&mut trio);
    assert!(Porta::iniciar(trio.b.configuracao.clone()).is_err());
}

#[test]
fn c10_replica_que_sobe_antes_nao_toma_o_lugar_do_no_b() {
    let trio = trio_na_ordem(true);
    assert_eq!(saude(&trio.b)["decidindo"], json!(true));
    assert_eq!(saude(&trio.replica)["decidindo"], json!(false));
    assert_eq!(emitir(&trio.a, 100).0, 200);
}
