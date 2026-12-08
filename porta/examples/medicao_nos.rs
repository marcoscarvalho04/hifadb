//! Medição dos nós (spec 30): a vazão com as três partições do banco em um, dois e três nós, e o custo de uma escrita
//! mandada a um nó que não é o dono. Com `--containers`, mede também os três nós de `implantacao/docker-compose.yml`.
//!
//!     cargo run --release --example medicao_nos -p porta [-- --containers]
//!     medicao_nos --contra a=no-a:7000,b=no-b:7000,c=no-c:7000 --mapa config/no-a.json [--rotulo T] [--saida -]
//!                 [--troca b] [--vazao N]
//!
//! Com `--troca b` (spec 33), depois da medição: escritas para `banco/p1` pelo nó a, a marca na saída de erro para
//! quem roda desligar a máquina do nó b, a espera da réplica assumir, e as conferências. Com `--leitura-remota END`
//! (spec 41), antes da troca: escritas mandadas ao nó b e, para cada uma, a leitura com `ate` na réplica em END. Com `--vazao N` (spec 37), só
//! a vazão, N vezes, contra os nós de `--contra`, que podem ser um, dois ou três.

#[path = "../tests/comum.rs"]
mod comum;
#[path = "../tests/varios_nos/mod.rs"]
mod varios_nos;

use std::fmt::Write as _;
use std::fs;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use comum::*;
use nucleo::indice_da_particao;
use serde_json::Value;
use varios_nos::*;

const AMOSTRAS: usize = 300;
const CHAMADORES: usize = 64;
const POR_CHAMADOR: usize = 100;
const PARTICOES: u32 = 3;
const TOTAIS: [(&str, u32); 2] = [("banco", PARTICOES), ("marketplace", 1)];

fn percentil(amostras: &mut [Duration], p: f64) -> Duration {
    amostras.sort();
    amostras[((amostras.len() - 1) as f64 * p).round() as usize]
}

fn ms(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1e3)
}

/// Mediana e p99, já formatadas.
fn resumo(amostras: &mut [Duration]) -> (String, String) {
    (ms(percentil(amostras, 0.5)), ms(percentil(amostras, 0.99)))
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

/// `n` cartões que caem na partição `indice` do banco.
fn cartoes(indice: u32, n: usize) -> Vec<String> {
    (0..)
        .map(|k| format!("cartao:{k}"))
        .filter(|c| indice_da_particao(c, PARTICOES) == indice)
        .take(n)
        .collect()
}

fn emitir(c: &mut Cliente, cartao: &str) -> (u16, Value) {
    c.pedir(
        "POST",
        "/escrever",
        Some("t-emissor"),
        Some(&emissao(cartao, 10)),
    )
}

/// 64 chamadores, cada um escrevendo cartões de uma partição e mandando ao nó dono dela (`donos[i]` é o endereço do
/// dono de `banco/p<i>`). Devolve as escritas aceitas e quantas por segundo.
fn vazao(donos: &[SocketAddr]) -> (usize, f64) {
    let por_particao: Vec<Vec<String>> = (0..PARTICOES)
        .map(|i| cartoes(i, CHAMADORES.div_ceil(PARTICOES as usize)))
        .collect();
    let inicio = Instant::now();
    let aceitas: usize = (0..CHAMADORES)
        .map(|t| {
            let particao = t % PARTICOES as usize;
            let cartao = por_particao[particao][t / PARTICOES as usize].clone();
            let dono = donos[particao];
            thread::spawn(move || {
                let mut c = Cliente::novo(dono);
                (0..POR_CHAMADOR)
                    .filter(|_| emitir(&mut c, &cartao).0 == 200)
                    .count()
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .sum();
    (aceitas, aceitas as f64 / inicio.elapsed().as_secs_f64())
}

/// Uma escrita por vez, numa conexão mantida com `endereco`, para um cartão de `banco/p1`.
fn isoladas(endereco: SocketAddr) -> Vec<Duration> {
    let cartao = cartoes(1, 1).remove(0);
    let mut c = Cliente::novo(endereco);
    (0..AMOSTRAS)
        .map(|_| {
            let inicio = Instant::now();
            let (status, corpo) = emitir(&mut c, &cartao);
            assert_eq!(status, 200, "{corpo}");
            inicio.elapsed()
        })
        .collect()
}

// ---------- no mesmo processo ----------

/// As partições do banco em `n` nós: `grupos[k]` são os índices do nó k. O marketplace fica no primeiro.
fn subir(grupos: &[&[u32]]) -> (Vec<Ambiente>, Vec<SocketAddr>) {
    let nomes = ["a", "b", "c"];
    let enderecos: Vec<String> = grupos.iter().map(|_| endereco_livre()).collect();
    let particoes: Vec<Vec<String>> = grupos
        .iter()
        .enumerate()
        .map(|(k, indices)| {
            let mut p: Vec<String> = indices.iter().map(|i| format!("banco/p{i}")).collect();
            if k == 0 {
                p.push("marketplace/p0".into());
            }
            p
        })
        .collect();
    let referencias: Vec<Vec<&str>> = particoes
        .iter()
        .map(|p| p.iter().map(String::as_str).collect())
        .collect();
    let mapa: Vec<(&str, &str, &[&str])> = (0..grupos.len())
        .map(|k| (nomes[k], enderecos[k].as_str(), referencias[k].as_slice()))
        .collect();
    let dominio = dominio_da_compra();
    let nos: Vec<Ambiente> = (0..grupos.len())
        .map(|k| no(nomes[k], &dominio, &TOTAIS, &mapa))
        .collect();
    let donos = (0..PARTICOES)
        .map(|i| {
            let k = grupos.iter().position(|g| g.contains(&i)).unwrap();
            nos[k].endereco()
        })
        .collect();
    (nos, donos)
}

// ---------- nos containers ----------

fn implantacao() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../implantacao")
}

fn compose(args: &[&str]) {
    let arquivo = implantacao().join("docker-compose.yml");
    let status = Command::new("docker")
        .args(["compose", "-f"])
        .arg(&arquivo)
        .args(args)
        .status()
        .expect("docker no PATH");
    assert!(status.success(), "docker compose {args:?} falhou");
}

/// O endereço do dono de cada partição do banco, pelo mapa de `configuracao` (um JSON de nó) e pelos endereços de
/// cada nó.
fn donos_pelo_mapa(configuracao: &Path, enderecos: &[(&str, SocketAddr)]) -> Vec<SocketAddr> {
    let texto = fs::read_to_string(configuracao).unwrap();
    let configuracao: Value = serde_json::from_str(&texto).unwrap();
    (0..PARTICOES)
        .map(|i| {
            let particao = format!("banco/p{i}");
            let (_, endereco) = enderecos
                .iter()
                .find(|(no, _)| {
                    configuracao["nos"]["mapa"][no]["particoes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|p| p == particao.as_str())
                })
                .unwrap();
            *endereco
        })
        .collect()
}

fn esperar_no_ar(endereco: SocketAddr) {
    let fim = Instant::now() + Duration::from_secs(120);
    loop {
        if TcpStream::connect(endereco).is_ok() {
            let (status, _) =
                Cliente::novo(endereco).pedir("GET", "/saude", Some("t-leitor"), None);
            if status == 200 {
                return;
            }
        }
        assert!(Instant::now() < fim, "{endereco} não subiu");
        thread::sleep(Duration::from_millis(200));
    }
}

/// O que se mede contra nós que já estão no ar.
struct Externos {
    vazao: (usize, f64),
    dono: Vec<Duration>,
    /// Com um nó só, não há outro que leve a escrita (spec 37).
    levada: Option<Vec<Duration>>,
}

fn medir_contra(donos: &[SocketAddr]) -> Externos {
    for endereco in donos {
        esperar_no_ar(*endereco);
    }
    let dono_de_p1 = donos[1];
    eprintln!("escrita isolada no dono");
    let dono = isoladas(dono_de_p1);
    let levada = donos.iter().find(|e| **e != dono_de_p1).map(|outro| {
        eprintln!("escrita isolada levada");
        isoladas(*outro)
    });
    eprintln!("vazão");
    let vazao = vazao(donos);
    Externos {
        vazao,
        dono,
        levada,
    }
}

fn medir_containers() -> Externos {
    compose(&["down", "-v", "--remove-orphans"]);
    compose(&["up", "-d", "--build", "--quiet-pull"]);
    let publicados = [
        ("a", SocketAddr::from(([127, 0, 0, 1], 7001))),
        ("b", SocketAddr::from(([127, 0, 0, 1], 7002))),
        ("c", SocketAddr::from(([127, 0, 0, 1], 7003))),
    ];
    let donos = donos_pelo_mapa(&implantacao().join("config/no-a.json"), &publicados);
    let medido = medir_contra(&donos);
    compose(&["down", "-v"]);
    medido
}

/// A vazão e a tabela da escrita isolada, em markdown.
fn escrever_externos(s: &mut String, e: &mut Externos) {
    let (dono_m, dono_p) = resumo(&mut e.dono);
    let (aceitas, por_segundo) = e.vazao;
    writeln!(
        s,
        "Vazão: {CHAMADORES} chamadores, cada um com a própria conexão e {POR_CHAMADOR} escritas, cada escrita \
         mandada ao nó dono da partição: {aceitas} escritas aceitas, **{por_segundo:.0} escritas/s**.\n"
    )
    .unwrap();
    writeln!(
        s,
        "| Escrita isolada mandada a | Amostras | Mediana | p99 |\n|---|---|---|---|"
    )
    .unwrap();
    writeln!(s, "| o nó dono | {AMOSTRAS} | {dono_m} | {dono_p} |").unwrap();
    if let Some(levada) = &mut e.levada {
        let (levada_m, levada_p) = resumo(levada);
        writeln!(
            s,
            "| outro nó, que leva ao dono | {AMOSTRAS} | {levada_m} | {levada_p} |"
        )
        .unwrap();
    }
    writeln!(s).unwrap();
}

/// `--vazao N` (spec 37): só a vazão, N vezes seguidas contra os mesmos nós, e a mediana.
fn escrever_vazoes(s: &mut String, donos: &[SocketAddr], repeticoes: usize) {
    for endereco in donos {
        esperar_no_ar(*endereco);
    }
    let mut distintos = donos.to_vec();
    distintos.sort();
    distintos.dedup();
    writeln!(
        s,
        "{} nó(s) para as {PARTICOES} partições do banco. {CHAMADORES} chamadores, cada um com a própria conexão e \
         {POR_CHAMADOR} escritas, cada escrita mandada ao nó dono da partição; {repeticoes} repetições seguidas.\n",
        distintos.len()
    )
    .unwrap();
    writeln!(
        s,
        "| Repetição | Escritas aceitas | Escritas/s |\n|---|---|---|"
    )
    .unwrap();
    let mut vazoes: Vec<f64> = (1..=repeticoes)
        .map(|r| {
            eprintln!("vazão {r}");
            let (aceitas, por_segundo) = vazao(donos);
            writeln!(s, "| {r} | {aceitas} | {por_segundo:.0} |").unwrap();
            por_segundo
        })
        .collect();
    vazoes.sort_by(f64::total_cmp);
    writeln!(
        s,
        "\nMediana: **{:.0} escritas/s**.\n",
        vazoes[vazoes.len() / 2]
    )
    .unwrap();
}

/// O valor depois de `--nome` na linha de comando.
fn argumento(nome: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1).cloned())
}

/// `--contra a=END,b=END,c=END --mapa <config> [--rotulo <texto>] [--saida <arquivo>|-]`: mede contra nós que já
/// estão no ar (spec 31). Os endereços podem ser nomes (`no-a:7000`).
fn medir_nos_externos(contra: &str) {
    use std::net::ToSocketAddrs;
    let enderecos: Vec<(String, SocketAddr)> = contra
        .split(',')
        .map(|par| {
            let (no, endereco) = par.split_once('=').expect("--contra a=END,b=END,c=END");
            let alvo = endereco
                .to_socket_addrs()
                .unwrap_or_else(|e| panic!("{endereco}: {e}"))
                .next()
                .unwrap();
            (no.to_string(), alvo)
        })
        .collect();
    let referencias: Vec<(&str, SocketAddr)> =
        enderecos.iter().map(|(n, e)| (n.as_str(), *e)).collect();
    let mapa = argumento("--mapa").expect("--mapa <configuração de um nó>");
    let donos = donos_pelo_mapa(Path::new(&mapa), &referencias);
    let rotulo = argumento("--rotulo").unwrap_or_else(|| "nós externos".into());
    if let Some(repeticoes) = argumento("--vazao") {
        let mut s = String::new();
        writeln!(s, "## {rotulo}\n").unwrap();
        escrever_vazoes(&mut s, &donos, repeticoes.parse().expect("--vazao N"));
        print!("{s}");
        return;
    }
    let mut medido = medir_contra(&donos);
    let mut s = String::new();
    writeln!(s, "# Medição dos nós em máquinas separadas — {}\n", hoje()).unwrap();
    writeln!(
        s,
        "Gerado por `medicao_nos --contra` (spec 31), rodado numa máquina da mesma rede dos nós: {rotulo}. Cada nó \
         tem a sua máquina e o seu disco, com uma partição do banco por nó (`implantacao/config`).\n"
    )
    .unwrap();
    escrever_externos(&mut s, &mut medido);
    if let Some(replica) = argumento("--leitura-remota") {
        let dono = contra
            .split(',')
            .find_map(|par| par.strip_prefix("b="))
            .expect("--leitura-remota: o nó b precisa estar em --contra");
        leitura_remota(&mut s, dono, &replica);
    }
    let mut conferido = true;
    if let Some(parado) = argumento("--troca") {
        let nome_de = |no: &str| {
            contra
                .split(',')
                .find_map(|par| par.strip_prefix(&format!("{no}=")))
                .unwrap_or_else(|| panic!("--troca {no}: o nó não está em --contra"))
                .to_string()
        };
        let entrada = enderecos
            .iter()
            .map(|(no, _)| no.as_str())
            .find(|no| *no != parado)
            .unwrap();
        conferido = troca(
            &mut s,
            &nome_de(entrada),
            entrada,
            &nome_de(&parado),
            &parado,
        );
    }
    match argumento("--saida").as_deref() {
        None | Some("-") => print!("{s}"),
        Some(arquivo) => {
            fs::write(arquivo, &s).unwrap();
            print!("{s}");
        }
    }
    if !conferido {
        std::process::exit(2);
    }
}

const AMOSTRAS_REMOTAS: usize = 100;

/// A leitura na réplica do que o dono acabou de aceitar (spec 41): cada escrita vai ao dono de `banco/p1`, e a leitura
/// com `ate=<id>` vai à réplica. Mede só a leitura.
fn leitura_remota(s: &mut String, dono: &str, replica: &str) {
    eprintln!("leitura remota");
    let cliente = porta::http::Cliente::novo();
    // Cartões que nem a vazão nem a troca usam.
    let cartoes = cartoes(1, 500 + AMOSTRAS_REMOTAS);
    let mut leituras = Vec::with_capacity(AMOSTRAS_REMOTAS);
    for cartao in &cartoes[500..] {
        let (status, corpo) = pedir_a(
            &cliente,
            dono,
            "POST",
            "/escrever",
            "t-emissor",
            Some(&emissao(cartao, 10)),
        )
        .expect("escrita no dono");
        assert_eq!(status, 200, "escrita no dono: {corpo}");
        let id = corpo["id"].as_str().expect("id da escrita aceita");
        let alvo = format!(
            "/ler?entidade={cartao}&relacao=limite_disponivel&proposito=atendimento&ate={id}&esperar=5000"
        );
        let inicio = Instant::now();
        let (status, lido) =
            pedir_a(&cliente, replica, "GET", &alvo, "t-leitor", None).expect("leitura na réplica");
        leituras.push(inicio.elapsed());
        assert_eq!(status, 200, "leitura na réplica: {lido}");
        assert_eq!(lido["valor"], brl(10), "a réplica leu valor velho");
    }
    let (mediana, p99) = resumo(&mut leituras);
    writeln!(
        s,
        "## Leitura na réplica remota (spec 41)
"
    )
    .unwrap();
    writeln!(
        s,
        "{AMOSTRAS_REMOTAS} escritas mandadas ao nó b, cada uma seguida da leitura com `ate` na réplica dele, em `{replica}`. Só a leitura é medida, de uma máquina na região do nó b; nenhuma devolveu valor velho.
"
    )
    .unwrap();
    writeln!(
        s,
        "| Leitura com `ate` na réplica | Mediana | p99 |
|---|---|---|"
    )
    .unwrap();
    writeln!(
        s,
        "| Na outra máquina | {mediana} | {p99} |
"
    )
    .unwrap();
}

/// A marca que pede a quem roda a medição para desligar a máquina do nó (spec 33).
const DESLIGUE: &str = "=== novo-db: desligue o no-b ===";

fn pedir_a(
    cliente: &porta::http::Cliente,
    endereco: &str,
    metodo: &str,
    alvo: &str,
    token: &str,
    corpo: Option<&Value>,
) -> std::io::Result<(u16, Value)> {
    let corpo = corpo.map(|c| c.to_string().into_bytes());
    cliente.chamar(
        endereco,
        metodo,
        alvo,
        token,
        corpo.as_deref(),
        Duration::from_secs(5),
    )
}

fn posicao(id: &Value) -> u64 {
    id.as_str()
        .and_then(|i| i.rsplit('/').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// A troca de decisor entre máquinas: escritas para `banco/p1` mandadas a `entrada`, o desligamento da máquina de
/// `parado` (pedido pela marca na saída de erro), a primeira escrita aceita depois, e as conferências. Escreve a seção
/// do relatório e devolve se todas as conferências passaram.
fn troca(
    s: &mut String,
    entrada: &str,
    nome_da_entrada: &str,
    parado: &str,
    nome_do_parado: &str,
) -> bool {
    let cliente = porta::http::Cliente::novo();
    // O primeiro cartão de banco/p1 é o da escrita isolada; a troca usa os seguintes.
    let cartoes = cartoes(1, 5);
    let antes: Vec<(String, i64, u64)> = cartoes[1..4]
        .iter()
        .zip(21..)
        .map(|(cartao, reais)| {
            let (status, corpo) = pedir_a(
                &cliente,
                entrada,
                "POST",
                "/escrever",
                "t-emissor",
                Some(&emissao(cartao, reais)),
            )
            .expect("escrita antes do desligamento");
            assert_eq!(status, 200, "escrita antes do desligamento: {corpo}");
            (cartao.clone(), reais, posicao(&corpo["id"]))
        })
        .collect();
    let ultima = antes.iter().map(|(_, _, p)| *p).max().unwrap();

    eprintln!("{DESLIGUE}");
    let limite = Instant::now() + Duration::from_secs(600);
    let parou = loop {
        match pedir_a(&cliente, parado, "GET", "/saude", "t-leitor", None) {
            Ok((200, _)) => {}
            _ => break Instant::now(),
        }
        assert!(
            Instant::now() < limite,
            "o nó {nome_do_parado} não parou em 10 min"
        );
        thread::sleep(Duration::from_millis(100));
    };
    eprintln!("o nó {nome_do_parado} parou de responder");
    let depois = &cartoes[4];
    let limite = Instant::now() + Duration::from_secs(120);
    let (aceita, id) = loop {
        if let Ok((200, corpo)) = pedir_a(
            &cliente,
            entrada,
            "POST",
            "/escrever",
            "t-emissor",
            Some(&emissao(depois, 24)),
        ) {
            break (Instant::now(), corpo["id"].clone());
        }
        assert!(
            Instant::now() < limite,
            "nenhuma escrita aceita 2 min depois de o nó {nome_do_parado} parar"
        );
        thread::sleep(Duration::from_millis(50));
    };
    let lidos = antes
        .iter()
        .filter(|(cartao, reais, _)| {
            let alvo =
                format!("/ler?entidade={cartao}&relacao=limite_disponivel&proposito=atendimento");
            matches!(
                pedir_a(&cliente, entrada, "GET", &alvo, "t-leitor", None),
                Ok((200, corpo)) if corpo["valor"] == brl(*reais)
            )
        })
        .count();
    let seguinte = posicao(&id) == ultima + 1;
    let sim = |ok: bool| if ok { "sim" } else { "**não**" };

    writeln!(s, "## Troca de decisor entre máquinas (spec 33)\n").unwrap();
    writeln!(
        s,
        "O nó {nome_do_parado} e a réplica dele ficam em VMs diferentes, com o arrendamento num balde do GCS. Com \
         {} escritas para `banco/p1` aceitas pelo nó {nome_da_entrada}, a VM do nó {nome_do_parado} é desligada; as \
         escritas seguintes, mandadas ao nó {nome_da_entrada}, esperam a réplica assumir.\n",
        antes.len()
    )
    .unwrap();
    writeln!(s, "| Conferência | Resultado |\n|---|---|").unwrap();
    writeln!(
        s,
        "| Do nó {nome_do_parado} parar de responder à primeira escrita aceita | **{:.1} s** |",
        aceita.duration_since(parou).as_secs_f64()
    )
    .unwrap();
    writeln!(
        s,
        "| Valores de antes do desligamento lidos pelo nó {nome_da_entrada} | {lidos} de {} |",
        antes.len()
    )
    .unwrap();
    writeln!(
        s,
        "| Posição da primeira escrita depois da troca | {} (a última antes: {ultima}; seguinte: {}) |\n",
        posicao(&id),
        sim(seguinte)
    )
    .unwrap();
    lidos == antes.len() && seguinte
}

fn main() {
    if let Some(contra) = argumento("--contra") {
        medir_nos_externos(&contra);
        return;
    }
    let containers = std::env::args().any(|a| a == "--containers");
    let mut saida = String::new();
    let s = &mut saida;
    let nucleos = thread::available_parallelism().map_or(0, |n| n.get());
    writeln!(s, "# Medição dos nós — {}\n", hoje()).unwrap();
    writeln!(
        s,
        "Gerado por `cargo run --release --example medicao_nos -p porta{}` (spec 30). Os números valem para esta \
         máquina: {} ({}), {nucleos} núcleos. **Todos os nós dividem esses núcleos e um disco só**: a medição mostra o \
         custo de dividir as partições entre nós, não o ganho de máquinas separadas.\n",
        if containers { " -- --containers" } else { "" },
        std::env::consts::OS,
        std::env::consts::ARCH
    )
    .unwrap();

    let arranjos: [(&str, &[&[u32]]); 3] = [
        ("um nó (p0, p1, p2)", &[&[0, 1, 2]]),
        ("dois nós (p0 e p1 + p2)", &[&[0, 1], &[2]]),
        ("três nós (p0 + p1 + p2)", &[&[0], &[1], &[2]]),
    ];
    writeln!(s, "## Vazão no mesmo processo\n").unwrap();
    writeln!(
        s,
        "Três partições do banco. {CHAMADORES} chamadores, cada um com a própria conexão, {POR_CHAMADOR} escritas \
         cada ({} no total). Cada chamador escreve cartões de uma partição e manda ao nó dono dela; os chamadores se \
         dividem igualmente entre as partições. Sem réplica. Os nós falam por TCP na mesma máquina.\n",
        CHAMADORES * POR_CHAMADOR
    )
    .unwrap();
    writeln!(
        s,
        "| Arranjo | Escritas aceitas | Escritas/s |\n|---|---|---|"
    )
    .unwrap();
    for (rotulo, grupos) in arranjos {
        eprintln!("vazão: {rotulo}");
        let (nos, donos) = subir(grupos);
        let (aceitas, por_segundo) = vazao(&donos);
        drop(nos);
        writeln!(s, "| {rotulo} | {aceitas} | **{por_segundo:.0}** |").unwrap();
    }
    writeln!(s).unwrap();

    eprintln!("escrita isolada");
    let (nos, donos) = subir(&[&[0], &[1], &[2]]);
    let mut dono = isoladas(donos[1]);
    let mut levada = isoladas(donos[0]);
    drop(nos);
    let (dono_m, dono_p) = resumo(&mut dono);
    let (levada_m, levada_p) = resumo(&mut levada);
    writeln!(s, "## Escrita levada a outro nó\n").unwrap();
    writeln!(
        s,
        "Três nós, uma escrita por vez numa conexão mantida, {AMOSTRAS} amostras, para um cartão de `banco/p1` (nó \
         b). Mandada ao nó a, ela é levada ao nó b por HTTP com o token dos nós (spec 26).\n"
    )
    .unwrap();
    writeln!(
        s,
        "| Mandada a | Amostras | Mediana | p99 |\n|---|---|---|---|"
    )
    .unwrap();
    writeln!(s, "| o nó dono (b) | {AMOSTRAS} | {dono_m} | {dono_p} |").unwrap();
    writeln!(
        s,
        "| outro nó (a), que leva ao dono | {AMOSTRAS} | {levada_m} | {levada_p} |\n"
    )
    .unwrap();

    if containers {
        let mut c = medir_containers();
        writeln!(s, "## Nos containers\n").unwrap();
        writeln!(
            s,
            "Os três nós de `implantacao/docker-compose.yml`, cada um num container com volume próprio, com o mapa de \
             `implantacao/config` (uma partição do banco por nó). O programa fala com eles pelas portas publicadas \
             (7001 a 7003), como um cliente de fora.\n"
        )
        .unwrap();
        escrever_externos(s, &mut c);
    }

    let destino = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/medicoes")
        .join(format!("{}-nos.md", hoje()));
    fs::write(&destino, &saida).unwrap();
    print!("{saida}");
    eprintln!("gravado em {}", destino.display());
}
