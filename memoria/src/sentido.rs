//! A busca pelo sentido dentro do binário (spec 65): o modelo de embeddings roda neste processo, na CPU, a partir dos
//! arquivos de `<dir>/modelo/`. Carregar e vetorizar só leem esses arquivos: nada aqui fala com a rede.
//!
//! A média dos tokens (mean pooling) e a norma 1 seguem o cartão do `intfloat/multilingual-e5-small`, e a consulta e
//! os textos guardados levam os prefixos dele (`query: ` e `passage: `).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::thread;

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};

use crate::modelo::Catalogado;

/// O mais de tokens por texto: o tamanho das posições do modelo. O resto do texto fica de fora do vetor.
const TOKENS_POR_TEXTO: usize = 512;
/// Quantos textos vão juntos ao modelo. Em ordem de tamanho, um lote pequeno gasta pouco com enchimento.
const TEXTOS_POR_LOTE: usize = 8;
/// Quantos textos a thread dos vetores manda de cada vez: entre um pedaço e outro ela atende as consultas, e oito
/// textos de 512 tokens levam pouco mais de um segundo na CPU.
const TEXTOS_POR_PEDIDO: usize = 8;
const ARQUIVO_DA_CONFIGURACAO: &str = "config.json";
const ARQUIVO_DOS_PESOS: &str = "model.safetensors";
const ARQUIVO_DO_TOKENIZADOR: &str = "tokenizer.json";

/// O modelo de embeddings deste processo. Ele carrega na primeira vez que é preciso (ou em `aquecer`), para o servidor
/// anunciar o endereço sem esperar meio gigabyte de pesos.
pub struct Sentido {
    nome: String,
    prefixo_da_consulta: String,
    prefixo_da_passagem: String,
    pasta: PathBuf,
    threads: usize,
    carregado: OnceLock<Result<Carregado, String>>,
}

struct Carregado {
    rede: BertModel,
    tokenizador: Tokenizer,
    /// As threads que vetorizam, com a prioridade reduzida.
    threads: rayon::ThreadPool,
}

impl Sentido {
    /// O modelo do catálogo, com os arquivos desta pasta. Não lê nada ainda.
    pub fn novo(pasta: &Path, modelo: &Catalogado, threads: usize) -> Sentido {
        Sentido {
            nome: modelo.nome.to_string(),
            prefixo_da_consulta: modelo.prefixo_da_consulta.to_string(),
            prefixo_da_passagem: modelo.prefixo_da_passagem.to_string(),
            pasta: pasta.to_path_buf(),
            threads: threads.max(1),
            carregado: OnceLock::new(),
        }
    }

    /// Carrega o modelo numa thread à parte, já com a prioridade reduzida.
    pub fn aquecer(sentido: &Arc<Sentido>) -> io::Result<()> {
        let sentido = Arc::clone(sentido);
        thread::Builder::new()
            .name("sentido-carga".into())
            .spawn(move || {
                prioridade::reduzir();
                if let Err(e) = sentido.carregado() {
                    eprintln!("o modelo de embeddings não carregou: {e}");
                }
            })
            .map(drop)
    }

    fn carregado(&self) -> io::Result<&Carregado> {
        self.carregado
            .get_or_init(|| Carregado::abrir(&self.pasta, self.threads))
            .as_ref()
            .map_err(|e| io::Error::other(e.clone()))
    }

    /// Um vetor de norma 1 por texto, na mesma ordem, cada texto com o prefixo dado.
    pub fn vetorizar(&self, prefixo: &str, textos: &[String]) -> io::Result<Vec<Vec<f32>>> {
        let carregado = self.carregado()?;
        let marcados: Vec<String> = textos.iter().map(|t| format!("{prefixo}{t}")).collect();
        carregado
            .threads
            .install(|| carregado.vetorizar(&marcados))
            .map_err(|e| io::Error::other(format!("a vetorização falhou: {e}")))
    }
}

impl porta::Vetorizador for Sentido {
    fn modelo(&self) -> &str {
        &self.nome
    }

    fn passagens(&self, textos: &[String]) -> io::Result<Vec<Vec<f32>>> {
        // A thread dos vetores da porta é quem chama: ela também fica com a prioridade reduzida.
        prioridade::reduzir();
        self.vetorizar(&self.prefixo_da_passagem, textos)
    }

    fn consulta(&self, texto: &str) -> io::Result<Vec<f32>> {
        self.vetorizar(&self.prefixo_da_consulta, &[texto.to_string()])?
            .pop()
            .ok_or_else(|| io::Error::other("o modelo não devolveu o vetor da consulta"))
    }

    fn textos_por_pedido(&self) -> usize {
        TEXTOS_POR_PEDIDO
    }
}

impl Carregado {
    fn abrir(pasta: &Path, threads: usize) -> Result<Carregado, String> {
        let ler = |arquivo: &str| {
            std::fs::read(pasta.join(arquivo))
                .map_err(|e| format!("não deu para ler {arquivo} em {}: {e}", pasta.display()))
        };
        let configuracao: Config = serde_json::from_slice(&ler(ARQUIVO_DA_CONFIGURACAO)?)
            .map_err(|e| format!("{ARQUIVO_DA_CONFIGURACAO} ilegível: {e}"))?;
        // SAFETY: o arquivo dos pesos é só da memória (0700) e ninguém o reescreve com o servidor no ar; `baixar` troca
        // o arquivo por rename, o que não mexe nas páginas já mapeadas.
        let pesos = unsafe {
            VarBuilder::from_mmaped_safetensors(
                &[pasta.join(ARQUIVO_DOS_PESOS)],
                DType::F32,
                &Device::Cpu,
            )
        }
        .map_err(|e| format!("{ARQUIVO_DOS_PESOS} ilegível: {e}"))?;
        let rede = BertModel::load(pesos, &configuracao)
            .map_err(|e| format!("os pesos não servem à rede de {ARQUIVO_DA_CONFIGURACAO}: {e}"))?;
        let mut tokenizador = Tokenizer::from_file(pasta.join(ARQUIVO_DO_TOKENIZADOR))
            .map_err(|e| format!("{ARQUIVO_DO_TOKENIZADOR} ilegível: {e}"))?;
        let enchimento = tokenizador.get_padding().cloned().unwrap_or_default();
        tokenizador
            .with_padding(Some(PaddingParams {
                strategy: PaddingStrategy::BatchLongest,
                ..enchimento
            }))
            .with_truncation(Some(TruncationParams {
                max_length: TOKENS_POR_TEXTO,
                ..TruncationParams::default()
            }))
            .map_err(|e| {
                format!("o tokenizador não aceitou o corte em {TOKENS_POR_TEXTO} tokens: {e}")
            })?;
        let threads = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("sentido-{i}"))
            .start_handler(|_| prioridade::reduzir())
            .build()
            .map_err(|e| format!("as threads da vetorização não subiram: {e}"))?;
        // A multiplicação de matrizes (gemm) e a tokenização rodam nestas threads, mas as operações elemento a elemento
        // rodam num conjunto próprio do candle, do processo inteiro, que no macOS sobe as threads dele para a classe
        // `user-interactive` quando elas nascem. Cada thread desse conjunto reduz a própria prioridade aqui, depois de
        // nascer, e o candle não a muda de novo. Desligar o conjunto (`CANDLE_NUM_THREADS` 1) deixaria a vetorização duas
        // vezes mais lenta.
        threads.install(|| candle_core::utils::barrier_pool().execute(|_| prioridade::reduzir()));
        Ok(Carregado {
            rede,
            tokenizador,
            threads,
        })
    }

    /// Os textos em lotes por ordem de tamanho; os vetores voltam na ordem de chegada.
    fn vetorizar(&self, textos: &[String]) -> Result<Vec<Vec<f32>>, String> {
        let mut ordem: Vec<usize> = (0..textos.len()).collect();
        ordem.sort_by_key(|&i| textos[i].len());
        let mut vetores: Vec<Vec<f32>> = vec![Vec::new(); textos.len()];
        for lote in ordem.chunks(TEXTOS_POR_LOTE) {
            let entrada: Vec<&str> = lote.iter().map(|&i| textos[i].as_str()).collect();
            for (&i, vetor) in lote.iter().zip(self.lote(entrada)?) {
                vetores[i] = vetor;
            }
        }
        Ok(vetores)
    }

    fn lote(&self, textos: Vec<&str>) -> Result<Vec<Vec<f32>>, String> {
        let codificados = self
            .tokenizador
            .encode_batch(textos, true)
            .map_err(|e| format!("a tokenização falhou: {e}"))?;
        let tensor = |campo: fn(&tokenizers::Encoding) -> &[u32]| -> candle_core::Result<Tensor> {
            let linhas = codificados
                .iter()
                .map(|c| Tensor::new(campo(c), &Device::Cpu))
                .collect::<candle_core::Result<Vec<_>>>()?;
            Tensor::stack(&linhas, 0)
        };
        let calcular = || -> candle_core::Result<Vec<Vec<f32>>> {
            let ids = tensor(tokenizers::Encoding::get_ids)?;
            let mascara = tensor(tokenizers::Encoding::get_attention_mask)?;
            let tipos = ids.zeros_like()?;
            let estados = self.rede.forward(&ids, &tipos, Some(&mascara))?;
            // A média só dos tokens de verdade: o enchimento fica fora pela máscara.
            let mascara = mascara.to_dtype(DType::F32)?.unsqueeze(2)?;
            let soma = estados.broadcast_mul(&mascara)?.sum(1)?;
            let media = soma.broadcast_div(&mascara.sum(1)?)?;
            let norma = media.sqr()?.sum_keepdim(1)?.sqrt()?;
            media.broadcast_div(&norma)?.to_vec2::<f32>()
        };
        calcular().map_err(|e| e.to_string())
    }
}

/// O mais de threads que as partes do candle e do rayon que não passam pelas threads da vetorização podem criar. Elas
/// leem o ambiente uma vez, na primeira inferência.
///
/// # Safety
/// Só pode ser chamada antes de o processo ter outras threads: mudar o ambiente concorre com quem o lê.
pub unsafe fn limitar_threads_do_processo(threads: usize) {
    let threads = threads.max(1).to_string();
    // SAFETY: quem chama garante que o processo ainda tem uma thread só.
    unsafe {
        std::env::set_var("RAYON_NUM_THREADS", &threads);
        std::env::set_var("CANDLE_NUM_THREADS", &threads);
    }
}

/// A prioridade de quem vetoriza: abaixo do uso da máquina, só nas threads da vetorização. O servidor que atende os
/// hooks e as buscas fica com a prioridade do processo. As declarações vêm da libc, que todo binário unix já liga.
mod prioridade {
    /// O `nice` das threads da vetorização.
    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    pub const NICE: i32 = 10;

    /// No Linux o `nice` é da thread: `nice` 10 só nela, e as threads que ela criar o herdam.
    #[cfg(target_os = "linux")]
    pub fn reduzir() {
        const PRIO_PROCESS: i32 = 0;
        // SAFETY: as duas só leem e mudam a prioridade da própria thread.
        unsafe {
            linux::setpriority(PRIO_PROCESS, linux::gettid() as u32, NICE);
        }
    }

    /// O `nice` da thread que chama.
    #[cfg(all(test, target_os = "linux"))]
    pub fn da_thread() -> Option<i32> {
        const PRIO_PROCESS: i32 = 0;
        // SAFETY: só lê a prioridade da própria thread; `nice` 10 não é o -1 que também sinaliza erro.
        Some(unsafe { linux::getpriority(PRIO_PROCESS, linux::gettid() as u32) })
    }

    #[cfg(target_os = "linux")]
    mod linux {
        unsafe extern "C" {
            pub fn gettid() -> i32;
            pub fn setpriority(qual: i32, quem: u32, prioridade: i32) -> i32;
            #[cfg(test)]
            pub fn getpriority(qual: i32, quem: u32) -> i32;
        }
    }

    /// No macOS o `nice` é do processo inteiro, e baixaria também o servidor que responde os hooks. A thread recebe a
    /// prioridade de base que o `nice` 10 dá a um processo: o kernel faz a prioridade da tarefa ser a padrão (31) menos
    /// o `nice`. A prioridade explícita também tira a thread das classes de serviço (QoS), que a subiriam de novo.
    #[cfg(target_os = "macos")]
    pub fn reduzir() {
        let reduzida = macos::Parametros {
            prioridade: macos::PRIORIDADE_PADRAO - NICE,
            opaco: [0; 4],
        };
        // SAFETY: só muda a prioridade da própria thread, com a estrutura do tamanho que a libc espera.
        unsafe {
            macos::pthread_setschedparam(macos::pthread_self(), macos::SCHED_OTHER, &reduzida);
        }
    }

    /// A distância entre a prioridade padrão e a da thread que chama: o equivalente ao `nice` dela.
    #[cfg(all(test, target_os = "macos"))]
    pub fn da_thread() -> Option<i32> {
        let mut politica = 0;
        let mut atual = macos::Parametros {
            prioridade: 0,
            opaco: [0; 4],
        };
        // SAFETY: só lê a prioridade da própria thread para estruturas deste tamanho.
        let lida = unsafe {
            macos::pthread_getschedparam(macos::pthread_self(), &mut politica, &mut atual)
        };
        (lida == 0).then_some(macos::PRIORIDADE_PADRAO - atual.prioridade)
    }

    #[cfg(target_os = "macos")]
    mod macos {
        use std::ffi::c_void;

        /// `BASEPRI_DEFAULT` do kernel: a prioridade de uma thread comum de um processo com `nice` 0.
        pub const PRIORIDADE_PADRAO: i32 = 31;
        pub const SCHED_OTHER: i32 = 1;

        /// A `struct sched_param` do macOS: a prioridade e quatro bytes reservados.
        #[repr(C)]
        pub struct Parametros {
            pub prioridade: i32,
            pub opaco: [u8; 4],
        }

        unsafe extern "C" {
            pub fn pthread_self() -> *mut c_void;
            pub fn pthread_setschedparam(
                thread: *mut c_void,
                politica: i32,
                parametros: *const Parametros,
            ) -> i32;
            #[cfg(test)]
            pub fn pthread_getschedparam(
                thread: *mut c_void,
                politica: *mut i32,
                parametros: *mut Parametros,
            ) -> i32;
        }
    }

    /// No Windows, usado só para desenvolver, a prioridade fica a do processo.
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn reduzir() {}

    #[cfg(all(test, not(any(target_os = "linux", target_os = "macos"))))]
    pub fn da_thread() -> Option<i32> {
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelo::{self, PADRAO};
    use porta::Vetorizador;
    use serde_json::Value;
    use std::sync::{Mutex, MutexGuard, Once, PoisonError};
    use std::time::Instant;

    /// A pasta com o modelo baixado: `MEMORIA_MODELO`, ou a do diretório da memória. Sem modelo, o teste é pulado.
    ///
    /// Com a pasta vem a vez do teste: os testes com o modelo rodam um de cada vez, para a medida de C13 não dividir a
    /// CPU com a carga e a vetorização dos outros. O primeiro fixa as threads do processo como o servidor fixa.
    fn modelo_baixado(teste: &str) -> Option<(PathBuf, MutexGuard<'static, ()>)> {
        static UM_DE_CADA_VEZ: Mutex<()> = Mutex::new(());
        static THREADS_DO_PROCESSO: Once = Once::new();
        let pasta = std::env::var_os("MEMORIA_MODELO")
            .map(PathBuf::from)
            .or_else(|| {
                crate::diretorio::do_ambiente()
                    .ok()
                    .map(|d| d.join("modelo"))
            })?;
        if let Err(motivo) = modelo::conferir(&pasta, PADRAO) {
            eprintln!("AVISO: {teste} pulado: {motivo}");
            return None;
        }
        let vez = UM_DE_CADA_VEZ
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // SAFETY: o harness já tem outras threads, mas nenhuma lê o ambiente por fora da `std`, que o protege com uma
        // trava própria; e o candle ainda não o leu, porque toda inferência destes testes passa por aqui antes.
        THREADS_DO_PROCESSO.call_once(|| unsafe { limitar_threads_do_processo(threads_padrao()) });
        Some((pasta, vez))
    }

    /// O padrão de `sentido.threads`: metade dos núcleos, no mínimo 1.
    fn threads_padrao() -> usize {
        let nucleos = thread::available_parallelism().map_or(1, usize::from);
        (nucleos / 2).max(1)
    }

    fn sentido(pasta: &Path, threads: usize) -> Sentido {
        Sentido::novo(pasta, modelo::catalogado(PADRAO).unwrap(), threads)
    }

    fn cosseno(a: &[f32], b: &[f32]) -> f32 {
        let produto: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let norma = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
        produto / (norma(a) * norma(b))
    }

    /// C7: para os 5 textos fixos, o vetor do binário e o do `sentence-transformers` gravado no repositório têm
    /// cosseno de pelo menos 0,99. C1: tudo neste processo.
    #[test]
    fn c7_vetores_iguais_aos_de_referencia() {
        let Some((pasta, _vez)) = modelo_baixado("c7") else {
            return;
        };
        let referencia: Value =
            serde_json::from_str(include_str!("../tests/referencia.json")).unwrap();
        assert_eq!(referencia["modelo"], PADRAO);
        let sentido = sentido(&pasta, 2);
        let textos = referencia["textos"].as_array().unwrap();
        assert_eq!(textos.len(), 5);
        for item in textos {
            let texto = item["texto"].as_str().unwrap();
            let esperado: Vec<f32> = serde_json::from_value(item["vetor"].clone()).unwrap();
            let calculado = match item["finalidade"].as_str().unwrap() {
                "consulta" => sentido.consulta(texto).unwrap(),
                _ => sentido.passagens(&[texto.to_string()]).unwrap().remove(0),
            };
            assert_eq!(calculado.len(), 384);
            let semelhanca = cosseno(&calculado, &esperado);
            eprintln!("c7: cosseno {semelhanca:.6} para {texto:?}");
            assert!(semelhanca >= 0.99, "cosseno {semelhanca} para {texto:?}");
        }
        // Em lote, com enchimento, o vetor é o mesmo de um texto sozinho.
        let passagens: Vec<String> = textos
            .iter()
            .filter(|t| t["finalidade"] == "passagem")
            .map(|t| t["texto"].as_str().unwrap().to_string())
            .collect();
        let juntos = sentido.passagens(&passagens).unwrap();
        for (texto, vetor) in passagens.iter().zip(&juntos) {
            let sozinho = sentido
                .passagens(std::slice::from_ref(texto))
                .unwrap()
                .remove(0);
            assert!(cosseno(vetor, &sozinho) > 0.9999, "{texto}");
        }
    }

    /// C13: 100 textos de 200 caracteres em menos de 10 s, com as threads padrão (metade dos núcleos), em pedidos do
    /// tamanho dos que a thread dos vetores faz. O modelo já carregado e aquecido: a carga não é da vetorização.
    #[test]
    fn c13_cem_textos_em_menos_de_dez_segundos() {
        let Some((pasta, _vez)) = modelo_baixado("c13") else {
            return;
        };
        let threads = threads_padrao();
        let sentido = sentido(&pasta, threads);
        let base = "A memória guarda decisões, regras e armadilhas de cada projeto para a próxima sessão retomar o \
                    trabalho sem perguntar de novo o que já foi resolvido antes por outro agente. ";
        let textos: Vec<String> = (0..100)
            .map(|i| format!("{i} {base}{base}").chars().take(200).collect())
            .collect();
        assert!(textos.iter().all(|t| t.chars().count() == 200));
        sentido.passagens(&textos[..TEXTOS_POR_PEDIDO]).unwrap();
        let inicio = Instant::now();
        let mut vetores = Vec::new();
        for pedido in textos.chunks(sentido.textos_por_pedido()) {
            vetores.extend(sentido.passagens(pedido).unwrap());
        }
        let tempo = inicio.elapsed();
        eprintln!("c13: 100 textos de 200 caracteres em {tempo:?} com {threads} threads");
        assert_eq!(vetores.len(), 100);
        assert!(tempo.as_secs_f64() < 10.0, "{tempo:?}");
    }

    /// C15: a vetorização roda nas threads dela: `sentido.threads` é o tamanho do conjunto, e o conjunto próprio do
    /// candle, onde rodam as operações elemento a elemento, tem o mesmo limite. Em unix, cada thread dos dois conjuntos
    /// tem `nice` 10 (no macOS, a prioridade que o `nice` 10 daria), e quem só pede o vetor de uma consulta, como as
    /// threads das conexões, fica como estava.
    #[test]
    fn c15_vetoriza_so_nas_threads_dela_com_prioridade_reduzida() {
        let Some((pasta, _vez)) = modelo_baixado("c15") else {
            return;
        };
        let sentido = sentido(&pasta, 2);
        let antes = prioridade::da_thread();
        // Longo o bastante para as operações elemento a elemento passarem do mínimo em que o candle as divide.
        let longo = "As páginas guardam o que o projeto decidiu e por quê. ".repeat(40);
        sentido.consulta(&longo).unwrap();
        assert_eq!(
            prioridade::da_thread(),
            antes,
            "a consulta mudou a prioridade de quem pediu"
        );
        let carregado = sentido.carregado().unwrap();
        assert_eq!(carregado.threads.current_num_threads(), 2);
        let nossas = carregado.threads.broadcast(|_| {
            (
                thread::current().name().map(str::to_string),
                prioridade::da_thread(),
            )
        });
        assert!(
            nossas
                .iter()
                .all(|(nome, _)| nome.as_deref().is_some_and(|n| n.starts_with("sentido-")))
        );
        // O conjunto do candle tem as threads que `CANDLE_NUM_THREADS` deixa, contando a que pede a operação.
        let do_candle = candle_core::utils::barrier_pool();
        assert_eq!(do_candle.n_workers() + 1, threads_padrao());
        let prioridades = Mutex::new(Vec::new());
        do_candle.execute(|_| prioridades.lock().unwrap().push(prioridade::da_thread()));
        let prioridades = prioridades.into_inner().unwrap();
        assert_eq!(prioridades.len(), do_candle.n_workers() + 1);
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            let reduzidas = nossas.into_iter().map(|(_, nice)| nice).chain(prioridades);
            assert!(
                reduzidas
                    .into_iter()
                    .all(|nice| nice == Some(prioridade::NICE))
            );
        }
    }

    /// C4: sem os arquivos, vetorizar falha com erro, sem pânico.
    #[test]
    fn c4_sem_arquivos_falha_com_erro() {
        let pasta =
            std::env::temp_dir().join(format!("memoria-sentido-vazio-{}", std::process::id()));
        let erro = sentido(&pasta, 1).consulta("x").unwrap_err();
        assert!(erro.to_string().contains("config.json"), "{erro}");
    }
}
