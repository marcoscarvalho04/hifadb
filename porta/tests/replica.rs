//! Spec 23-replica-e-troca-de-decisor, critérios C4 a C15 (a porta).

mod comum;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use comum::*;
use porta::arrendamento::{Candidata, ConfiguracaoDeArrendamento};
use porta::{Configuracao, Origem, Participante, Porta};
use serde_json::{Value, json};

/// A duração do arrendamento de `implantacao/config`. Com 600 ms, uma máquina carregada atrasava a renovação além da
/// folga, e o decisor se depunha no meio do teste, como deve: o prazo curto testava a máquina, e não a troca.
const DURACAO_MS: u64 = 2_000;

struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "porta-arrendamento-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&p);
        Pasta(p)
    }

    fn arrendamento(&self, dono: &str) -> ConfiguracaoDeArrendamento {
        ConfiguracaoDeArrendamento::em_diretorio(&self.0, DURACAO_MS, dono)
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

/// O decisor e a réplica dele; com `pasta`, os dois disputam o mesmo arrendamento.
fn par(exigir: bool, pasta: Option<&Pasta>) -> (Ambiente, Ambiente) {
    let decisor = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replicas_exigidas = usize::from(exigir);
        c.arrendamento = pasta.map(|p| p.arrendamento("a"));
    });
    let endereco = decisor.endereco().to_string();
    let replica = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replica_de = Some(Origem {
            endereco,
            token: "t-replica".into(),
        });
        c.arrendamento = pasta.map(|p| p.arrendamento("b"));
    });
    (decisor, replica)
}

fn saude(a: &Ambiente) -> Value {
    let (status, corpo) = a.cliente().pedir("GET", "/saude", Some("t-risco"), None);
    assert_eq!(status, 200);
    corpo
}

fn total_do_banco(a: &Ambiente) -> u64 {
    let corpo = saude(a);
    corpo["particoes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["fonte"] == "banco")
        .unwrap()["entradas"]
        .as_u64()
        .unwrap()
}

fn esperar(condicao: impl Fn() -> bool) {
    let fim = Instant::now() + Duration::from_secs(10);
    while !condicao() {
        assert!(Instant::now() < fim, "a condição não chegou em 10 s");
        std::thread::sleep(Duration::from_millis(20));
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

fn posicao(id: &Value) -> u64 {
    id.as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn c4_fluxo_so_para_replica() {
    let decisor = Ambiente::com(com_replica_autorizada);
    let alvo = "/fluxo?fonte=banco&indice=0&desde=0";
    assert_eq!(
        decisor
            .cliente()
            .pedir("GET", alvo, Some("t-risco"), None)
            .0,
        403
    );
    assert_eq!(
        decisor
            .cliente()
            .pedir("GET", alvo, Some("t-replica"), None)
            .0,
        200
    );
}

#[test]
fn c5_replica_alcanca_o_decisor() {
    let (decisor, replica) = par(false, None);
    for reais in [100, 200, 300] {
        assert_eq!(emitir(&decisor, reais).0, 200);
    }
    let totais = |a: &Ambiente| -> Vec<(Value, Value, Value)> {
        saude(a)["particoes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["fonte"].clone(),
                    p["indice"].clone(),
                    p["entradas"].clone(),
                )
            })
            .collect()
    };
    assert_eq!(total_do_banco(&decisor), 3);
    esperar(|| totais(&replica) == totais(&decisor));
}

#[test]
fn c6_escrita_na_replica_vai_para_o_decisor() {
    let (decisor, replica) = par(false, None);
    let (status, corpo) = emitir(&replica, 100);
    assert_eq!(status, 421);
    assert_eq!(corpo["decisor"], json!(decisor.endereco().to_string()));
}

#[test]
fn c7_ler_ate_a_propria_escrita() {
    let (decisor, replica) = par(false, None);
    let (status, corpo) = emitir(&decisor, 777);
    assert_eq!(status, 200);
    let id = corpo["id"].as_str().unwrap();
    let alvo = format!(
        "/ler?entidade={CARTAO}&relacao=limite_disponivel&proposito=atendimento&ate={id}&esperar=5000"
    );
    let (status, corpo) = replica.cliente().pedir("GET", &alvo, Some("t-risco"), None);
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo["valor"], brl(777));
}

#[test]
fn c8_posicao_que_nao_chega_e_504() {
    let (_decisor, replica) = par(false, None);
    let alvo = format!(
        "/ler?entidade={CARTAO}&relacao=limite_disponivel&proposito=atendimento&ate=banco/p0/999&esperar=200"
    );
    let (status, corpo) = replica.cliente().pedir("GET", &alvo, Some("t-risco"), None);
    assert_eq!(status, 504);
    assert!(corpo["posicao"].is_u64(), "{corpo}");
    assert!(corpo.get("valor").is_none());
}

#[test]
fn c9_aceita_so_depois_de_estar_na_replica() {
    let (decisor, replica) = par(true, None);
    for reais in 1..=5 {
        let (status, corpo) = emitir(&decisor, reais);
        assert_eq!(status, 200, "{corpo}");
        assert!(total_do_banco(&replica) >= posicao(&corpo["id"]));
    }
}

#[test]
fn c10_uma_epoca_um_dono() {
    let pasta = Pasta::nova();
    let candidatos: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|dono| {
            let configuracao = pasta.arrendamento(dono);
            std::thread::spawn(move || {
                Candidata::nova(&configuracao)
                    .unwrap()
                    .tomar(1)
                    .unwrap()
                    .is_some()
            })
        })
        .collect();
    let donos = candidatos
        .into_iter()
        .map(|c| c.join().unwrap())
        .filter(|venceu| *venceu)
        .count();
    assert_eq!(donos, 1);
}

#[test]
fn c11_decisor_superado_recusa() {
    let pasta = Pasta::nova();
    let decisor = Ambiente::com(|c| c.arrendamento = Some(pasta.arrendamento("a")));
    assert_eq!(emitir(&decisor, 1).0, 200);
    let antes = total_do_banco(&decisor);
    assert!(
        Candidata::nova(&pasta.arrendamento("x"))
            .unwrap()
            .tomar(2)
            .unwrap()
            .is_some()
    );
    std::thread::sleep(Duration::from_millis(DURACAO_MS / 2));
    assert_eq!(emitir(&decisor, 2).0, 503);
    assert_eq!(total_do_banco(&decisor), antes);
}

/// O decisor confirma escritas, para, e a réplica assume. Devolve a nova decisora e as posições confirmadas.
fn troca(pasta: &Pasta) -> (Ambiente, Vec<u64>) {
    let (mut decisor, replica) = par(true, Some(pasta));
    let confirmadas: Vec<u64> = (1..=4)
        .map(|reais| {
            let (status, corpo) = emitir(&decisor, reais);
            assert_eq!(status, 200, "{corpo}");
            posicao(&corpo["id"])
        })
        .collect();
    decisor.porta.take().unwrap().parar();
    esperar(|| saude(&replica)["decidindo"] == json!(true));
    (replica, confirmadas)
}

#[test]
fn c12_replica_assume_depois_do_vencimento() {
    let pasta = Pasta::nova();
    let (nova, _) = troca(&pasta);
    assert_eq!(emitir(&nova, 50).0, 200);
    let (epoca, dono) = Candidata::nova(&pasta.arrendamento("leitor"))
        .unwrap()
        .mais_alta()
        .unwrap()
        .map(|(n, e)| (n, e.dono))
        .unwrap();
    assert_eq!((epoca, dono.as_str()), (2, "b"));
}

#[test]
fn c13_nada_confirmado_se_perde_na_troca() {
    let pasta = Pasta::nova();
    let (nova, confirmadas) = troca(&pasta);
    assert!(total_do_banco(&nova) >= *confirmadas.iter().max().unwrap());
    assert_eq!(
        ler(&mut nova.cliente(), CARTAO, "limite_disponivel"),
        brl(4)
    );
}

#[test]
fn c14_numeracao_continua() {
    let pasta = Pasta::nova();
    let (nova, _) = troca(&pasta);
    let antes = total_do_banco(&nova);
    let (status, corpo) = emitir(&nova, 60);
    assert_eq!(status, 200);
    assert_eq!(corpo["id"], json!(format!("banco/p0/{}", antes + 1)));
}

#[test]
fn c15_segundo_decisor_nao_sobe() {
    let pasta = Pasta::nova();
    let decisor = Ambiente::com(|c| c.arrendamento = Some(pasta.arrendamento("a")));
    let mut outra = decisor.configuracao.clone();
    outra.diretorio = decisor.diretorio.join("outro");
    outra.arrendamento = Some(pasta.arrendamento("c"));
    assert!(Porta::iniciar(outra).is_err());
}
