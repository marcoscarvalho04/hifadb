//! Spec 58-achar-pelo-sentido, critérios C1 a C13: o índice de vetores e `GET /semelhantes`, com um servidor de vetores
//! falso. O vetor dele é um saco de palavras: "semelhante" quer dizer "com palavras em comum", o que basta para provar
//! a ordem, o propósito, o esquecimento e o que vai ao servidor. O modelo de verdade fica para C14 e C15.

mod comum;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use comum::*;
use serde_json::{Value, json};

const DIMENSAO: usize = 64;

/// Um servidor de vetores falso: registra os textos que recebe e, desligado, responde 503.
struct ServidorFalso {
    endereco: SocketAddr,
    recebidos: Arc<Mutex<Vec<String>>>,
    ligado: Arc<AtomicBool>,
}

fn palavras(texto: &str) -> Vec<String> {
    texto
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// Cada palavra soma 1 numa dimensão escolhida pelo hash dela; o vetor sai normalizado.
fn vetor(texto: &str) -> Vec<f32> {
    let mut v = vec![0f32; DIMENSAO];
    for p in palavras(texto) {
        let h = p
            .bytes()
            .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
        v[h as usize % DIMENSAO] += 1.0;
    }
    let norma = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norma == 0.0 {
        v[0] = 1.0;
        return v;
    }
    v.iter().map(|x| x / norma).collect()
}

fn atender(conexao: TcpStream, recebidos: Arc<Mutex<Vec<String>>>, ligado: Arc<AtomicBool>) {
    let mut escrita = conexao.try_clone().unwrap();
    let mut leitor = BufReader::new(conexao);
    loop {
        let mut tamanho = 0usize;
        let mut linha = String::new();
        if leitor.read_line(&mut linha).unwrap_or(0) == 0 {
            return;
        }
        loop {
            linha.clear();
            if leitor.read_line(&mut linha).unwrap_or(0) == 0 {
                return;
            }
            let cabecalho = linha.trim_end();
            if cabecalho.is_empty() {
                break;
            }
            if let Some((nome, valor)) = cabecalho.split_once(':')
                && nome.eq_ignore_ascii_case("content-length")
            {
                tamanho = valor.trim().parse().unwrap();
            }
        }
        let mut corpo = vec![0; tamanho];
        if leitor.read_exact(&mut corpo).is_err() {
            return;
        }
        let (status, resposta) = if ligado.load(Ordering::SeqCst) {
            let pedido: Value = serde_json::from_slice(&corpo).unwrap();
            let textos: Vec<String> = serde_json::from_value(pedido["textos"].clone()).unwrap();
            let vetores: Vec<Vec<f32>> = textos.iter().map(|t| vetor(t)).collect();
            recebidos.lock().unwrap().extend(textos);
            (
                "200 OK",
                json!({"modelo": "falso", "dimensao": DIMENSAO, "vetores": vetores}),
            )
        } else {
            ("503 Service Unavailable", json!({"erro": "desligado"}))
        };
        let resposta = resposta.to_string();
        let saida = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{resposta}",
            resposta.len()
        );
        if escrita.write_all(saida.as_bytes()).is_err() {
            return;
        }
    }
}

impl ServidorFalso {
    fn novo() -> ServidorFalso {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let endereco = ouvinte.local_addr().unwrap();
        let recebidos = Arc::new(Mutex::new(Vec::new()));
        let ligado = Arc::new(AtomicBool::new(true));
        let (r, l) = (Arc::clone(&recebidos), Arc::clone(&ligado));
        std::thread::spawn(move || {
            for conexao in ouvinte.incoming().flatten() {
                let (r, l) = (Arc::clone(&r), Arc::clone(&l));
                std::thread::spawn(move || atender(conexao, r, l));
            }
        });
        ServidorFalso {
            endereco,
            recebidos,
            ligado,
        }
    }

    fn recebidos(&self) -> Vec<String> {
        self.recebidos.lock().unwrap().clone()
    }
}

fn permissao() -> Value {
    json!({"texto": "Só a loja.", "autores": ["sistema:loja"], "proposito": "vender"})
}

/// A loja dos titulares, com apelido e documento (pessoal) de pessoa, observação de pedido e uma nota de exame sigilosa.
fn dominio() -> Value {
    let mut d = dominio_com_titulares();
    let relacoes = d["relacoes"].as_array_mut().unwrap();
    relacoes.push(json!({"nome": "apelido", "significado": "Como a pessoa é chamada", "tipo": "texto", "dona": "loja"}));
    relacoes.push(
        json!({"nome": "documento", "significado": "O documento da pessoa", "tipo": "texto",
                         "dona": "loja", "pessoal": true}),
    );
    relacoes.push(
        json!({"nome": "observacao_do_pedido", "significado": "O que a loja anotou no pedido",
                         "tipo": "texto", "dona": "loja"}),
    );
    relacoes.push(
        json!({"nome": "nota_do_exame", "significado": "O que o exame achou", "tipo": "texto",
                         "dona": "loja"}),
    );
    let tipos = d["tipos"].as_array_mut().unwrap();
    for (nome, papel, relacao, campo, sensibilidade) in [
        ("pessoa_apelidada", "pessoa", "apelido", "apelido", "comum"),
        (
            "documento_registrado",
            "pessoa",
            "documento",
            "documento",
            "comum",
        ),
        (
            "pedido_observado",
            "pedido",
            "observacao_do_pedido",
            "observacao",
            "comum",
        ),
        ("exame_anotado", "exame", "nota_do_exame", "nota", "saude"),
    ] {
        tipos.push(
            json!({"nome": nome, "fonte": "loja", "papeis": [papel], "ancora": papel,
            "sensibilidade": sensibilidade, "permissao": permissao(),
            "efeitos": [{"papel": papel, "relacao": relacao, "operacao": "=", "campo": campo}]}),
        );
    }
    d["propositos"]["medico"] = json!(["comum", "saude"]);
    d["especies"] =
        json!({"pedido": {"significado": "Um pedido da loja", "rotulo": "situacao_do_pedido"}});
    d
}

fn ambiente(servidor: &ServidorFalso) -> Ambiente {
    let endereco = servidor.endereco.to_string();
    ambiente_com_titulares(|c| {
        std::fs::write(&c.dominio, dominio().to_string()).unwrap();
        c.participantes
            .get_mut("t-loja")
            .unwrap()
            .propositos
            .insert("medico".into());
        c.vetores = Some(endereco);
    })
}

fn texto(v: &str) -> Value {
    json!({"t": "texto", "v": v})
}

fn um(tipo: &str, papel: &str, entidade: &str, campo: &str, valor: Value) -> Value {
    json!({"tipo": tipo, "papeis": {papel: entidade}, "dados": {campo: valor},
           "autor": "sistema:loja", "proposito": "vender"})
}

fn escrever(a: &Ambiente, lote: Vec<Value>) {
    let (status, corpo) = a
        .cliente()
        .pedir("POST", "/lote", Some("t-loja"), Some(&json!(lote)));
    assert_eq!(status, 200, "{corpo}");
    for decisao in corpo.as_array().unwrap() {
        assert_eq!(decisao["aceita"], json!(true), "{corpo}");
    }
}

fn pessoa(a: &Ambiente, chave: &str) -> String {
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/titular",
        Some("t-loja"),
        Some(&json!({"tipo": "pessoa", "chave": chave, "proposito": "atendimento"})),
    );
    assert_eq!(status, 200, "{corpo}");
    corpo["entidade"].as_str().unwrap().to_string()
}

fn saude(a: &Ambiente) -> Value {
    a.cliente().pedir("GET", "/saude", Some("t-loja"), None).1
}

/// Espera o índice de vetores ler tudo.
fn em_dia(a: &Ambiente) {
    let prazo = Instant::now() + Duration::from_secs(15);
    while saude(a)["atraso"]["vetores"] != json!(0) {
        assert!(
            Instant::now() < prazo,
            "o índice de vetores não alcançou o fluxo"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn semelhantes(a: &Ambiente, token: Option<&str>, consulta: &[(&str, &str)]) -> (u16, Value) {
    let consulta: Vec<String> = consulta
        .iter()
        .map(|(k, v)| format!("{k}={}", v.replace(' ', "%20")))
        .collect();
    a.cliente().pedir(
        "GET",
        &format!("/semelhantes?{}", consulta.join("&")),
        token,
        None,
    )
}

fn achados(a: &Ambiente, consulta: &[(&str, &str)]) -> Vec<Value> {
    let (status, corpo) = semelhantes(a, Some("t-loja"), consulta);
    assert_eq!(status, 200, "{corpo}");
    corpo["semelhantes"].as_array().unwrap().clone()
}

/// Três pedidos de uma pessoa, um deles com observação.
fn pedidos(a: &Ambiente) -> String {
    let p = pessoa(a, "ana");
    let mut lote = Vec::new();
    for (pedido, situacao) in [
        ("pedido:1", "aberto aguardando pagamento"),
        ("pedido:2", "entregue ao cliente"),
        ("pedido:3", "cancelado pela loja"),
    ] {
        let mut feito = pedido_de(pedido, &p);
        feito["dados"]["situacao"] = texto(situacao);
        lote.push(feito);
    }
    lote.push(um(
        "pedido_observado",
        "pedido",
        "pedido:1",
        "observacao",
        texto("deixar na portaria do prédio"),
    ));
    escrever(a, lote);
    p
}

#[test]
fn c1_sem_vetores_e_404() {
    let a = ambiente_com_titulares(|_| {});
    let (status, corpo) = a.cliente().pedir(
        "GET",
        "/semelhantes?texto=x&proposito=atendimento",
        Some("t-loja"),
        None,
    );
    assert_eq!(status, 404, "{corpo}");
    assert!(
        corpo["erro"].as_str().unwrap().contains("vetores"),
        "{corpo}"
    );
}

#[test]
fn c2_em_ordem_de_semelhanca_com_os_campos() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    pedidos(&a);
    em_dia(&a);
    let lista = achados(
        &a,
        &[
            ("texto", "pagamento aguardando"),
            ("proposito", "atendimento"),
        ],
    );
    assert_eq!(lista[0]["entidade"], json!("pedido:1"));
    assert_eq!(lista[0]["relacao"], json!("situacao_do_pedido"));
    assert_eq!(lista[0]["valor"], json!("aberto aguardando pagamento"));
    assert_eq!(lista[0]["rotulo"], texto("aberto aguardando pagamento"));
    let notas: Vec<f64> = lista
        .iter()
        .map(|e| e["semelhanca"].as_f64().unwrap())
        .collect();
    assert!(notas.windows(2).all(|p| p[0] >= p[1]), "{notas:?}");
    assert!(notas[0] > notas[1], "{notas:?}");
}

#[test]
fn c3_uma_vez_por_entidade_pelo_valor_mais_semelhante() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    pedidos(&a);
    em_dia(&a);
    let lista = achados(
        &a,
        &[
            ("texto", "portaria do prédio"),
            ("proposito", "atendimento"),
        ],
    );
    let do_1: Vec<&Value> = lista
        .iter()
        .filter(|e| e["entidade"] == json!("pedido:1"))
        .collect();
    assert_eq!(do_1.len(), 1, "{lista:?}");
    assert_eq!(do_1[0]["relacao"], json!("observacao_do_pedido"));
}

#[test]
fn c4_especie_restringe() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let p = pedidos(&a);
    escrever(
        &a,
        vec![um(
            "pessoa_apelidada",
            "pessoa",
            &p,
            "apelido",
            texto("aguardando"),
        )],
    );
    em_dia(&a);
    let lista = achados(
        &a,
        &[
            ("texto", "aguardando"),
            ("proposito", "atendimento"),
            ("especie", "pessoa"),
        ],
    );
    assert_eq!(lista.len(), 1, "{lista:?}");
    assert_eq!(lista[0]["entidade"], json!(p));
    assert_eq!(lista[0]["rotulo"], Value::Null);
}

#[test]
fn c5_maximo_padrao_e_teto() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let p = pessoa(&a, "ana");
    let lote: Vec<Value> = (1..=60)
        .map(|i| pedido_de(&format!("pedido:{i:02}"), &p))
        .collect();
    escrever(&a, lote);
    em_dia(&a);
    let base = [("texto", "aberto"), ("proposito", "atendimento")];
    assert_eq!(achados(&a, &base).len(), 10);
    let mut tres = base.to_vec();
    tres.push(("maximo", "3"));
    assert_eq!(achados(&a, &tres).len(), 3);
    let mut muitos = base.to_vec();
    muitos.push(("maximo", "1000"));
    assert_eq!(achados(&a, &muitos).len(), 50);
}

#[test]
fn c6_o_que_o_proposito_nao_alcanca_nao_aparece() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    pedidos(&a);
    escrever(
        &a,
        vec![um(
            "exame_anotado",
            "exame",
            "exame:1",
            "nota",
            texto("glicose alta"),
        )],
    );
    em_dia(&a);
    let consulta = |proposito| {
        achados(
            &a,
            &[
                ("texto", "glicose alta"),
                ("proposito", proposito),
                ("maximo", "50"),
            ],
        )
    };
    assert!(
        consulta("atendimento")
            .iter()
            .all(|e| e["entidade"] != json!("exame:1"))
    );
    assert_eq!(consulta("medico")[0]["entidade"], json!("exame:1"));
}

#[test]
fn c7_sem_token_401_e_proposito_nao_concedido_403() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let base = [("texto", "aberto"), ("proposito", "medico")];
    assert_eq!(semelhantes(&a, None, &base).0, 401);
    assert_eq!(semelhantes(&a, Some("t-leitor"), &base).0, 403);
}

#[test]
fn c8_conteudo_pessoal_nunca_vai_ao_servidor() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let p = pessoa(&a, "ana");
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/cofre",
        Some("t-loja"),
        Some(
            &json!({"titular": p, "finalidade": "cobranca", "texto": "123.456.789-00",
                     "proposito": "cobranca"}),
        ),
    );
    assert_eq!(status, 200, "{corpo}");
    let referencia = corpo["referencia"].as_str().unwrap().to_string();
    escrever(
        &a,
        vec![
            um(
                "documento_registrado",
                "pessoa",
                &p,
                "documento",
                texto(&referencia),
            ),
            um("pessoa_apelidada", "pessoa", &p, "apelido", texto("Aninha")),
        ],
    );
    em_dia(&a);
    let recebidos = s.recebidos();
    assert!(recebidos.contains(&"Aninha".to_string()), "{recebidos:?}");
    assert!(
        recebidos
            .iter()
            .all(|t| !t.contains("cofre:") && !t.contains("123.456")),
        "{recebidos:?}"
    );
}

#[test]
fn c9_titular_esquecido_some() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let p = pessoa(&a, "ana");
    escrever(
        &a,
        vec![um(
            "pessoa_apelidada",
            "pessoa",
            &p,
            "apelido",
            texto("Maria Flor"),
        )],
    );
    em_dia(&a);
    let consulta = [
        ("texto", "flor maria"),
        ("proposito", "atendimento"),
        ("especie", "pessoa"),
    ];
    assert_eq!(achados(&a, &consulta)[0]["entidade"], json!(p));
    let (status, corpo) = a.cliente().pedir(
        "POST",
        "/esquecer",
        Some("t-loja"),
        Some(
            &json!({"titular": p, "finalidades": ["cobranca"], "base": "pedido_do_titular",
                     "proposito": "esquecer"}),
        ),
    );
    assert_eq!(status, 200, "{corpo}");
    em_dia(&a);
    assert!(achados(&a, &consulta).is_empty());
}

#[test]
fn c10_valor_novo_substitui_o_antigo() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let p = pedidos(&a);
    let mut entregue = pedido_de("pedido:1", &p);
    entregue["dados"]["situacao"] = texto("finalizado");
    escrever(&a, vec![entregue]);
    em_dia(&a);
    let lista = achados(
        &a,
        &[
            ("texto", "aguardando pagamento"),
            ("proposito", "atendimento"),
        ],
    );
    assert!(
        lista
            .iter()
            .all(|e| e["valor"] != json!("aberto aguardando pagamento")),
        "{lista:?}"
    );
}

#[test]
fn c10_valor_em_branco_tira_o_antigo_e_nao_vai_ao_servidor() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let p = pedidos(&a);
    let mut entregue = pedido_de("pedido:1", &p);
    entregue["dados"]["situacao"] = texto("  ");
    escrever(&a, vec![entregue]);
    em_dia(&a);
    assert!(s.recebidos().iter().all(|t| !t.trim().is_empty()));
    let lista = achados(
        &a,
        &[
            ("texto", "aguardando pagamento"),
            ("proposito", "atendimento"),
        ],
    );
    assert!(
        lista
            .iter()
            .all(|e| e["entidade"] != json!("pedido:1")
                || e["relacao"] != json!("situacao_do_pedido")),
        "{lista:?}"
    );
}

#[test]
fn c11_texto_vetorizado_nao_volta_ao_servidor() {
    let s = ServidorFalso::novo();
    let mut a = ambiente(&s);
    let p = pessoa(&a, "ana");
    escrever(
        &a,
        vec![pedido_de("pedido:1", &p), pedido_de("pedido:2", &p)],
    );
    em_dia(&a);
    let antes = s.recebidos();
    assert_eq!(
        antes.iter().filter(|t| *t == "aberto").count(),
        1,
        "{antes:?}"
    );
    a.reabrir();
    escrever(&a, vec![pedido_de("pedido:3", &p)]);
    em_dia(&a);
    assert_eq!(s.recebidos(), antes);
    let lista = achados(&a, &[("texto", "aberto"), ("proposito", "atendimento")]);
    assert_eq!(lista.len(), 3, "{lista:?}");
}

#[test]
fn c12_servidor_fora_do_ar() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    let p = pessoa(&a, "ana");
    s.ligado.store(false, Ordering::SeqCst);
    let mut feito = pedido_de("pedido:1", &p);
    feito["dados"]["situacao"] = texto("aguardando pagamento");
    escrever(&a, vec![feito]);
    let base = [("texto", "pagamento"), ("proposito", "atendimento")];
    assert_eq!(semelhantes(&a, Some("t-loja"), &base).0, 503);
    assert_ne!(saude(&a)["atraso"]["vetores"], json!(0));
    s.ligado.store(true, Ordering::SeqCst);
    em_dia(&a);
    assert_eq!(achados(&a, &base)[0]["entidade"], json!("pedido:1"));
}

#[test]
fn c13_saude_traz_o_atraso_dos_vetores() {
    let s = ServidorFalso::novo();
    let a = ambiente(&s);
    pedidos(&a);
    assert!(saude(&a)["atraso"]["vetores"].is_u64());
    em_dia(&a);
    // Sem vetores configurados, o campo não aparece.
    let sem = ambiente_com_titulares(|_| {});
    assert!(
        sem.cliente().pedir("GET", "/saude", Some("t-loja"), None).1["atraso"]
            .get("vetores")
            .is_none()
    );
}

/// Um vetorizador dentro do processo (spec 65): o mesmo saco de palavras, separando o que vem como consulta do que vem
/// como texto guardado.
struct VetorizadorFalso {
    consultas: Mutex<Vec<String>>,
    passagens: Mutex<Vec<String>>,
}

impl porta::Vetorizador for VetorizadorFalso {
    fn modelo(&self) -> &str {
        "falso-embutido"
    }

    fn passagens(&self, textos: &[String]) -> std::io::Result<Vec<Vec<f32>>> {
        self.passagens.lock().unwrap().extend_from_slice(textos);
        Ok(textos.iter().map(|t| vetor(t)).collect())
    }

    fn consulta(&self, texto: &str) -> std::io::Result<Vec<f32>> {
        self.consultas.lock().unwrap().push(texto.to_string());
        Ok(vetor(texto))
    }
}

/// Spec 65, contrato técnico: a porta aceita um vetorizador dentro do processo, no lugar do servidor de vetores, e
/// só as relações que ele escolhe ganham vetor.
#[test]
fn spec65_vetorizador_dentro_do_processo() {
    let mut a = ambiente_com_titulares(|c| {
        std::fs::write(&c.dominio, dominio().to_string()).unwrap();
    });
    a.porta.take().unwrap().parar();
    let falso = Arc::new(VetorizadorFalso {
        consultas: Mutex::new(Vec::new()),
        passagens: Mutex::new(Vec::new()),
    });
    let embutido = porta::VetorizadorEmbutido {
        vetorizador: Arc::clone(&falso) as Arc<dyn porta::Vetorizador>,
        relacoes: Some(["observacao_do_pedido".to_string()].into()),
    };
    a.porta = Some(
        porta::Porta::iniciar_embutida(a.configuracao.clone(), Default::default(), Some(embutido))
            .unwrap(),
    );
    pedidos(&a);
    em_dia(&a);
    let lista = achados(&a, &[("texto", "portaria"), ("proposito", "atendimento")]);
    assert_eq!(lista.len(), 1, "{lista:?}");
    assert_eq!(lista[0]["entidade"], json!("pedido:1"));
    assert_eq!(lista[0]["relacao"], json!("observacao_do_pedido"));
    assert_eq!(*falso.consultas.lock().unwrap(), ["portaria"]);
    assert_eq!(
        *falso.passagens.lock().unwrap(),
        ["deixar na portaria do prédio"],
        "a situação do pedido não é das relações escolhidas"
    );
}
