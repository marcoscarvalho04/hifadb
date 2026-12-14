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

/// A prioridade de quem vetoriza: abaixo do uso da máquina. As declarações vêm da libc, que todo binário unix já liga.
mod prioridade {
    /// No Linux a prioridade é da thread: `nice` 10 só nela.
    #[cfg(target_os = "linux")]
    pub fn reduzir() {
        const PRIO_PROCESS: i32 = 0;
        const NICE: i32 = 10;
        unsafe extern "C" {
            fn gettid() -> i32;
            fn setpriority(qual: i32, quem: u32, prioridade: i32) -> i32;
        }
        // SAFETY: as duas só leem e mudam a prioridade da própria thread.
        unsafe {
            setpriority(PRIO_PROCESS, gettid() as u32, NICE);
        }
    }

    /// No macOS o `nice` é do processo inteiro, e baixaria também o servidor que responde os hooks. A thread recebe a
    /// classe de serviço `utility`, que é o jeito do sistema de dizer "trabalho longo, abaixo do que o usuário vê".
    #[cfg(target_os = "macos")]
    pub fn reduzir() {
        const QOS_CLASS_UTILITY: u32 = 0x11;
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(classe: u32, relativa: i32) -> i32;
        }
        // SAFETY: só muda a classe de serviço da própria thread.
        unsafe {
            pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
        }
    }

    /// No Windows, usado só para desenvolver, a prioridade fica a do processo.
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn reduzir() {}
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelo::{self, PADRAO};
    use porta::Vetorizador;
    use serde_json::Value;
    use std::time::Instant;

    /// A pasta com o modelo baixado: `MEMORIA_MODELO`, ou a do diretório da memória. Sem modelo, o teste é pulado.
    fn modelo_baixado(teste: &str) -> Option<PathBuf> {
        let pasta = std::env::var_os("MEMORIA_MODELO")
            .map(PathBuf::from)
            .or_else(|| {
                crate::diretorio::do_ambiente()
                    .ok()
                    .map(|d| d.join("modelo"))
            })?;
        match modelo::conferir(&pasta, PADRAO) {
            Ok(_) => Some(pasta),
            Err(motivo) => {
                eprintln!("AVISO: {teste} pulado: {motivo}");
                None
            }
        }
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
        let Some(pasta) = modelo_baixado("c7") else {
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

    /// C13: 100 textos de 200 caracteres em menos de 10 s, com as threads padrão (metade dos núcleos).
    #[test]
    fn c13_cem_textos_em_menos_de_dez_segundos() {
        let Some(pasta) = modelo_baixado("c13") else {
            return;
        };
        let nucleos = thread::available_parallelism().map_or(1, usize::from);
        let threads = (nucleos / 2).max(1);
        let sentido = sentido(&pasta, threads);
        sentido.consulta("aquecer").unwrap();
        let base = "A memória guarda decisões, regras e armadilhas de cada projeto para a próxima sessão retomar o \
                    trabalho sem perguntar de novo o que já foi resolvido antes por outro agente. ";
        let textos: Vec<String> = (0..100)
            .map(|i| format!("{i} {base}{base}").chars().take(200).collect())
            .collect();
        assert!(textos.iter().all(|t| t.chars().count() == 200));
        let inicio = Instant::now();
        let vetores = sentido.passagens(&textos).unwrap();
        let tempo = inicio.elapsed();
        eprintln!("c13: 100 textos de 200 caracteres em {tempo:?} com {threads} threads");
        assert_eq!(vetores.len(), 100);
        assert!(tempo.as_secs_f64() < 10.0, "{tempo:?}");
    }

    /// C15: a vetorização roda nas threads dela, e só nelas: `sentido.threads` é o tamanho do conjunto.
    #[test]
    fn c15_vetoriza_so_nas_threads_dela() {
        let Some(pasta) = modelo_baixado("c15") else {
            return;
        };
        let sentido = sentido(&pasta, 2);
        sentido.consulta("x").unwrap();
        let carregado = sentido.carregado().unwrap();
        assert_eq!(carregado.threads.current_num_threads(), 2);
        let nomes = carregado
            .threads
            .install(|| thread::current().name().map(str::to_string));
        assert!(nomes.unwrap().starts_with("sentido-"));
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
