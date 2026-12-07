//! Spec 24: a medição final. Cada meta da ARQUITETURA (seção 12) e as peças do roteiro, medidas nesta máquina.
//! `cargo run --release --example medicao_final -p porta` grava `docs/medicoes/<data>-final.md`.

#[path = "../tests/comum.rs"]
mod comum;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use comum::*;
use nucleo::{
    Acontecimento, Colunar, Dominio, Ecossistema, Encaminhador, Inferidor, Opcoes, Vizinhanca,
    indice_da_particao,
};
use porta::arrendamento::ConfiguracaoDeArrendamento;
use porta::{Configuracao, Origem, Participante};
use serde_json::{Value, json};

const AMOSTRAS: usize = 300;
const CHAMADORES: usize = 64;
const POR_CHAMADOR: usize = 100;
const TROCAS: usize = 5;
const ARRENDAMENTO_MS: u64 = 1_000;
const AMOSTRAS_DE_AGREGAR: usize = 200;

fn agora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn relogio() -> Box<dyn FnMut() -> i64> {
    Box::new(agora_ms)
}

fn temporario(rotulo: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("medicao-final-{rotulo}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

fn percentil(amostras: &mut [Duration], p: f64) -> Duration {
    amostras.sort();
    amostras[((amostras.len() - 1) as f64 * p).round() as usize]
}

fn ms(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1e3)
}

fn us(d: Duration) -> String {
    format!("{:.1} µs", d.as_secs_f64() * 1e6)
}

/// Mediana e p99, já formatadas.
fn resumo(amostras: &mut [Duration], formato: fn(Duration) -> String) -> (String, String) {
    (
        formato(percentil(amostras, 0.5)),
        formato(percentil(amostras, 0.99)),
    )
}

fn hoje() -> String {
    let dias = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        / 86_400) as i64;
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let a = yoe + era * 400 + i64::from(m <= 2);
    format!("{a:04}-{m:02}-{d:02}")
}

// ---------- pela porta ----------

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

fn arrendamento(pasta: &Path, dono: &str) -> ConfiguracaoDeArrendamento {
    ConfiguracaoDeArrendamento::em_diretorio(pasta, ARRENDAMENTO_MS, dono)
}

/// Decisor com uma réplica exigida, e a réplica; com `pasta`, os dois disputam o arrendamento.
fn par(pasta: Option<&Path>) -> (Ambiente, Ambiente) {
    let decisor = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replicas_exigidas = 1;
        c.arrendamento = pasta.map(|p| arrendamento(p, "a"));
    });
    let endereco = decisor.endereco().to_string();
    let replica = Ambiente::com(|c| {
        com_replica_autorizada(c);
        c.replica_de = Some(Origem {
            endereco,
            token: "t-replica".into(),
        });
        c.arrendamento = pasta.map(|p| arrendamento(p, "b"));
    });
    (decisor, replica)
}

fn escrever(c: &mut Cliente, cartao: &str) -> (u16, Value) {
    c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(cartao, 10)),
    )
}

fn escritas_isoladas(a: &Ambiente) -> Vec<Duration> {
    let mut c = a.cliente();
    (0..AMOSTRAS)
        .map(|i| {
            let inicio = Instant::now();
            assert_eq!(escrever(&mut c, &format!("cartao:i{i}")).0, 200);
            inicio.elapsed()
        })
        .collect()
}

fn vazao(a: &Ambiente) -> (usize, f64) {
    let endereco = a.endereco();
    let inicio = Instant::now();
    let aceitas: usize = (0..CHAMADORES)
        .map(|t| {
            thread::spawn(move || {
                let mut c = Cliente::novo(endereco);
                (0..POR_CHAMADOR)
                    .filter(|i| escrever(&mut c, &format!("cartao:v{t}-{i}")).0 == 200)
                    .count()
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .sum();
    (aceitas, aceitas as f64 / inicio.elapsed().as_secs_f64())
}

/// Da resposta da escrita até o aviso chegar a quem espera com `/avisos?esperar`.
fn avisos() -> Vec<Duration> {
    let a = Ambiente::novo();
    let mut c = a.cliente();
    let inscricao = json!({"relacao": "limite_disponivel", "proposito": "atendimento"});
    assert_eq!(
        c.pedir("POST", "/inscrever", Some("t-risco"), Some(&inscricao))
            .0,
        200
    );
    let (chegou, chegadas) = mpsc::channel();
    let endereco = a.endereco();
    let ouvinte = thread::spawn(move || {
        let mut c = Cliente::novo(endereco);
        let mut desde = 0;
        while desde < AMOSTRAS {
            let alvo = format!("/avisos?desde={desde}&esperar=5000");
            let (_, corpo) = c.pedir("GET", &alvo, Some("t-risco"), None);
            for _ in corpo["avisos"].as_array().unwrap() {
                let _ = chegou.send(Instant::now());
                desde += 1;
            }
        }
    });
    let amostras = (0..AMOSTRAS)
        .map(|i| {
            assert_eq!(escrever(&mut c, &format!("cartao:a{i}")).0, 200);
            let respondida = Instant::now();
            chegadas
                .recv()
                .unwrap()
                .saturating_duration_since(respondida)
        })
        .collect();
    ouvinte.join().unwrap();
    amostras
}

/// Do decisor parado até a primeira escrita aceita na réplica.
fn trocas() -> Vec<Duration> {
    (0..TROCAS)
        .map(|k| {
            let pasta = temporario(&format!("arrendamento-{k}"));
            let (mut decisor, replica) = par(Some(&pasta));
            let mut c = decisor.cliente();
            for i in 0..10 {
                assert_eq!(escrever(&mut c, &format!("cartao:t{i}")).0, 200);
            }
            drop(c);
            let inicio = Instant::now();
            decisor.porta.take().unwrap().parar();
            let mut c = replica.cliente();
            while escrever(&mut c, "cartao:depois").0 != 200 {
                thread::sleep(Duration::from_millis(5));
            }
            let tempo = inicio.elapsed();
            let _ = fs::remove_dir_all(&pasta);
            tempo
        })
        .collect()
}

// ---------- no núcleo ----------

fn compra() -> Dominio {
    let caminho =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformidade/dominios/compra.json");
    Dominio::de_json(&fs::read_to_string(caminho).unwrap()).unwrap()
}

fn acontecimento(v: Value) -> Acontecimento {
    serde_json::from_value(v).unwrap()
}

/// Tempo do leitor de vizinhança para tornar atravessável cada escrita nova, uma por vez.
fn vizinhanca() -> Vec<Duration> {
    let d = temporario("vizinhanca");
    let particoes = BTreeMap::from([("banco".to_string(), 4), ("marketplace".to_string(), 1)]);
    let mut eco =
        Ecossistema::abrir(&d, compra(), particoes, relogio(), Opcoes::default()).unwrap();
    let mut viz = Vizinhanca::abrir(&eco, 4).unwrap();
    let mut amostras = Vec::new();
    for i in 0..AMOSTRAS {
        let reserva = json!({"tipo": "reserva",
            "papeis": {"cartao": format!("cartao:{}", i % 50), "reserva": format!("reserva:R{i}@cartao:{}", i % 50),
                       "a_favor_de": "fonte:marketplace"},
            "dados": {"valor": brl(1), "prazo": {"t": "quantia", "q": 604_800_000, "u": "ms"}},
            "autor": "sistema:autorizador", "proposito": "autorizar_pagamento", "chave": format!("R{i}/reserva")});
        if i % 50 == i {
            eco.escrever(&acontecimento(emissao(&format!("cartao:{i}"), 1_000_000)))
                .unwrap();
            viz.processar_pendentes(&eco, usize::MAX).unwrap();
        }
        assert!(eco.escrever(&acontecimento(reserva)).unwrap().aceita());
        let inicio = Instant::now();
        viz.processar_pendentes(&eco, usize::MAX).unwrap();
        amostras.push(inicio.elapsed());
        // O sentido de volta: da reserva se chega ao cartão que a originou.
        let reserva = format!("reserva:R{i}@cartao:{}", i % 50);
        assert!(
            !viz.ligacoes_de(&reserva, &nucleo::Filtro::default())
                .is_empty()
        );
    }
    drop(eco);
    let _ = fs::remove_dir_all(&d);
    amostras
}

/// Com 100.000 entidades indexadas: o tempo de indexar todas, e o de uma nova que casa virar entendimento.
fn inferencia() -> (Duration, Vec<Duration>) {
    let d = temporario("inferencia");
    let dominio = json!({
        "relacoes": [{"nome": "cpf", "significado": "CPF", "tipo": "texto", "dona": "banco"}],
        "tipos": [{"nome": "cadastro", "fonte": "banco", "papeis": ["cliente"], "ancora": "cliente",
                   "permissao": {"texto": "Cadastro.", "autores": ["sistema:banco"], "proposito": "cadastrar"},
                   "efeitos": [{"papel": "cliente", "relacao": "cpf", "operacao": "=", "campo": "cpf"}]}],
        "inferencia": {"chaves": [{"nome": "cpf", "degrau": "identificador", "certeza": 990,
                                   "componentes": [["cpf"]]}],
                       "autoridades": ["sistema:cadastro"]}
    });
    let dominio = Dominio::de_json(&dominio.to_string()).unwrap();
    let particoes = BTreeMap::from([("banco".to_string(), 4), ("inferencia".to_string(), 1)]);
    let mut eco = Ecossistema::abrir(&d, dominio, particoes, relogio(), Opcoes::default()).unwrap();
    let cadastro = |cliente: String, cpf: u64| {
        acontecimento(json!({"tipo": "cadastro", "papeis": {"cliente": cliente},
            "dados": {"cpf": {"t": "texto", "v": format!("{cpf:011}")}},
            "autor": "sistema:banco", "proposito": "cadastrar"}))
    };
    for lote in 0..100 {
        let lote: Vec<Acontecimento> = (0..1_000)
            .map(|i| {
                let n = lote * 1_000 + i;
                cadastro(format!("cliente:{n}"), n)
            })
            .collect();
        eco.escrever_lote(&lote).unwrap();
    }
    let mut inferidor = Inferidor::abrir(&eco).unwrap();
    let inicio = Instant::now();
    inferidor.processar_pendentes(&mut eco, usize::MAX).unwrap();
    let indexar = inicio.elapsed();
    let amostras = (0..AMOSTRAS as u64)
        .map(|i| {
            let novo = format!("aluno:{i}");
            eco.escrever(&cadastro(novo.clone(), i * 317)).unwrap();
            let inicio = Instant::now();
            inferidor.processar_pendentes(&mut eco, usize::MAX).unwrap();
            let tempo = inicio.elapsed();
            assert!(!inferidor.entendimentos_de(&novo).is_empty());
            tempo
        })
        .collect();
    drop(eco);
    let _ = fs::remove_dir_all(&d);
    (indexar, amostras)
}

/// Pedidos que reservam estoque e cobram a conta, com produto, pedido e conta em partições diferentes.
struct Pedidos {
    acontecimentos: usize,
    numa_particao: usize,
    pedidos: usize,
}

fn pedidos() -> Pedidos {
    let d = temporario("pedidos");
    let un = |q: i64| json!({"t": "quantia", "q": q, "u": "un"});
    let permissao = |autor: &str, proposito: &str| json!({"texto": "Medição.", "autores": [autor], "proposito": proposito});
    let dominio = json!({
        "relacoes": [
            {"nome": "estoque", "significado": "Unidades", "tipo": {"quantia": "un"}, "dona": "loja",
             "invariantes": [{"nome": "estoque_nunca_negativo", "texto": "Não negativo.",
                              "comparacao": ">=", "limite": un(0)}]},
            {"nome": "recusado_por", "significado": "Regra", "tipo": "texto", "dona": "loja"},
            {"nome": "confirmado_por", "significado": "Reserva", "tipo": "texto", "dona": "loja"},
            {"nome": "saldo", "significado": "Saldo", "tipo": {"quantia": "un"}, "dona": "pagamentos"}
        ],
        "tipos": [
            {"nome": "abastecimento", "fonte": "loja", "papeis": ["produto"], "ancora": "produto",
             "permissao": permissao("sistema:estoque", "abastecer"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "+=", "campo": "quantidade"}]},
            {"nome": "pedido_feito", "fonte": "loja", "papeis": ["pedido", "produto", "comprador"], "ancora": "pedido",
             "permissao": permissao("sistema:checkout", "vender"),
             "pedidos": [
                 {"tipo": "reserva_de_estoque", "papeis": {"produto": "produto", "pedido": "pedido"},
                  "dados": {"quantidade": "quantidade"}, "proposito": "reservar_estoque",
                  "ao_recusar": "pedido_sem_estoque", "ao_aceitar": "pedido_confirmado"},
                 {"tipo": "debito", "papeis": {"conta": "comprador", "pedido": "pedido"},
                  "dados": {"valor": "preco"}, "proposito": "cobrar"}
             ]},
            {"nome": "reserva_de_estoque", "fonte": "loja", "papeis": ["produto", "pedido"], "ancora": "produto",
             "permissao": permissao("fonte:loja", "reservar_estoque"),
             "efeitos": [{"papel": "produto", "relacao": "estoque", "operacao": "-=", "campo": "quantidade"}]},
            {"nome": "pedido_sem_estoque", "fonte": "loja", "papeis": ["pedido"], "ancora": "pedido",
             "permissao": permissao("fonte:loja", "responder_pedido"),
             "efeitos": [{"papel": "pedido", "relacao": "recusado_por", "operacao": "=", "campo": "regra"}]},
            {"nome": "pedido_confirmado", "fonte": "loja", "papeis": ["pedido"], "ancora": "pedido",
             "permissao": permissao("fonte:loja", "responder_pedido"),
             "efeitos": [{"papel": "pedido", "relacao": "confirmado_por", "operacao": "=", "campo": "aceito"}]},
            {"nome": "deposito", "fonte": "pagamentos", "papeis": ["conta"], "ancora": "conta",
             "permissao": permissao("sistema:banco", "depositar"),
             "efeitos": [{"papel": "conta", "relacao": "saldo", "operacao": "+=", "campo": "valor"}]},
            {"nome": "debito", "fonte": "pagamentos", "papeis": ["conta", "pedido"], "ancora": "conta",
             "permissao": permissao("fonte:loja", "cobrar"),
             "efeitos": [{"papel": "conta", "relacao": "saldo", "operacao": "-=", "campo": "valor"}]}
        ]
    });
    let dominio = Dominio::de_json(&dominio.to_string()).unwrap();
    let particoes = BTreeMap::from([("loja".to_string(), 4), ("pagamentos".to_string(), 2)]);
    let mut eco =
        Ecossistema::abrir(&d, dominio, particoes.clone(), relogio(), Opcoes::default()).unwrap();
    let mut iniciais = Vec::new();
    for k in 0..100 {
        iniciais.push(acontecimento(json!({"tipo": "abastecimento", "papeis": {"produto": format!("produto:{k}")},
            "dados": {"quantidade": un(1_000)}, "autor": "sistema:estoque", "proposito": "abastecer"})));
        iniciais.push(acontecimento(
            json!({"tipo": "deposito", "papeis": {"conta": format!("conta:{k}")},
            "dados": {"valor": un(1_000_000)}, "autor": "sistema:banco", "proposito": "depositar"}),
        ));
    }
    eco.escrever_lote(&iniciais).unwrap();
    const PEDIDOS: usize = 2_000;
    let feitos: Vec<Acontecimento> = (0..PEDIDOS)
        .map(|i| {
            acontecimento(json!({"tipo": "pedido_feito",
                "papeis": {"pedido": format!("pedido:{i}"), "produto": format!("produto:{}", i % 100),
                           "comprador": format!("conta:{}", (i * 7) % 100)},
                "dados": {"quantidade": un(1), "preco": un(50)},
                "autor": "sistema:checkout", "proposito": "vender"}))
        })
        .collect();
    eco.escrever_lote(&feitos).unwrap();
    let mut encaminhador = Encaminhador::abrir(&eco).unwrap();
    while encaminhador.atraso(&eco) > 0 {
        encaminhador
            .processar_pendentes(&mut eco, usize::MAX)
            .unwrap();
    }
    let (mut acontecimentos, mut numa_particao) = (0, 0);
    for p in eco.particoes() {
        for entrada in p.trecho(0, usize::MAX).unwrap() {
            acontecimentos += 1;
            let total = particoes[&p.fonte];
            if entrada
                .efeitos
                .iter()
                .all(|(entidade, _, _)| indice_da_particao(entidade, total) == p.indice)
            {
                numa_particao += 1;
            }
        }
    }
    drop(eco);
    let _ = fs::remove_dir_all(&d);
    Pedidos {
        acontecimentos,
        numa_particao,
        pedidos: PEDIDOS,
    }
}

/// `agregar` sobre 100.000 linhas da projeção colunar.
fn colunar() -> Vec<Duration> {
    let d = temporario("colunar");
    let dominio = json!({
        "relacoes": [{"nome": "valor_da_compra", "significado": "Valor", "tipo": {"quantia": "BRL"},
                      "dona": "loja", "perfil_de_uso": "historico_analitico"}],
        "tipos": [{"nome": "compra", "fonte": "loja", "papeis": ["cliente"], "ancora": "cliente",
                   "permissao": {"texto": "Compra.", "autores": ["sistema:loja"], "proposito": "registrar"},
                   "efeitos": [{"papel": "cliente", "relacao": "valor_da_compra", "operacao": "=", "campo": "v"}]}],
        "propositos": {"analise": ["comum"]}
    });
    let dominio = Dominio::de_json(&dominio.to_string()).unwrap();
    let particoes = BTreeMap::from([("loja".to_string(), 4)]);
    let mut eco = Ecossistema::abrir(&d, dominio, particoes, relogio(), Opcoes::default()).unwrap();
    for lote in 0..100 {
        let lote: Vec<Acontecimento> = (0..1_000)
            .map(|i| {
                acontecimento(json!({"tipo": "compra", "papeis": {"cliente": format!("cliente:{}", (lote * 1_000 + i) % 5_000)},
                    "dados": {"v": {"t": "quantia", "q": 100 + i, "u": "BRL"}},
                    "autor": "sistema:loja", "proposito": "registrar"}))
            })
            .collect();
        eco.escrever_lote(&lote).unwrap();
    }
    let mut c = Colunar::abrir(&eco).unwrap();
    c.processar_pendentes(&eco, usize::MAX).unwrap();
    let amostras = (0..AMOSTRAS_DE_AGREGAR)
        .map(|_| {
            let inicio = Instant::now();
            let a = c
                .agregar("valor_da_compra", "analise", i64::MIN, i64::MAX)
                .unwrap();
            assert_eq!(a.contagem, 100_000);
            inicio.elapsed()
        })
        .collect();
    drop(eco);
    let _ = fs::remove_dir_all(&d);
    amostras
}

/// Leitura de uma entrada por posição, de segmento frio e de segmento morno.
fn camadas() -> (Vec<Duration>, Vec<Duration>) {
    let d = temporario("camadas");
    let opcoes = Opcoes {
        limite_de_segmento: 1_000,
        frio: Some(d.join("frio")),
        ..Opcoes::default()
    };
    let particoes = BTreeMap::from([("banco".to_string(), 1), ("marketplace".to_string(), 1)]);
    let mut eco =
        Ecossistema::abrir(&d.join("morno"), compra(), particoes, relogio(), opcoes).unwrap();
    for lote in 0..20 {
        let lote: Vec<Acontecimento> = (0..1_000)
            .map(|i| acontecimento(emissao(&format!("cartao:{lote}-{i}"), 10)))
            .collect();
        eco.escrever_lote(&lote).unwrap();
    }
    eco.descer(2).unwrap();
    let banco = eco.particao("banco", 0);
    let ler = |faixa: std::ops::Range<u64>| -> Vec<Duration> {
        (0..AMOSTRAS as u64)
            .map(|k| {
                let posicao = faixa.start + (k * 7_919) % (faixa.end - faixa.start);
                let inicio = Instant::now();
                assert!(
                    banco
                        .entrada(&format!("banco/p0/{posicao}"))
                        .unwrap()
                        .is_some()
                );
                inicio.elapsed()
            })
            .collect()
    };
    let antes = banco.frios_lidos();
    let frio = ler(1..17_000);
    assert!(
        banco.frios_lidos() - antes >= AMOSTRAS as u64,
        "cada leitura fria abre o frio"
    );
    let antes = banco.frios_lidos();
    let morno = ler(18_001..20_001);
    assert_eq!(
        banco.frios_lidos(),
        antes,
        "nenhuma leitura morna abre o frio"
    );
    drop(eco);
    let _ = fs::remove_dir_all(&d);
    (frio, morno)
}

fn main() {
    let mut saida = String::new();
    let s = &mut saida;
    let nucleos = thread::available_parallelism().map_or(0, |n| n.get());
    writeln!(s, "# Medição final — {}\n", hoje()).unwrap();
    writeln!(
        s,
        "Gerado por `cargo run --release --example medicao_final -p porta` (spec 24). Os números valem para esta \
         máquina: {} ({}), {nucleos} núcleos, disco local.\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
    .unwrap();

    eprintln!("escrita isolada sem réplica");
    let mut sem = escritas_isoladas(&Ambiente::novo());
    eprintln!("escrita isolada com réplica");
    let (decisor, replica) = par(None);
    let mut com = escritas_isoladas(&decisor);
    eprintln!("vazão com réplica");
    let (aceitas, por_segundo) = vazao(&decisor);
    drop((decisor, replica));
    let (sem_m, sem_p) = resumo(&mut sem, ms);
    let (com_m, com_p) = resumo(&mut com, ms);
    writeln!(s, "## Escrita pela porta\n").unwrap();
    writeln!(
        s,
        "Uma escrita por vez, numa conexão mantida, {AMOSTRAS} amostras. Com réplica, a resposta só sai depois de a \
         réplica ter a entrada (spec 23); a réplica é outro processo lógico na mesma máquina, que puxa o fluxo.\n"
    )
    .unwrap();
    writeln!(s, "| Configuração | Mediana | p99 |\n|---|---|---|").unwrap();
    writeln!(s, "| Sem réplica | {sem_m} | {sem_p} |").unwrap();
    writeln!(s, "| Uma réplica exigida | {com_m} | {com_p} |\n").unwrap();
    writeln!(
        s,
        "Vazão com uma réplica exigida: {CHAMADORES} chamadores, {aceitas} escritas aceitas, **{por_segundo:.0} \
         escritas/s**.\n"
    )
    .unwrap();

    eprintln!("avisos");
    let mut av = avisos();
    let (av_m, av_p) = resumo(&mut av, ms);
    eprintln!("vizinhança");
    let mut vz = vizinhanca();
    let (vz_m, vz_p) = resumo(&mut vz, us);
    writeln!(s, "## Sentido de volta das ligações e avisos\n").unwrap();
    writeln!(
        s,
        "| Medida | Amostras | Mediana | p99 |\n|---|---|---|---|"
    )
    .unwrap();
    writeln!(
        s,
        "| Da resposta da escrita ao aviso no inscrito que espera (`/avisos?esperar`), pela porta | {AMOSTRAS} | \
         {av_m} | {av_p} |"
    )
    .unwrap();
    writeln!(
        s,
        "| Leitor de vizinhança tornando atravessável o sentido de volta de uma escrita nova | {AMOSTRAS} | {vz_m} | \
         {vz_p} |\n"
    )
    .unwrap();
    writeln!(
        s,
        "Na porta, o decisor acorda o leitor de avisos a cada lote sincronizado quando há alguém inscrito (spec 35); \
         a volta inteira, com a vizinhança, continua a cada 50 ms (`INTERVALO_DOS_LEITORES`). O custo do leitor em si \
         é o da segunda linha.\n"
    )
    .unwrap();

    eprintln!("inferência");
    let (indexar, mut inf) = inferencia();
    let (inf_m, inf_p) = resumo(&mut inf, us);
    writeln!(s, "## Inferência por identificador\n").unwrap();
    writeln!(
        s,
        "Indexar 100.000 entidades com CPF distinto: **{}**. Depois, uma entidade nova que casa com uma antiga vira \
         entendimento em **{inf_m}** de mediana e {inf_p} de p99 ({AMOSTRAS} amostras), escrita do entendimento \
         incluída.\n",
        ms(indexar)
    )
    .unwrap();

    eprintln!("pedidos");
    let p = pedidos();
    writeln!(s, "## Escritas numa partição só\n").unwrap();
    writeln!(
        s,
        "{} pedidos de compra, cada um reservando estoque do produto e cobrando a conta do comprador. Loja em 4 \
         partições, pagamentos em 2; produto, pedido e conta caem em partições diferentes. O pedido vira \
         acontecimentos ancorados, cada um decidido na partição da sua âncora (compromisso interno, spec 14). Um \
         acontecimento sem efeito (o próprio `pedido_feito`) não muda estado de nenhuma partição e conta como local. O \
         núcleo não tem transação entre partições: a regra `particao_unica` recusa efeito fora da partição que decide.\n",
        p.pedidos
    )
    .unwrap();
    writeln!(
        s,
        "| Acontecimentos no registro | Com todos os efeitos na partição que decidiu | Acontecimentos por pedido |\n|---|---|---|"
    )
    .unwrap();
    writeln!(
        s,
        "| {} | {} ({:.1}%) | {:.1} |\n",
        p.acontecimentos,
        p.numa_particao,
        100.0 * p.numa_particao as f64 / p.acontecimentos as f64,
        (p.acontecimentos - 200) as f64 / p.pedidos as f64
    )
    .unwrap();

    eprintln!("troca de decisor");
    let mut tr = trocas();
    let (tr_m, tr_p) = resumo(&mut tr, ms);
    writeln!(s, "## Troca de decisor\n").unwrap();
    writeln!(
        s,
        "Arrendamento de {ARRENDAMENTO_MS} ms, {TROCAS} trocas. Do pedido de parar o decisor até a primeira escrita \
         aceita na réplica: mediana **{tr_m}**, máximo {tr_p}. O tempo é dominado pelo arrendamento: a réplica só \
         assume depois do vencimento da época.\n"
    )
    .unwrap();

    eprintln!("colunar");
    let mut co = colunar();
    let (co_m, co_p) = resumo(&mut co, ms);
    eprintln!("camadas");
    let (mut fr, mut mo) = camadas();
    let (fr_m, fr_p) = resumo(&mut fr, us);
    let (mo_m, mo_p) = resumo(&mut mo, us);
    writeln!(s, "## Colunar e camadas\n").unwrap();
    writeln!(
        s,
        "| Medida | Amostras | Mediana | p99 |\n|---|---|---|---|"
    )
    .unwrap();
    writeln!(
        s,
        "| `agregar` sobre 100.000 linhas da projeção colunar | {AMOSTRAS_DE_AGREGAR} | {co_m} | {co_p} |"
    )
    .unwrap();
    writeln!(
        s,
        "| Entrada por posição em segmento frio | {AMOSTRAS} | {fr_m} | {fr_p} |"
    )
    .unwrap();
    writeln!(
        s,
        "| Entrada por posição em segmento morno fechado | {AMOSTRAS} | {mo_m} | {mo_p} |\n"
    )
    .unwrap();
    writeln!(
        s,
        "O frio, aqui, é outro diretório do mesmo disco: a diferença para o morno mede só o caminho do código. Num \
         armazenamento barato de verdade, a leitura fria paga a latência dele.\n"
    )
    .unwrap();
    writeln!(s, "## O que não foi medido\n").unwrap();
    writeln!(
        s,
        "- **Inferência semântica:** fica com agentes externos, que escrevem pela porta (ROTEIRO, decisão 4).\n\
         - **Várias máquinas e discos:** decisor e réplica rodam nesta máquina; a latência de rede entre regiões não \
         está nos números."
    )
    .unwrap();

    let destino = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/medicoes")
        .join(format!("{}-final.md", hoje()));
    fs::write(&destino, &saida).unwrap();
    print!("{saida}");
    eprintln!("gravado em {}", destino.display());
}
