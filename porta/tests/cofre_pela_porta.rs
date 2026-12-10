//! Spec 54-cofre-pela-porta, critérios C1 a C13: guardar e ler conteúdo pessoal pela porta, com o propósito igual à
//! finalidade, e um registro de cada leitura.

mod comum;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use comum::*;
use serde_json::{Value, json};

const NOME: &str = "Ana Beatriz Conceição Prado";

fn emitir(a: &Ambiente, chave: &str) -> String {
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/titular",
        Some("t-loja"),
        Some(&json!({"tipo": "pessoa", "chave": chave, "proposito": "atendimento"})),
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["entidade"].as_str().unwrap().to_string()
}

fn guardar(a: &Ambiente, corpo: &Value) -> (u16, Value) {
    a.cliente()
        .pedir("POST", "/cofre", Some("t-loja"), Some(corpo))
}

fn guardado(a: &Ambiente, titular: &str) -> String {
    let (status, corpo) = guardar(
        a,
        &json!({"titular": titular, "finalidade": "cobranca", "texto": NOME, "proposito": "cobranca"}),
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["referencia"].as_str().unwrap().to_string()
}

fn ler(a: &Ambiente, token: Option<&str>, referencia: &str, proposito: &str) -> (u16, Value) {
    a.cliente().pedir(
        "GET",
        &format!("/cofre?referencia={referencia}&proposito={proposito}"),
        token,
        None,
    )
}

/// A travessia a partir do titular, até ela trazer `procurado` (a vizinhança é lida em outra thread).
fn travessia_com(a: &Ambiente, titular: &str, procurado: &str) -> Value {
    let prazo = Instant::now() + Duration::from_secs(5);
    loop {
        let (status, corpo) = a.cliente().pedir(
            "POST",
            "/atravessar",
            Some("t-loja"),
            Some(
                &json!({"origem": titular, "proposito": "atendimento", "saltos": 1,
                         "detalhe": true, "acontecimentos": 10}),
            ),
        );
        assert_eq!(status, 200, "{corpo}");
        if corpo.to_string().contains(procurado) {
            return corpo;
        }
        assert!(Instant::now() < prazo, "{corpo}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn c1_guardar_devolve_referencia_do_cofre() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let n = referencia
        .strip_prefix(&format!("cofre:{pessoa}/"))
        .unwrap_or_else(|| panic!("{referencia}"));
    assert!(n.parse::<u64>().is_ok_and(|n| n >= 1), "{referencia}");
}

#[test]
fn c2_guardar_com_proposito_diferente_da_finalidade_e_403() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let (status, corpo) = guardar(
        &a,
        &json!({"titular": pessoa, "finalidade": "cobranca", "texto": NOME, "proposito": "entrega"}),
    );
    assert_eq!(status, 403, "{corpo}");
}

#[test]
fn c3_guardar_para_titular_nao_emitido_e_400() {
    let a = ambiente_com_titulares(|_| {});
    let (status, corpo) = guardar(
        &a,
        &json!({"titular": "pessoa:ana", "finalidade": "cobranca", "texto": NOME, "proposito": "cobranca"}),
    );
    assert_eq!(status, 400, "{corpo}");
    assert_eq!(corpo["regra"], json!("titular_nao_emitido"), "{corpo}");
}

#[test]
fn c4_validade_vencida_responde_como_esquecida() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let agora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let (status, corpo) = guardar(
        &a,
        &json!({"titular": pessoa, "finalidade": "cobranca", "texto": NOME, "proposito": "cobranca",
                "validade": agora - 1}),
    );
    assert_eq!(status, 200, "{corpo}");
    let referencia = corpo["referencia"].as_str().unwrap();
    let (status, corpo) = ler(&a, Some("t-loja"), referencia, "cobranca");
    assert_eq!(status, 410, "{corpo}");
    assert_eq!(corpo["esquecido"], json!(true), "{corpo}");
    // Com validade ainda por vir, lê. Outra pessoa: a primeira, sem finalidade de pé, foi esquecida por inteiro.
    let outra = emitir(&a, "bia@exemplo");
    let (_, corpo) = guardar(
        &a,
        &json!({"titular": outra, "finalidade": "entrega", "texto": NOME, "proposito": "entrega",
                "validade": agora + 3_600_000}),
    );
    let (status, corpo) = ler(
        &a,
        Some("t-loja"),
        corpo["referencia"].as_str().unwrap(),
        "entrega",
    );
    assert_eq!(status, 200, "{corpo}");
}

#[test]
fn c5_ler_com_a_propria_finalidade_devolve_o_texto() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let (status, corpo) = ler(&a, Some("t-loja"), &referencia, "cobranca");
    assert_eq!(status, 200, "{corpo}");
    assert_eq!(corpo["texto"], json!(NOME));
}

#[test]
fn c6_proposito_concedido_mas_de_outra_finalidade_e_403() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let (status, corpo) = ler(&a, Some("t-loja"), &referencia, "atendimento");
    assert_eq!(status, 403, "{corpo}");
}

#[test]
fn c7_proposito_nao_concedido_e_403() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let (status, corpo) = ler(&a, Some("t-leitor"), &referencia, "cobranca");
    assert_eq!(status, 403, "{corpo}");
}

#[test]
fn c8_finalidade_esquecida_e_410() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/esquecer",
        Some("t-loja"),
        Some(
            &json!({"titular": pessoa, "finalidades": ["cobranca"], "base": "pedido_do_titular",
                     "proposito": "esquecer"}),
        ),
    );
    assert_eq!(status, 200, "{corpo}");
    let (status, corpo) = ler(&a, Some("t-loja"), &referencia, "cobranca");
    assert_eq!(status, 410, "{corpo}");
    assert_eq!(corpo["esquecido"], json!(true), "{corpo}");
}

#[test]
fn c9_referencia_que_nao_existe_e_404() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let (status, corpo) = ler(
        &a,
        Some("t-loja"),
        &format!("cofre:{pessoa}/99"),
        "cobranca",
    );
    assert_eq!(status, 404, "{corpo}");
}

#[test]
fn c10_leitura_fica_registrada() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let (status, corpo) = ler(&a, Some("t-loja"), &referencia, "cobranca");
    assert_eq!(status, 200, "{corpo}");
    assert!(corpo["registro"].is_string(), "{corpo}");
    let travessia = travessia_com(&a, &pessoa, "conteudo_lido");
    let lido = travessia["detalhe"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["tipo"] == json!("conteudo_lido"))
        .unwrap_or_else(|| panic!("o registro da leitura: {travessia}"));
    assert_eq!(lido["autor"], json!("sistema:cofre"), "{lido}");
    assert_eq!(lido["papeis"]["titular"], json!(pessoa), "{lido}");
    assert_eq!(
        lido["papeis"]["leitor"],
        json!("participante:sistema:loja"),
        "{lido}"
    );
    assert_eq!(
        lido["dados"]["referencia"]["v"],
        json!(referencia),
        "{lido}"
    );
    assert_eq!(lido["dados"]["proposito"]["v"], json!("cobranca"), "{lido}");
}

#[test]
fn c11_o_registro_nao_traz_o_texto() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    ler(&a, Some("t-loja"), &referencia, "cobranca");
    let travessia = travessia_com(&a, &pessoa, "conteudo_lido");
    assert!(!travessia.to_string().contains(NOME), "{travessia}");
}

#[test]
fn c12_o_texto_nao_vai_ao_disco_as_claras() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let (status, _) = ler(&a, Some("t-loja"), &referencia, "cobranca");
    assert_eq!(status, 200);
    travessia_com(&a, &pessoa, "conteudo_lido");
    assert_eq!(algum_arquivo_contem(&a.diretorio, NOME.as_bytes()), None);
}

#[test]
fn c13_sem_token_e_401() {
    let a = ambiente_com_titulares(|_| {});
    let pessoa = emitir(&a, "ana@exemplo");
    let referencia = guardado(&a, &pessoa);
    let (status, _) = ler(&a, None, &referencia, "cobranca");
    assert_eq!(status, 401);
}
