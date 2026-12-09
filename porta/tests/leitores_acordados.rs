//! Spec 35-leitores-acordados, critérios C1 a C3: a escrita acorda os leitores da porta, e o aviso chega em
//! milissegundos, sem esperar a volta de 50 ms.

mod comum;

use std::time::{Duration, Instant};

use comum::*;
use porta::{Configuracao, Origem, Participante};
use serde_json::json;

const ESCRITAS: usize = 20;
/// O C2 conta escritas abaixo de 20 ms: com 100, cinco picos do disco cabem e uma volta de 50 ms não.
const ESCRITAS_DO_C2: usize = 100;

/// Os testes deste arquivo medem milissegundos: rodam um de cada vez, para um não medir o disco ocupado pelas
/// escritas sincronizadas do outro.
static UM_DE_CADA_VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn sozinho() -> std::sync::MutexGuard<'static, ()> {
    UM_DE_CADA_VEZ.lock().unwrap_or_else(|e| e.into_inner())
}

fn mediana(mut amostras: Vec<Duration>) -> Duration {
    amostras.sort();
    amostras[amostras.len() / 2]
}

fn emitir(a: &Ambiente, reais: i64) {
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(CARTAO, reais)),
    );
    assert_eq!(status, 200, "{corpo}");
}

fn inscrever(a: &Ambiente) {
    let inscricao = json!({"relacao": "limite_disponivel", "proposito": "atendimento"});
    let (status, corpo) =
        a.cliente()
            .pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao));
    assert_eq!(status, 200, "{corpo}");
}

/// Para cada escrita em `escrita`, quanto leva da resposta dela até o aviso chegar a quem espera em `aviso`.
fn latencias(escrita: &Ambiente, aviso: &Ambiente) -> Vec<Duration> {
    let mut desde = 0;
    let mut cliente = aviso.cliente();
    (1..=ESCRITAS as i64)
        .map(|reais| {
            emitir(escrita, reais);
            let inicio = Instant::now();
            loop {
                let alvo = format!("/avisos?desde={desde}&esperar=2000");
                let (status, corpo) = cliente.pedir("GET", &alvo, Some("t-risco"), None);
                assert_eq!(status, 200, "{corpo}");
                let chegaram = corpo["avisos"].as_array().unwrap().len();
                desde += chegaram;
                if chegaram > 0 {
                    return inicio.elapsed();
                }
                assert!(
                    inicio.elapsed() < Duration::from_secs(5),
                    "o aviso não chegou"
                );
            }
        })
        .collect()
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
fn c1_aviso_de_escrita_deste_no_em_menos_de_20_ms() {
    let _vez = sozinho();
    let a = Ambiente::novo();
    inscrever(&a);
    let mediana = mediana(latencias(&a, &a));
    assert!(mediana < Duration::from_millis(20), "mediana {mediana:?}");
}

#[test]
fn c2_atraso_dos_avisos_zera_em_menos_de_20_ms() {
    let _vez = sozinho();
    let a = Ambiente::novo();
    inscrever(&a);
    // Uma conexão só para as consultas: uma por consulta esgota as portas locais em 100 escritas.
    let mut saude_de = a.cliente();
    let amostras: Vec<Duration> = (1..=ESCRITAS_DO_C2 as i64)
        .map(|reais| {
            emitir(&a, reais);
            let inicio = Instant::now();
            loop {
                let (_, saude) = saude_de.pedir("GET", "/saude", Some("t-risco"), None);
                if saude["atraso"]["avisos"] == json!(0) {
                    return inicio.elapsed();
                }
                assert!(inicio.elapsed() < Duration::from_secs(5), "{saude}");
            }
        })
        .collect();
    // Emenda de 2026-12-08: ao menos 95 de 100 abaixo de 20 ms, e mediana abaixo de 5 ms. O que passa disso é a
    // sincronização da caixa de avisos com o disco, que no Windows às vezes leva de 20 a 130 ms; se o aviso voltasse
    // a esperar a volta de 50 ms, a maioria passaria de 20 ms.
    let abaixo = amostras
        .iter()
        .filter(|d| **d < Duration::from_millis(20))
        .count();
    assert!(
        abaixo >= 95,
        "{abaixo} de {ESCRITAS_DO_C2} abaixo de 20 ms: {amostras:?}"
    );
    assert!(
        mediana(amostras.clone()) < Duration::from_millis(5),
        "{amostras:?}"
    );
}

#[test]
fn c3_fluxo_aplicado_na_replica_acorda_os_leitores_dela() {
    let _vez = sozinho();
    let decisor = Ambiente::com(com_replica_autorizada);
    let endereco = decisor.endereco().to_string();
    let replica = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replica_de = Some(Origem {
            endereco,
            token: "t-replica".into(),
        });
    });
    inscrever(&replica);
    let mediana = mediana(latencias(&decisor, &replica));
    assert!(mediana < Duration::from_millis(20), "mediana {mediana:?}");
}
