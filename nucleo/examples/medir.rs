//! Medição do núcleo (spec 08): vazão de escrita, latência de leitura e tempo de recuperação.
//!
//! Uso: `cargo run --release --example medir`. Grava `docs/medicoes/<data>.md`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nucleo::{Acontecimento, Dominio, Entrada, Opcoes, Particao, Valor};

/// Com 5 mil, todo tamanho medido tem ao menos dois segmentos fechados, e a metade do registro fica antes do último
/// (spec 08, C4).
const LIMITE_DE_SEGMENTO: usize = 5_000;
const TAMANHOS: [u64; 3] = [10_000, 100_000, 1_000_000];
const LOTES: [usize; 3] = [1, 10, 100];
const PARTICOES: [usize; 4] = [1, 2, 4, 8];
const DURACAO_DA_VAZAO: Duration = Duration::from_secs(3);
const AMOSTRAS_DE_LER: usize = 100_000;
const AMOSTRAS_DE_LER_EM: usize = 30;

fn dominio() -> Dominio {
    let caminho =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformidade/dominios/compra.json");
    Dominio::carregar(&caminho).unwrap()
}

/// Gerador determinístico (xorshift), para as leituras serem repetíveis.
struct Sorteio(u64);

impl Sorteio {
    fn ate(&mut self, limite: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limite
    }
}

fn diretorio_temporario(rotulo: &str) -> PathBuf {
    let caminho =
        std::env::temp_dir().join(format!("nucleo-medir-{}-{rotulo}", std::process::id()));
    let _ = fs::remove_dir_all(&caminho);
    fs::create_dir_all(&caminho).unwrap();
    caminho
}

fn emissao(cartao: &str, centavos: i64) -> Acontecimento {
    Acontecimento {
        tipo: "emissao".into(),
        papeis: BTreeMap::from([("cartao".into(), cartao.into())]),
        dados: BTreeMap::from([("limite".into(), Valor::quantia(centavos, "BRL"))]),
        autor: "sistema:emissor".into(),
        proposito: "emitir_cartao".into(),
        chave: None,
    }
}

fn abrir(dominio: &Dominio, base: &Path) -> Particao {
    Particao::abrir(
        dominio,
        "banco",
        0,
        1,
        base.to_path_buf(),
        Opcoes {
            limite_de_segmento: LIMITE_DE_SEGMENTO,
            ..Opcoes::default()
        },
    )
    .unwrap()
}

fn percentil(amostras: &mut [Duration], p: f64) -> Duration {
    amostras.sort();
    amostras[((amostras.len() - 1) as f64 * p).round() as usize]
}

fn micros(d: Duration) -> String {
    format!("{:.1} µs", d.as_secs_f64() * 1e6)
}

fn millis(d: Duration) -> String {
    format!("{:.0} ms", d.as_secs_f64() * 1e3)
}

// ---------- vazão ----------

/// Escritas sincronizadas por segundo, com `n` partições independentes, cada uma na sua thread.
fn vazao(n: usize) -> (f64, f64) {
    let raiz = diretorio_temporario(&format!("vazao-{n}"));
    let escritas: Vec<u64> = thread::scope(|escopo| {
        let tarefas: Vec<_> = (0..n)
            .map(|i| {
                let raiz = &raiz;
                escopo.spawn(move || {
                    let dominio = dominio();
                    let mut particao = abrir(&dominio, &raiz.join(format!("t{i}/banco/p0")));
                    let mut instante = 0;
                    let mut relogio = move || {
                        instante += 1;
                        instante
                    };
                    let (inicio, mut feitas) = (Instant::now(), 0u64);
                    while inicio.elapsed() < DURACAO_DA_VAZAO {
                        let acontecimento = emissao(&format!("cartao:{}", feitas % 1000), 1000);
                        assert!(
                            particao
                                .escrever(&dominio, &acontecimento, &mut relogio)
                                .unwrap()
                                .aceita()
                        );
                        feitas += 1;
                    }
                    feitas
                })
            })
            .collect();
        tarefas.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let _ = fs::remove_dir_all(&raiz);
    let total = escritas.iter().sum::<u64>() as f64 / DURACAO_DA_VAZAO.as_secs_f64();
    (total, total / n as f64)
}

/// Escritas aceitas por segundo numa partição, em lotes de `tamanho`: uma sincronização por lote (spec 09).
fn vazao_em_lote(tamanho: usize) -> f64 {
    let raiz = diretorio_temporario(&format!("lote-{tamanho}"));
    let dominio = dominio();
    let mut particao = abrir(&dominio, &raiz.join("banco/p0"));
    let mut instante = 0;
    let mut relogio = move || {
        instante += 1;
        instante
    };
    let (inicio, mut feitas) = (Instant::now(), 0u64);
    while inicio.elapsed() < DURACAO_DA_VAZAO {
        let lote: Vec<Acontecimento> = (0..tamanho as u64)
            .map(|k| emissao(&format!("cartao:{}", (feitas + k) % 1000), 1000))
            .collect();
        let decisoes = particao
            .escrever_lote(&dominio, &lote, &mut relogio)
            .unwrap();
        assert!(decisoes.iter().all(|d| d.aceita()));
        feitas += tamanho as u64;
    }
    let _ = fs::remove_dir_all(&raiz);
    feitas as f64 / DURACAO_DA_VAZAO.as_secs_f64()
}

// ---------- registros grandes ----------

/// Monta um registro de `n` entradas no formato do disco, sem escrita sincronizada: segmentos fechados de
/// `LIMITE_DE_SEGMENTO` entradas e o resto no aberto. Cada cartão é alterado cerca de 10 vezes.
fn montar(base: &Path, n: u64) -> u64 {
    let entidades = (n / 10).max(1);
    fs::create_dir_all(base).unwrap();
    let mut arquivo: Option<BufWriter<File>> = None;
    for posicao in 1..=n {
        let indice_no_segmento = (posicao - 1) % LIMITE_DE_SEGMENTO as u64;
        if indice_no_segmento == 0 {
            if let Some(mut anterior) = arquivo.take() {
                anterior.flush().unwrap();
            }
            let fechado = n - (posicao - 1) >= LIMITE_DE_SEGMENTO as u64;
            let caminho = if fechado {
                base.join(format!("{posicao:020}.jsonl"))
            } else {
                base.with_extension("jsonl")
            };
            arquivo = Some(BufWriter::new(File::create(caminho).unwrap()));
        }
        let cartao = format!("cartao:{}", posicao % entidades);
        let efeito = (
            cartao.clone(),
            "limite_disponivel".to_string(),
            Valor::quantia(posicao as i64, "BRL"),
        );
        let entrada = Entrada {
            id: format!("banco/p0/{posicao}"),
            tipo: "emissao".into(),
            versao_tipo: 1,
            fonte: "banco".into(),
            papeis: BTreeMap::from([("cartao".into(), cartao)]),
            dados: BTreeMap::from([("limite".into(), Valor::quantia(posicao as i64, "BRL"))]),
            autor: "sistema:emissor".into(),
            proposito: "emitir_cartao".into(),
            chave: None,
            instante: posicao as i64,
            sensibilidade: "comum".into(),
            efeitos: vec![efeito],
        };
        let escritor = arquivo.as_mut().unwrap();
        serde_json::to_writer(&mut *escritor, &entrada).unwrap();
        escritor.write_all(b"\n").unwrap();
    }
    arquivo.unwrap().flush().unwrap();
    if n.is_multiple_of(LIMITE_DE_SEGMENTO as u64) {
        File::create(base.with_extension("jsonl")).unwrap();
    }
    entidades
}

struct Tamanho {
    n: u64,
    sem_fotografia: (Duration, u64),
    com_fotografia: (Duration, u64),
    ler: (Duration, Duration),
    ler_em: (Duration, Duration),
}

fn medir_tamanho(n: u64) -> Tamanho {
    let raiz = diretorio_temporario(&format!("tamanho-{n}"));
    let base = raiz.join("banco/p0");
    let entidades = montar(&base, n);
    let dominio = dominio();
    drop(abrir(&dominio, &base)); // primeira abertura: reconstrói os índices dos segmentos montados

    let inicio = Instant::now();
    let mut particao = abrir(&dominio, &base);
    let sem_fotografia = (inicio.elapsed(), particao.aplicadas_na_recuperacao);
    particao.fotografar().unwrap();
    drop(particao);

    let inicio = Instant::now();
    let particao = abrir(&dominio, &base);
    let com_fotografia = (inicio.elapsed(), particao.aplicadas_na_recuperacao);

    let mut sorteio = Sorteio(0x9E37_79B9_7F4A_7C15);
    let mut amostras: Vec<Duration> = (0..AMOSTRAS_DE_LER)
        .map(|_| {
            let cartao = format!("cartao:{}", sorteio.ate(entidades));
            let inicio = Instant::now();
            let valor = particao.ler(&cartao, "limite_disponivel");
            let gasto = inicio.elapsed();
            assert!(valor.is_some());
            gasto
        })
        .collect();
    let ler = (
        percentil(&mut amostras, 0.5),
        percentil(&mut amostras, 0.99),
    );

    let meio = (n / 2) as i64;
    let mut amostras: Vec<Duration> = (0..AMOSTRAS_DE_LER_EM)
        .map(|_| {
            let cartao = format!("cartao:{}", sorteio.ate(entidades));
            let inicio = Instant::now();
            let valor = particao.ler_em(&cartao, "limite_disponivel", meio).unwrap();
            let gasto = inicio.elapsed();
            assert!(valor.is_some());
            gasto
        })
        .collect();
    let ler_em = (
        percentil(&mut amostras, 0.5),
        percentil(&mut amostras, 0.99),
    );

    drop(particao);
    let _ = fs::remove_dir_all(&raiz);
    Tamanho {
        n,
        sem_fotografia,
        com_fotografia,
        ler,
        ler_em,
    }
}

// ---------- relatório ----------

/// AAAA-MM-DD em UTC, a partir dos dias desde 1970 (algoritmo de Howard Hinnant).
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

fn milhares(n: u64) -> String {
    let texto = n.to_string();
    let mut saida = String::new();
    for (i, c) in texto.chars().enumerate() {
        if i > 0 && (texto.len() - i).is_multiple_of(3) {
            saida.push('.');
        }
        saida.push(c);
    }
    saida
}

fn main() {
    let data = hoje();
    let mut r = String::new();
    r += &format!("# Medição do núcleo — {data}\n\n");
    r += "Gerado por `cargo run --release --example medir` (spec 08). Os números valem para esta máquina.\n\n";
    r += "## Ambiente\n\n| Item | Valor |\n|---|---|\n";
    r += &format!(
        "| Sistema operacional | {} ({}) |\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    r += &format!(
        "| Núcleos disponíveis | {} |\n",
        thread::available_parallelism().map_or(0, |n| n.get())
    );
    r += &format!(
        "| Perfil de compilação | {} |\n",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
    r += &format!(
        "| Entradas por segmento | {} |\n\n",
        milhares(LIMITE_DE_SEGMENTO as u64)
    );

    eprintln!("vazão…");
    r += &format!(
        "## Vazão de escrita sincronizada\n\nCada partição na sua thread e no seu diretório, escrevendo durante {} s; \
         cada escrita é sincronizada com o disco antes de responder.\n\n\
         | Partições | Escritas/s (total) | Escritas/s (por partição) |\n|---|---|---|\n",
        DURACAO_DA_VAZAO.as_secs()
    );
    for n in PARTICOES {
        let (total, por) = vazao(n);
        eprintln!("  {n} partições: {total:.0}/s");
        r += &format!("| {n} | {total:.0} | {por:.0} |\n");
    }

    r += &format!(
        "\n## Vazão com escrita em lote\n\nUma partição, escrevendo durante {} s em lotes; cada lote é decidido em \
         ordem e sincronizado com o disco uma vez antes de responder (spec 09).\n\n\
         | Acontecimentos por lote | Escritas/s | Em relação ao lote de 1 |\n|---|---|---|\n",
        DURACAO_DA_VAZAO.as_secs()
    );
    let mut base = None;
    for tamanho in LOTES {
        let v = vazao_em_lote(tamanho);
        let base = *base.get_or_insert(v);
        eprintln!("  lote de {tamanho}: {v:.0}/s");
        r += &format!(
            "| {tamanho} | {v:.0} | {:.1}× |
",
            v / base
        );
    }

    let mut tamanhos = Vec::new();
    for n in TAMANHOS {
        eprintln!("registro de {n} entradas…");
        tamanhos.push(medir_tamanho(n));
    }

    r += &format!(
        "\n## Latência de `ler` (estado vigente)\n\n{} leituras de cartões sorteados.\n\n\
         | Entradas no registro | Mediana | p99 |\n|---|---|---|\n",
        milhares(AMOSTRAS_DE_LER as u64)
    );
    for t in &tamanhos {
        r += &format!(
            "| {} | {} | {} |\n",
            milhares(t.n),
            micros(t.ler.0),
            micros(t.ler.1)
        );
    }

    r += &format!(
        "\n## Latência de `ler_em` (histórico, no meio do registro)\n\n{AMOSTRAS_DE_LER_EM} leituras de cartões \
         sorteados no instante da metade do registro, anterior ao último segmento fechado. O valor sai dos índices \
         dos segmentos, do mais novo ao mais velho, pulando os que só mudam depois do instante. Um índice lido do \
         disco fica em memória (até 64 por partição; spec 10): a primeira leitura paga o disco, e com 30 amostras \
         o p99 é ela.\n\n\
         | Entradas no registro | Mediana | p99 |\n|---|---|---|\n"
    );
    for t in &tamanhos {
        r += &format!(
            "| {} | {} | {} |\n",
            milhares(t.n),
            micros(t.ler_em.0),
            micros(t.ler_em.1)
        );
    }

    r += "\n## Abertura da partição (recuperação)\n\n\
          | Entradas no registro | Sem fotografia | Aplicadas | Com fotografia | Aplicadas |\n|---|---|---|---|---|\n";
    for t in &tamanhos {
        r += &format!(
            "| {} | {} | {} | {} | {} |\n",
            milhares(t.n),
            millis(t.sem_fotografia.0),
            milhares(t.sem_fotografia.1),
            millis(t.com_fotografia.0),
            milhares(t.com_fotografia.1)
        );
    }

    r += "\n## O que não foi medido\n\n\
          - **Travessia em profundidade:** a vizinhança só existe na implementação de referência em Python; medir ali \
          mediria o Python.\n\
          - **Escrita com várias partições na mesma fonte e no mesmo ecossistema:** o `Ecossistema` serializa as \
          escritas; a vazão por partições independentes mede o limite do desenho, não o do roteador.\n\
          - **Replicação e várias máquinas:** não existem ainda.\n\
          - **Primeira abertura de registros montados:** inclui reconstruir os índices dos segmentos, que foram \
          gravados sem índice; não entra nas tabelas.\n";

    let destino = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../docs/medicoes/{data}.md"));
    fs::create_dir_all(destino.parent().unwrap()).unwrap();
    fs::write(&destino, r).unwrap();
    eprintln!("relatório em {}", destino.display());
}
