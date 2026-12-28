//! `memoria consolidar`: as sessões viram páginas duráveis escritas por um agente de linha de comando que já está na
//! máquina (`claude -p` ou `codex exec`), sem chave de API. O executor recebe o resumo e as observações da sessão,
//! saneados de novo, e devolve as páginas em JSON. Nada é gravado antes de a resposta inteira passar na validação: uma
//! resposta pela metade não deixa meia consolidação, e a sessão continua pendente.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use porta::http::codificar;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::captura::{self, SESSAO_ENCERRADA, SESSAO_INTERROMPIDA};
use crate::cliente::{Cliente, Pedidos, desligar_do_terminal, esperar_a_vizinhanca, recusa};
use crate::diretorio::{Diretorio, NOME_DO_PARTICIPANTE, PROPOSITO, gravar_privado};
use crate::ferramentas::{
    EscritaDePagina, caminho_valido, entidade_da_pagina, escrita_de_pagina, instante_iso,
};
use crate::progresso::{Consolidado, MARGEM_DO_RELOGIO_MS, Progresso, posicao_do_id};
use crate::resumo::{self, cortar_em_caracteres};
use crate::saneador::sanear;

/// O texto do pedido vai dentro do binário: o formato que a validação espera e o que o pedido pede andam juntos.
pub const PEDIDO: &str = include_str!("../consolidar.md");
pub const TEMPO_LIMITE_PADRAO_SEGUNDOS: u64 = 300;

const TIPO_CONSOLIDADA: &str = "sessao_consolidada";
/// A consolidação que não rodou porque outra da mesma sessão está rodando. Não é falha da sessão, e não vai para
/// `ultima_falha`.
pub const OCUPADA: &str = "já há uma consolidação desta sessão em andamento";
const TIPOS_ACEITOS: [&str; 4] = ["decisao", "armadilha", "procedimento", "nota"];
/// Uma regra entra no briefing de toda sessão como norma: só o humano a escreve. A do executor fica como proposta.
const TIPO_REGRA: &str = "regra";
const TIPO_DA_PROPOSTA: &str = "nota";
const PREFIXO_DA_PROPOSTA: &str = "Proposta de regra: ";
const PREFIXO_DO_AUTOR: &str = "consolidador:";
/// As páginas de resumo são da captura; o consolidador não escreve nelas.
const PASTA_DAS_SESSOES: &str = "sessoes/";
/// Os caracteres da resposta recusada que o erro mostra.
const COMECO_DA_RESPOSTA: usize = 300;
const STATUS_ESQUECIDO: u16 = 410;
const STATUS_SEM_CONTEUDO: u16 = 404;
/// O mais que se espera a saída de um executor que já terminou: um neto que herdou o pipe não pode prender o comando.
const ESPERA_DA_SAIDA: Duration = Duration::from_secs(5);
/// Quanto a rodada espera o leitor de vizinhança alcançar o registro antes de ler as observações da sessão.
const ESPERA_DA_VIZINHANCA: Duration = Duration::from_secs(30);
const INTERVALO_DA_ESPERA: Duration = Duration::from_millis(50);

/// O agente de linha de comando que escreve as páginas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Executor {
    Claude,
    Codex,
}

impl Executor {
    pub fn de_nome(nome: &str) -> Result<Executor, String> {
        match nome {
            "claude" => Ok(Executor::Claude),
            "codex" => Ok(Executor::Codex),
            outro => Err(format!(
                "consolidar.executor {outro} não existe: use claude ou codex"
            )),
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Executor::Claude => "claude",
            Executor::Codex => "codex",
        }
    }

    /// O pedido vai pelo stdin nos dois: na linha de comando, ele ficaria visível na lista de processos.
    fn argumentos(self) -> &'static [&'static str] {
        match self {
            Executor::Claude => &["-p", "--output-format", "json"],
            Executor::Codex => &["exec"],
        }
    }

    pub fn autor(self) -> String {
        format!("{PREFIXO_DO_AUTOR}{}", self.nome())
    }

    /// O texto que o modelo respondeu. O `claude` o embrulha num envelope JSON com `result`; o `codex exec` escreve
    /// no stdout só a última mensagem.
    fn texto_da_resposta(self, saida: &str) -> Result<String, String> {
        match self {
            Executor::Codex => Ok(saida.to_string()),
            Executor::Claude => {
                let envelope: Value = serde_json::from_str(saida.trim())
                    .map_err(|_| fora_do_formato(saida, "a saída do claude não é JSON"))?;
                let texto = envelope["result"].as_str().unwrap_or_default();
                if envelope["is_error"].as_bool() == Some(true) {
                    return Err(format!(
                        "o executor claude respondeu com erro: {}",
                        comeco(texto)
                    ));
                }
                envelope["result"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| fora_do_formato(saida, "a saída do claude não tem result"))
            }
        }
    }
}

/// O que a configuração escolhe do consolidador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consolidacao {
    pub executor: String,
    /// Cada `SessionEnd` dispara a consolidação em segundo plano.
    pub automatico: bool,
    /// Uma consolidação em segundo plano a cada tantas observações novas; `0` desliga (spec 70).
    pub a_cada_observacoes: u64,
    pub tempo_limite: Duration,
}

impl Consolidacao {
    /// O que a configuração declarou em `consolidar`; o que faltar, o padrão: `claude`, manual, 300 s.
    pub fn da_configuracao(configuracao: &Value) -> Consolidacao {
        let consolidar = &configuracao["consolidar"];
        Consolidacao {
            executor: consolidar["executor"]
                .as_str()
                .filter(|e| !e.trim().is_empty())
                .unwrap_or(Executor::Claude.nome())
                .to_string(),
            automatico: consolidar["automatico"].as_bool().unwrap_or(false),
            // Só um inteiro maior ou igual a 0 vale: `-1`, `"abc"` e `1.5` ficam `0`.
            a_cada_observacoes: consolidar["a_cada_observacoes"].as_u64().unwrap_or(0),
            tempo_limite: Duration::from_secs(
                consolidar["tempo_limite_segundos"]
                    .as_u64()
                    .filter(|s| *s > 0)
                    .unwrap_or(TEMPO_LIMITE_PADRAO_SEGUNDOS),
            ),
        }
    }

    pub fn para_configuracao(&self) -> Value {
        let mut configuracao = json!({
            "executor": self.executor,
            "automatico": self.automatico,
            "tempo_limite_segundos": self.tempo_limite.as_secs(),
        });
        // O padrão (`0`, desligado) não vai para o arquivo: quem não configurou fica com a configuração de sempre.
        if self.a_cada_observacoes > 0 {
            configuracao["a_cada_observacoes"] = json!(self.a_cada_observacoes);
        }
        configuracao
    }
}

/// Uma observação da sessão, decifrada do cofre.
#[derive(Clone, Debug, PartialEq)]
pub struct ObservacaoLida {
    pub evento: String,
    pub ferramenta: String,
    pub origem: String,
    pub texto: String,
}

/// O que o executor recebe de uma sessão.
pub struct RegistroDaSessao<'a> {
    pub sessao: &'a str,
    pub projeto: &'a str,
    pub resumo: &'a str,
    pub observacoes: &'a [ObservacaoLida],
    /// Rodada incremental: as páginas que as rodadas anteriores deixaram, com o corpo de agora (caminho, corpo).
    pub paginas_anteriores: &'a [(String, String)],
    /// Rodada incremental: as observações são só as novas desde a última consolidação.
    pub incremental: bool,
}

/// O pedido inteiro, saneado: as observações já foram saneadas na captura, mas um padrão de segredo novo no saneador
/// ainda pega o que entrou antes dele, e o texto sai da máquina.
pub fn montar_pedido(registro: &RegistroDaSessao) -> String {
    let mut pedido = format!(
        "{}\n\n# Sessão {} do projeto {}\n\n## Resumo\n\n{}\n\n## Observações\n",
        PEDIDO.trim_end(),
        registro.sessao,
        registro.projeto,
        registro.resumo.trim_end()
    );
    if registro.incremental {
        pedido.push_str(
            "\n(Rodada incremental: só as observações novas desde a última consolidação. As páginas que as rodadas \
anteriores deixaram estão abaixo; atualize uma com o mesmo caminho se o que aprendeu agora a muda.)\n",
        );
    }
    if registro.observacoes.is_empty() {
        pedido.push_str("\n(nenhuma)\n");
    }
    for observacao in registro.observacoes {
        let ferramenta = if observacao.ferramenta.is_empty() {
            String::new()
        } else {
            format!(" {}", observacao.ferramenta)
        };
        pedido.push_str(&format!(
            "\n### {}{ferramenta} ({})\n\n{}\n",
            observacao.evento, observacao.origem, observacao.texto
        ));
    }
    if !registro.paginas_anteriores.is_empty() {
        pedido.push_str("\n## Páginas já gravadas desta sessão\n");
        for (caminho, corpo) in registro.paginas_anteriores {
            pedido.push_str(&format!("\n### {caminho}\n\n{}\n", corpo.trim_end()));
        }
    }
    sanear(&pedido)
}

/// Uma página como o executor a propõe, já com a regra rebaixada a proposta.
#[derive(Clone, Debug, PartialEq)]
pub struct PaginaProposta {
    pub caminho: String,
    pub titulo: String,
    pub corpo: String,
    pub tipo: String,
}

#[derive(Deserialize)]
struct Resposta {
    paginas: Vec<PaginaRecebida>,
}

#[derive(Deserialize)]
struct PaginaRecebida {
    caminho: String,
    titulo: String,
    corpo: String,
    tipo: String,
}

/// As páginas da saída do executor. Uma página inválida recusa a resposta inteira.
pub fn interpretar(executor: Executor, saida: &str) -> Result<Vec<PaginaProposta>, String> {
    let texto = executor.texto_da_resposta(saida)?;
    let resposta: Resposta = serde_json::from_str(sem_cerca(&texto))
        .or_else(|e| entre_chaves(&texto).ok_or(e).and_then(serde_json::from_str))
        .map_err(|e| fora_do_formato(&texto, &e.to_string()))?;
    resposta
        .paginas
        .into_iter()
        .map(|p| proposta(p).map_err(|motivo| fora_do_formato(&texto, &motivo)))
        .collect()
}

fn proposta(pagina: PaginaRecebida) -> Result<PaginaProposta, String> {
    for (campo, valor) in [
        ("caminho", &pagina.caminho),
        ("titulo", &pagina.titulo),
        ("corpo", &pagina.corpo),
        ("tipo", &pagina.tipo),
    ] {
        if valor.trim().is_empty() {
            return Err(format!("uma página veio sem {campo}"));
        }
    }
    let caminho = pagina.caminho.trim().to_string();
    caminho_valido(&caminho)?;
    if caminho.starts_with(PASTA_DAS_SESSOES) {
        return Err(format!(
            "caminho recusado: {caminho} ({PASTA_DAS_SESSOES} é dos resumos de sessão)"
        ));
    }
    let tipo = pagina.tipo.trim();
    let (tipo, titulo) = if tipo == TIPO_REGRA {
        (
            TIPO_DA_PROPOSTA.to_string(),
            format!("{PREFIXO_DA_PROPOSTA}{}", pagina.titulo.trim()),
        )
    } else if TIPOS_ACEITOS.contains(&tipo) {
        (tipo.to_string(), pagina.titulo.trim().to_string())
    } else {
        return Err(format!(
            "tipo {tipo} não é aceito: use {}",
            TIPOS_ACEITOS.join(", ")
        ));
    };
    Ok(PaginaProposta {
        caminho,
        titulo,
        corpo: pagina.corpo,
        tipo,
    })
}

/// O modelo às vezes cerca o JSON com ```json mesmo pedido para não cercar.
fn sem_cerca(texto: &str) -> &str {
    let texto = texto.trim();
    let Some(dentro) = texto.strip_prefix("```") else {
        return texto;
    };
    let dentro = dentro.strip_prefix("json").unwrap_or(dentro);
    dentro.strip_suffix("```").unwrap_or(dentro).trim()
}

/// Do primeiro `{` ao último `}`: o JSON quando o modelo escreveu uma frase antes ou depois dele.
fn entre_chaves(texto: &str) -> Option<&str> {
    let inicio = texto.find('{')?;
    let fim = texto.rfind('}')?;
    (inicio < fim).then(|| &texto[inicio..=fim])
}

fn comeco(texto: &str) -> String {
    sanear(&cortar_em_caracteres(texto.trim(), COMECO_DA_RESPOSTA))
}

fn fora_do_formato(recebido: &str, motivo: &str) -> String {
    format!(
        "a resposta do executor não está no formato {{\"paginas\": [{{\"caminho\", \"titulo\", \"corpo\", \"tipo\"}}]}} \
         ({motivo}); nada foi gravado. Começo do que veio: {}",
        comeco(recebido)
    )
}

/// O programa do executor no `PATH`. No Windows, o `claude` e o `codex` instalados pelo npm são `.cmd`, que o
/// `Command` não acha sozinho pelo nome.
pub fn achar_no_path(nome: &str, path: Option<OsString>) -> Option<PathBuf> {
    let path = path?;
    let extensoes: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ".com"]
    } else {
        &[""]
    };
    std::env::split_paths(&path)
        .filter(|pasta| !pasta.as_os_str().is_empty())
        .flat_map(|pasta| {
            extensoes
                .iter()
                .map(move |extensao| pasta.join(format!("{nome}{extensao}")))
        })
        .find(|candidato| executavel(candidato))
}

#[cfg(unix)]
fn executavel(caminho: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(caminho).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executavel(caminho: &Path) -> bool {
    caminho.is_file()
}

/// Roda o executor com o pedido no stdin e devolve o stdout. Passado o tempo limite, o processo e os filhos dele são
/// encerrados. `MEMORIA_DESLIGADA=1` faz os hooks da sessão do executor não capturarem nada: sem isso, consolidar uma
/// sessão criaria outra a consolidar.
pub fn chamar(
    executor: Executor,
    programa: &Path,
    pedido: &str,
    limite: Duration,
) -> Result<String, String> {
    let nome = executor.nome();
    let mut comando = Command::new(programa);
    comando
        .args(executor.argumentos())
        .env("MEMORIA_DESLIGADA", "1")
        .current_dir(pasta_neutra())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    grupo_proprio(&mut comando);
    let mut filho = comando
        .spawn()
        .map_err(|e| format!("o executor {nome} não rodou ({}): {e}", programa.display()))?;
    let mut entrada = filho.stdin.take();
    let pedido = pedido.as_bytes().to_vec();
    // Escrever num thread: um executor que não lê o stdin enquanto escreve no stdout travaria os dois pipes.
    thread::spawn(move || {
        if let Some(entrada) = entrada.as_mut() {
            let _ = entrada.write_all(&pedido);
        }
    });
    let saida = ler_em_segundo_plano(filho.stdout.take());
    let erros = ler_em_segundo_plano(filho.stderr.take());
    let status = esperar(&mut filho, limite).ok_or_else(|| {
        encerrar(&mut filho);
        format!(
            "o executor {nome} passou de {} s e foi encerrado; nada foi gravado",
            limite.as_secs()
        )
    })?;
    let saida = saida.recv_timeout(ESPERA_DA_SAIDA).unwrap_or_default();
    if !status.success() {
        let erros = erros.recv_timeout(ESPERA_DA_SAIDA).unwrap_or_default();
        return Err(format!(
            "o executor {nome} saiu com {status}: {}",
            comeco(&String::from_utf8_lossy(&erros))
        ));
    }
    Ok(String::from_utf8_lossy(&saida).into_owned())
}

/// Fora do projeto e do diretório da memória: o executor não tem o que ler em volta, nem o token.
fn pasta_neutra() -> PathBuf {
    let pasta = std::env::temp_dir().join("memoria-consolidador");
    let _ = fs::create_dir_all(&pasta);
    pasta
}

fn ler_em_segundo_plano(fonte: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (enviar, receber) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut fonte) = fonte {
            let _ = fonte.read_to_end(&mut bytes);
        }
        let _ = enviar.send(bytes);
    });
    receber
}

fn esperar(filho: &mut Child, limite: Duration) -> Option<ExitStatus> {
    let prazo = Instant::now() + limite;
    loop {
        if let Ok(Some(status)) = filho.try_wait() {
            return Some(status);
        }
        if Instant::now() >= prazo {
            return None;
        }
        thread::sleep(INTERVALO_DA_ESPERA);
    }
}

#[cfg(unix)]
fn grupo_proprio(comando: &mut Command) {
    use std::os::unix::process::CommandExt;
    comando.process_group(0);
}

#[cfg(not(unix))]
fn grupo_proprio(_: &mut Command) {}

/// O executor e os filhos dele: o `claude` e o `codex` sobem processos próprios, que matar só o primeiro deixaria
/// rodando.
fn encerrar(filho: &mut Child) {
    let pid = filho.id().to_string();
    #[cfg(unix)]
    // O `--` separa o grupo (pid negativo) das opções: sem ele, o `kill` do procps lê `-{pid}` como opção, sai com 0 e
    // não encerra nada.
    let arvore = Command::new("kill")
        .args(["-s", "KILL", "--", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(windows)]
    let arvore = Command::new(
        std::env::var_os("SystemRoot")
            .map(|raiz| PathBuf::from(raiz).join("System32").join("taskkill.exe"))
            .unwrap_or_else(|| PathBuf::from("taskkill")),
    )
    .args(["/PID", &pid, "/T", "/F"])
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status();
    #[cfg(not(any(unix, windows)))]
    let arvore: io::Result<ExitStatus> = Err(io::Error::other(pid));
    if !arvore.is_ok_and(|s| s.success()) {
        let _ = filho.kill();
    }
    let _ = filho.wait();
}

/// O que uma consolidação gravou.
#[derive(Debug, Default, PartialEq)]
pub struct Consolidada {
    pub sessao: String,
    pub executor: String,
    pub gravadas: Vec<String>,
    /// Páginas do consolidador cujo corpo não mudou: nenhuma versão nova.
    pub inalteradas: Vec<String>,
    /// Páginas escritas por outro autor no mesmo caminho: o consolidador não as reescreve.
    pub alheias: Vec<String>,
}

impl Consolidada {
    pub fn json(&self) -> Value {
        json!({
            "sessao": self.sessao,
            "executor": self.executor,
            "gravadas": self.gravadas,
            "inalteradas": self.inalteradas,
            "alheias": self.alheias,
        })
    }
}

/// Consolida a sessão. Uma falha fica registrada como a última, para `memoria estado`.
pub fn consolidar_sessao(
    cliente: &Cliente,
    diretorio: &Diretorio,
    sessao: &str,
    modo: Modo,
) -> Result<Consolidada, String> {
    let consolidada = consolidar(cliente, diretorio, sessao, modo);
    if let Err(erro) = &consolidada
        && !erro.starts_with(OCUPADA)
    {
        registrar_falha(diretorio, sessao, erro);
    }
    consolidada
}

/// Como uma rodada manual ou final difere da periódica.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modo {
    /// `--tudo`: ignora o corte e relê a sessão inteira, como a primeira rodada.
    pub tudo: bool,
    /// `--esperar`: se há rodada em andamento, espera por ela em vez de sair; é a rodada final do `SessionEnd`.
    pub esperar: bool,
}

fn consolidar(
    cliente: &Cliente,
    diretorio: &Diretorio,
    sessao: &str,
    modo: Modo,
) -> Result<Consolidada, String> {
    let configuracao = diretorio.consolidacao();
    let executor = Executor::de_nome(&configuracao.executor)?;
    let programa = achar_no_path(executor.nome(), std::env::var_os("PATH")).ok_or_else(|| {
        format!(
            "o executor {} não está no PATH: instale-o ou escolha outro em consolidar.executor; nada foi gravado",
            executor.nome()
        )
    })?;
    let sessao = captura::sessao_valida(sessao).ok_or("o id da sessão está vazio")?;
    let titular = format!("sessao:{sessao}");
    let Some(projeto) = cliente.ler(&titular, "projeto")?["v"]
        .as_str()
        .map(|p| p.strip_prefix("projeto:").unwrap_or(p).to_string())
    else {
        return Err(format!("não há sessão {sessao}"));
    };
    if cliente.ler(&titular, "esquecida")?["v"].as_bool() == Some(true) {
        return Err(format!(
            "a sessão {sessao} foi esquecida: não há o que consolidar"
        ));
    }
    // Uma consolidação por sessão: a trava vale enquanto `_trava` vive, e o sistema a solta se o processo morre.
    let progresso = Progresso::da_sessao(diretorio, &sessao);
    let Some(_trava) = progresso
        .travar(modo.esperar)
        .map_err(|e| format!("a trava da sessão {sessao} não abriu: {e}"))?
    else {
        return Err(format!("{OCUPADA}: {sessao}"));
    };
    let anterior = if modo.tudo {
        None
    } else {
        progresso.consolidado()
    };
    // A contagem do hook quando a rodada começa: o que chegar depois fica para a próxima.
    let contagem_inicial = progresso.contagem();
    // As observações vêm pela travessia: a rodada automática dispara logo depois da escrita que a contou, e sem
    // esperar a vizinhança ela pode ler zero observações, ficar sem corte e não gravar o progresso.
    if !esperar_a_vizinhanca(cliente, ESPERA_DA_VIZINHANCA) {
        eprintln!(
            "memoria consolidar: a vizinhança não alcançou o registro a tempo; a rodada lê o que ela tiver"
        );
    }
    let resumo = resumo_da_sessao(cliente, &projeto, &sessao)?;
    let lidas = observacoes_da_sessao(cliente, &titular, anterior.as_ref())?;
    let paginas_anteriores = match &anterior {
        Some(a) => corpos_das_paginas(cliente, &projeto, &a.paginas)?,
        None => Vec::new(),
    };
    let pedido = montar_pedido(&RegistroDaSessao {
        sessao: &sessao,
        projeto: &projeto,
        resumo: &resumo,
        observacoes: &lidas.observacoes,
        paginas_anteriores: &paginas_anteriores,
        incremental: anterior.is_some(),
    });
    let saida = chamar(executor, &programa, &pedido, configuracao.tempo_limite)?;
    let paginas = interpretar(executor, &saida)?;
    let mut consolidada = Consolidada {
        sessao: sessao.clone(),
        executor: executor.nome().to_string(),
        ..Consolidada::default()
    };
    let autor = executor.autor();
    for pagina in &paginas {
        let entidade = entidade_da_pagina(&projeto, &pagina.caminho);
        let anterior = cliente.por_que(&entidade, "corpo")?;
        if !anterior.is_null() {
            let do_consolidador = anterior["dados"]["agente"]["v"]
                .as_str()
                .is_some_and(|a| a.starts_with(PREFIXO_DO_AUTOR));
            if !do_consolidador {
                consolidada.alheias.push(pagina.caminho.clone());
                continue;
            }
            if cliente.ler(&entidade, "corpo")?["v"].as_str()
                == Some(sanear(&pagina.corpo).as_str())
            {
                consolidada.inalteradas.push(pagina.caminho.clone());
                continue;
            }
        }
        cliente.pedir_json(
            "POST",
            "/escrever",
            Some(&escrita_de_pagina(&EscritaDePagina {
                projeto: &projeto,
                caminho: &pagina.caminho,
                titulo: &pagina.titulo,
                corpo: &pagina.corpo,
                tipo: &pagina.tipo,
                agente: &autor,
                sessao: Some(&sessao),
            })),
        )?;
        consolidada.gravadas.push(pagina.caminho.clone());
    }
    cliente.pedir_json(
        "POST",
        "/escrever",
        Some(&json!({
            "tipo": TIPO_CONSOLIDADA,
            "papeis": {"sessao": titular},
            "dados": {
                "consolidada_em": {"t": "instante", "v": agora()},
                "executor": {"t": "texto", "v": executor.nome()},
                "paginas": {"t": "quantia", "q": paginas.len(), "u": "paginas"},
            },
            "autor": NOME_DO_PARTICIPANTE,
            "proposito": PROPOSITO,
        })),
    )?;
    // O progresso é local e não é o que decide se a consolidação valeu: se não gravar, a próxima rodada lê de novo o
    // que já leu, e as páginas não mudam (C9).
    let mut deixadas = anterior
        .as_ref()
        .map_or_else(Vec::new, |a| a.paginas.clone());
    for caminho in consolidada.gravadas.iter().chain(&consolidada.inalteradas) {
        if !deixadas.contains(caminho) {
            deixadas.push(caminho.clone());
        }
    }
    // Leitura cortada pelo servidor: o corte fica onde estava, para o que ficou de fora ser lido depois.
    let novo_corte = if lidas.cortada { None } else { lidas.ate };
    let (instante, id) = novo_corte
        .or_else(|| anterior.as_ref().map(|a| (a.instante, a.id.clone())))
        .unzip();
    if let (Some(instante), Some(id)) = (instante, id)
        && let Err(e) = progresso.gravar_consolidado(&Consolidado {
            instante,
            id,
            contagem: contagem_inicial,
            paginas: deixadas,
        })
    {
        eprintln!("memoria consolidar: o progresso da sessão não ficou gravado: {e}");
    }
    Ok(consolidada)
}

/// O corpo da página `sessoes/<id>` e os trechos de prompt dela, como a leitura da página os junta.
fn resumo_da_sessao(cliente: &Cliente, projeto: &str, sessao: &str) -> Result<String, String> {
    let pagina = entidade_da_pagina(projeto, &format!("{PASTA_DAS_SESSOES}{sessao}"));
    let corpo = cliente.ler(&pagina, "corpo")?["v"]
        .as_str()
        .unwrap_or("(a sessão não tem resumo)")
        .to_string();
    let trechos = match cliente.ler(&format!("sessao:{sessao}"), "trechos_de_prompt")?["v"].as_str()
    {
        Some(referencia) => ler_cofre(cliente, referencia)?,
        None => None,
    };
    Ok(resumo::juntar(&corpo, trechos.as_deref()))
}

/// O `desde` que a travessia leva: o instante do corte recuado pela margem do relógio (C17). Sem corte, a sessão toda.
fn desde_do_corte(corte: Option<&Consolidado>) -> Option<i64> {
    corte.map(|c| c.instante - MARGEM_DO_RELOGIO_MS)
}

/// O que uma rodada lê da sessão.
struct Lidas {
    observacoes: Vec<ObservacaoLida>,
    /// O instante e o `id` da observação mais nova lida: o corte da rodada seguinte.
    ate: Option<(i64, String)>,
    /// O servidor cortou a travessia: o que ficou de fora não foi lido, então o corte não pode avançar (spec 70, C3).
    cortada: bool,
}

/// Das entradas da travessia, as que o corte ainda não cobre: as de `id` maior que o dele na mesma partição. O servidor
/// recebe o corte recuado pela margem do relógio, então volta com entradas que já foram lidas; o `id`, que só cresce
/// na ordem da gravação, é o que as separa. Uma entrada sem `id`, ou de outra partição, entra: repetir não faz mal, e
/// perder, sim.
fn entradas_novas(entradas: Vec<Value>, corte: Option<&Consolidado>) -> Vec<Value> {
    let Some((particao_do_corte, posicao_do_corte)) = corte.and_then(|c| posicao_do_id(&c.id))
    else {
        return entradas;
    };
    entradas
        .into_iter()
        .filter(|e| match e["id"].as_str().and_then(posicao_do_id) {
            Some((particao, posicao)) => {
                particao != particao_do_corte || posicao > posicao_do_corte
            }
            None => true,
        })
        .collect()
}

/// As observações da sessão na ordem em que foram capturadas, decifradas do cofre. Com corte, só as novas.
fn observacoes_da_sessao(
    cliente: &Cliente,
    titular: &str,
    corte: Option<&Consolidado>,
) -> Result<Lidas, String> {
    let (todas, cortada) = cliente.atravessar_desde(
        &[titular.to_string()],
        &["observacao_registrada"],
        1,
        desde_do_corte(corte),
    )?;
    let da_sessao = todas
        .into_iter()
        .filter(|e| e["papeis"]["sessao"] == titular)
        .collect();
    let mut entradas = entradas_novas(da_sessao, corte);
    entradas.sort_by_key(|e| e["instante"].as_i64().unwrap_or_default());
    entradas.dedup_by(|a, b| a["papeis"]["observacao"] == b["papeis"]["observacao"]);
    let ate = entradas
        .iter()
        .filter_map(|e| Some((e["instante"].as_i64()?, e["id"].as_str()?.to_string())))
        .max_by_key(|(instante, id)| (posicao_do_id(id).map_or(0, |(_, p)| p), *instante));
    let mut observacoes = Vec::new();
    for entrada in entradas {
        let dados = &entrada["dados"];
        let Some(referencia) = dados["conteudo"]["v"].as_str() else {
            continue;
        };
        let Some(texto) = ler_cofre(cliente, referencia)? else {
            continue;
        };
        let campo = |nome: &str| dados[nome]["v"].as_str().unwrap_or_default().to_string();
        observacoes.push(ObservacaoLida {
            evento: campo("evento"),
            ferramenta: campo("ferramenta"),
            origem: campo("origem"),
            texto,
        });
    }
    if cortada {
        eprintln!(
            "memoria consolidar: o servidor cortou a leitura da sessão; o corte não avança, e a próxima rodada lê de novo"
        );
    }
    Ok(Lidas {
        observacoes,
        ate,
        cortada,
    })
}

/// Os corpos de agora das páginas que as rodadas anteriores deixaram. Uma página que sumiu fica de fora.
fn corpos_das_paginas(
    cliente: &Cliente,
    projeto: &str,
    caminhos: &[String],
) -> Result<Vec<(String, String)>, String> {
    let mut paginas = Vec::new();
    for caminho in caminhos {
        let corpo = cliente.ler(&entidade_da_pagina(projeto, caminho), "corpo")?;
        if let Some(corpo) = corpo["v"].as_str() {
            paginas.push((caminho.clone(), corpo.to_string()));
        }
    }
    Ok(paginas)
}

/// O texto guardado no cofre, ou nada quando a sessão foi esquecida ou o cofre não o tem.
fn ler_cofre(cliente: &Cliente, referencia: &str) -> Result<Option<String>, String> {
    let alvo = format!(
        "/cofre?referencia={}&proposito={PROPOSITO}",
        codificar(referencia, false)
    );
    match cliente.pedir("GET", &alvo, None) {
        Ok((200, resposta)) => Ok(resposta["texto"].as_str().map(str::to_string)),
        Ok((STATUS_ESQUECIDO | STATUS_SEM_CONTEUDO, _)) => Ok(None),
        Ok((status, resposta)) => Err(recusa(status, &resposta)),
        Err(e) => Err(format!("a memória não respondeu: {e}")),
    }
}

/// As sessões encerradas ou interrompidas, nem esquecidas nem totalmente consolidadas, na ordem das entidades. Uma
/// sessão consolidada no meio, com observações depois do corte, continua pendente (spec 70, C11).
pub fn pendentes(memoria: &impl Pedidos, diretorio: &Diretorio) -> Result<Vec<String>, String> {
    let mut pendentes = Vec::new();
    for entidade in memoria.entidades("sessao")? {
        let estado = memoria.ler(&entidade, "estado_da_sessao")?;
        if ![SESSAO_ENCERRADA, SESSAO_INTERROMPIDA]
            .contains(&estado["v"].as_str().unwrap_or_default())
        {
            continue;
        }
        let sessao = entidade
            .strip_prefix("sessao:")
            .unwrap_or(&entidade)
            .to_string();
        let consolidada = !memoria.ler(&entidade, "consolidada_em")?.is_null();
        let com_observacoes_novas = Progresso::da_sessao(diretorio, &sessao)
            .tem_observacoes_novas()
            .unwrap_or(false);
        if (consolidada && !com_observacoes_novas)
            || memoria.ler(&entidade, "esquecida")?["v"].as_bool() == Some(true)
        {
            continue;
        }
        pendentes.push(sessao);
    }
    Ok(pendentes)
}

fn registrar_falha(diretorio: &Diretorio, sessao: &str, erro: &str) {
    let falha = json!({"sessao": sessao, "instante": instante_iso(agora()), "erro": erro});
    if let Err(e) = gravar_privado(
        &diretorio.falha_da_consolidacao(),
        falha.to_string().as_bytes(),
    ) {
        eprintln!("memoria consolidar: a falha não ficou registrada: {e}");
    }
}

/// A última falha de consolidação, ou nulo.
pub fn ultima_falha(diretorio: &Diretorio) -> Value {
    fs::read(diretorio.falha_da_consolidacao())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null)
}

/// `memoria consolidar --sessao <id>` desligado do terminal: o hook sai no prazo dele, e o executor leva minutos.
/// Com `esperar`, o filho espera a rodada que já corre em vez de sair (rodada final).
pub fn disparar_em_segundo_plano(
    diretorio: &Diretorio,
    sessao: &str,
    esperar: bool,
) -> io::Result<()> {
    let mut comando = Command::new(std::env::current_exe()?);
    comando.args(["consolidar", "--sessao", sessao]);
    if esperar {
        comando.arg("--esperar");
    }
    comando
        .env("MEMORIA_DIR", &diretorio.raiz)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    desligar_do_terminal(&mut comando);
    // O filho não é esperado: ele vive além do hook.
    comando.spawn().map(drop)
}

fn agora() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// C17: o `desde` é o instante do corte menos 60 s, e sem corte não há `desde`.
    #[test]
    fn c17_desde_e_o_corte_recuado_pela_margem() {
        let corte = Consolidado {
            instante: 1_000_000,
            id: "memoria/p0/9".into(),
            contagem: 3,
            paginas: Vec::new(),
        };
        assert_eq!(desde_do_corte(Some(&corte)), Some(940_000));
        assert_eq!(desde_do_corte(None), None);
    }

    fn envelope(resultado: &str) -> String {
        json!({"type": "result", "subtype": "success", "is_error": false, "result": resultado})
            .to_string()
    }

    /// C1 e C9: o pedido leva o texto embutido, o resumo e as observações, e sai saneado.
    #[test]
    fn c1_c9_pedido_com_resumo_e_observacoes_saneado() {
        let observacoes = [ObservacaoLida {
            evento: "PostToolUse".into(),
            ferramenta: "Bash".into(),
            origem: "agente".into(),
            texto: "command: deploy password=hunter2".into(),
        }];
        let pedido = montar_pedido(&RegistroDaSessao {
            sessao: "s1",
            projeto: "p",
            resumo: "# Sessão s1\n- prompts: 1 token=abc",
            observacoes: &observacoes,
            paginas_anteriores: &[],
            incremental: false,
        });
        assert!(pedido.starts_with(PEDIDO.trim_end()), "{pedido}");
        assert!(pedido.contains("# Sessão s1 do projeto p"), "{pedido}");
        assert!(pedido.contains("- prompts: 1"), "{pedido}");
        assert!(pedido.contains("### PostToolUse Bash (agente)"), "{pedido}");
        assert!(pedido.contains("command: deploy"), "{pedido}");
        assert!(!pedido.contains("hunter2"), "{pedido}");
        assert!(!pedido.contains("token=abc"), "{pedido}");
        assert!(pedido.contains("[removido:segredo]"), "{pedido}");
    }

    /// Contrato técnico: o texto embutido pede só JSON e lista os quatro tipos aceitos.
    #[test]
    fn pedido_embutido_pede_json_e_lista_os_tipos() {
        assert!(PEDIDO.contains("Responda só com JSON"));
        for tipo in TIPOS_ACEITOS {
            assert!(PEDIDO.contains(&format!("`{tipo}`")), "{tipo}");
        }
    }

    /// C2: `claude -p --output-format json` por padrão, `codex exec` quando a configuração diz.
    #[test]
    fn c2_executor_padrao_e_escolhido() {
        let padrao = Consolidacao::da_configuracao(&json!({}));
        assert_eq!(Executor::de_nome(&padrao.executor), Ok(Executor::Claude));
        assert_eq!(
            Executor::Claude.argumentos(),
            ["-p", "--output-format", "json"]
        );
        let codex = Consolidacao::da_configuracao(&json!({"consolidar": {"executor": "codex"}}));
        assert_eq!(Executor::de_nome(&codex.executor), Ok(Executor::Codex));
        assert_eq!(Executor::Codex.argumentos(), ["exec"]);
        assert!(Executor::de_nome("gpt").unwrap_err().contains("gpt"));
    }

    /// C10 e C11: o tempo limite padrão é 300 s e a consolidação automática começa desligada.
    #[test]
    fn c10_c11_padroes_da_configuracao() {
        let padrao = Consolidacao::da_configuracao(&json!({}));
        assert_eq!(padrao.tempo_limite, Duration::from_secs(300));
        assert!(!padrao.automatico);
        let escolhida = Consolidacao::da_configuracao(
            &json!({"consolidar": {"automatico": true, "tempo_limite_segundos": 7}}),
        );
        assert!(escolhida.automatico);
        assert_eq!(escolhida.tempo_limite, Duration::from_secs(7));
        assert_eq!(
            Consolidacao::da_configuracao(&json!({"consolidar": escolhida.para_configuracao()})),
            escolhida
        );
    }

    /// C5: uma resposta válida vira as páginas; o JSON cercado ou com frase em volta também.
    #[test]
    fn c5_resposta_valida() {
        let paginas = r#"{"paginas": [{"caminho": "decisoes/banco", "titulo": "Banco", "corpo": "SQLite.", "tipo": "decisao"}]}"#;
        let esperado = vec![PaginaProposta {
            caminho: "decisoes/banco".into(),
            titulo: "Banco".into(),
            corpo: "SQLite.".into(),
            tipo: "decisao".into(),
        }];
        assert_eq!(
            interpretar(Executor::Claude, &envelope(paginas)),
            Ok(esperado.clone())
        );
        assert_eq!(interpretar(Executor::Codex, paginas), Ok(esperado.clone()));
        let cercado = format!("```json\n{paginas}\n```");
        assert_eq!(
            interpretar(Executor::Claude, &envelope(&cercado)),
            Ok(esperado.clone())
        );
        let com_frase = format!("Aqui está:\n{paginas}\nPronto.");
        assert_eq!(interpretar(Executor::Codex, &com_frase), Ok(esperado));
        assert_eq!(
            interpretar(Executor::Codex, r#"{"paginas": []}"#),
            Ok(vec![])
        );
    }

    /// C5: fora do formato, o erro mostra o começo do que veio.
    #[test]
    fn c5_resposta_fora_do_formato() {
        for (executor, saida) in [
            (Executor::Claude, "isto não é json".to_string()),
            (Executor::Claude, envelope("não sei fazer isso")),
            (Executor::Codex, r#"{"outra": 1}"#.to_string()),
            (Executor::Codex, r#"{"paginas": [{"caminho": "a", "titulo": "t"}]}"#.to_string()),
            (Executor::Codex, r#"{"paginas": [{"caminho": "../x", "titulo": "t", "corpo": "c", "tipo": "nota"}]}"#.to_string()),
            (Executor::Codex, r#"{"paginas": [{"caminho": "sessoes/x", "titulo": "t", "corpo": "c", "tipo": "nota"}]}"#.to_string()),
            (Executor::Codex, r#"{"paginas": [{"caminho": "a", "titulo": "t", "corpo": "c", "tipo": "sessao"}]}"#.to_string()),
            (Executor::Codex, r#"{"paginas": [{"caminho": "a", "titulo": " ", "corpo": "c", "tipo": "nota"}]}"#.to_string()),
        ] {
            let erro = interpretar(executor, &saida).unwrap_err();
            assert!(erro.contains("Começo do que veio"), "{erro}");
        }
        let erro = interpretar(
            Executor::Codex,
            &format!("resposta longa {}", "x".repeat(1_000)),
        )
        .unwrap_err();
        assert!(erro.contains("resposta longa xxx"), "{erro}");
        assert!(erro.len() < 1_000, "{erro}");
        let com_erro = json!({"is_error": true, "result": "limite de uso"}).to_string();
        assert!(
            interpretar(Executor::Claude, &com_erro)
                .unwrap_err()
                .contains("limite de uso")
        );
    }

    /// C6: uma regra vira nota com o título prefixado.
    #[test]
    fn c6_regra_vira_proposta() {
        let saida = r#"{"paginas": [{"caminho": "regras/testes", "titulo": "Sempre rodar testes", "corpo": "c", "tipo": "regra"}]}"#;
        let paginas = interpretar(Executor::Codex, saida).unwrap();
        assert_eq!(paginas[0].tipo, "nota");
        assert_eq!(paginas[0].titulo, "Proposta de regra: Sempre rodar testes");
    }

    /// C7: o autor é `consolidador:<executor>`.
    #[test]
    fn c7_autor_do_consolidador() {
        assert_eq!(Executor::Claude.autor(), "consolidador:claude");
        assert_eq!(Executor::Codex.autor(), "consolidador:codex");
    }

    /// C3: o executor é achado no PATH; sem ele, nada.
    #[test]
    fn c3_executor_no_path() {
        let pasta =
            std::env::temp_dir().join(format!("memoria-consolidar-path-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        let vazia = pasta.join("vazia");
        fs::create_dir_all(&vazia).unwrap();
        let nome = if cfg!(windows) { "falso.cmd" } else { "falso" };
        let programa = pasta.join(nome);
        fs::write(&programa, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&programa, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::join_paths([&vazia, &pasta]).unwrap();
        assert_eq!(achar_no_path("falso", Some(path)), Some(programa));
        let so_vazia = std::env::join_paths([&vazia]).unwrap();
        assert_eq!(achar_no_path("falso", Some(so_vazia)), None);
        assert_eq!(achar_no_path("falso", None), None);
        let _ = fs::remove_dir_all(&pasta);
    }

    fn entrada(id: &str, instante: i64) -> Value {
        json!({"id": id, "instante": instante, "papeis": {"observacao": format!("o{id}")}})
    }

    fn corte(id: &str, instante: i64) -> Consolidado {
        Consolidado {
            instante,
            id: id.into(),
            contagem: 0,
            paginas: vec![],
        }
    }

    fn ids(entradas: &[Value]) -> Vec<&str> {
        entradas.iter().map(|e| e["id"].as_str().unwrap()).collect()
    }

    /// C8: o servidor devolve também o que já foi lido, por causa da margem; só as de `id` maior que o do corte ficam.
    #[test]
    fn c8_so_as_de_id_maior_que_o_corte_ficam() {
        let entradas = vec![
            entrada("memoria/p0/10", 1000),
            entrada("memoria/p0/11", 1001),
            entrada("memoria/p0/12", 1002),
        ];
        let novas = entradas_novas(entradas, Some(&corte("memoria/p0/11", 1001)));
        assert_eq!(ids(&novas), ["memoria/p0/12"]);
    }

    /// C8: sem corte, a sessão inteira.
    #[test]
    fn c8_sem_corte_todas_entram() {
        let entradas = vec![entrada("memoria/p0/1", 1), entrada("memoria/p0/2", 2)];
        assert_eq!(entradas_novas(entradas, None).len(), 2);
    }

    /// C17: o relógio voltou. A observação nova tem instante menor que o do corte, mas `id` maior: entra. E a antiga,
    /// de `id` menor, fica de fora mesmo com um instante maior.
    #[test]
    fn c17_relogio_que_volta_nao_pula_nem_repete() {
        let entradas = vec![
            entrada("memoria/p0/20", 5000),
            entrada("memoria/p0/21", 4970),
            entrada("memoria/p0/19", 5010),
        ];
        let novas = entradas_novas(entradas, Some(&corte("memoria/p0/20", 5000)));
        assert_eq!(ids(&novas), ["memoria/p0/21"]);
    }

    /// Mais vale repetir que perder: sem `id`, ou de outra partição, a entrada entra.
    #[test]
    fn entrada_sem_id_ou_de_outra_particao_entra() {
        let entradas = vec![
            json!({"instante": 1, "papeis": {"observacao": "a"}}),
            entrada("memoria/p1/3", 2),
        ];
        assert_eq!(
            entradas_novas(entradas, Some(&corte("memoria/p0/9", 1))).len(),
            2
        );
    }

    /// C8: a rodada incremental diz que é incremental e leva o corpo das páginas já gravadas; C16: saneado de novo.
    #[test]
    fn c8_c16_pedido_incremental_leva_as_paginas_anteriores_saneadas() {
        let anteriores = [(
            "notas/x".to_string(),
            "um fato, password=hunter2".to_string(),
        )];
        let pedido = montar_pedido(&RegistroDaSessao {
            sessao: "s1",
            projeto: "p",
            resumo: "# Sessão s1",
            observacoes: &[],
            paginas_anteriores: &anteriores,
            incremental: true,
        });
        assert!(pedido.contains("Rodada incremental"), "{pedido}");
        assert!(
            pedido.contains("## Páginas já gravadas desta sessão"),
            "{pedido}"
        );
        assert!(pedido.contains("### notas/x"), "{pedido}");
        assert!(pedido.contains("um fato"), "{pedido}");
        assert!(!pedido.contains("hunter2"), "{pedido}");
    }

    /// C1 e C2: só um inteiro maior ou igual a 0 vale; o resto é 0, e o valor volta na configuração.
    #[test]
    fn c1_c2_a_cada_observacoes_so_vale_inteiro_nao_negativo() {
        let lido = |v: Value| {
            Consolidacao::da_configuracao(&json!({"consolidar": {"a_cada_observacoes": v}}))
        };
        assert_eq!(lido(json!(40)).a_cada_observacoes, 40);
        assert_eq!(lido(json!(0)).a_cada_observacoes, 0);
        for invalido in [
            json!(-1),
            json!("abc"),
            json!(1.5),
            json!("40"),
            json!(null),
        ] {
            assert_eq!(lido(invalido.clone()).a_cada_observacoes, 0, "{invalido}");
        }
        assert_eq!(
            Consolidacao::da_configuracao(&json!({})).a_cada_observacoes,
            0
        );
        assert_eq!(
            lido(json!(40)).para_configuracao()["a_cada_observacoes"],
            json!(40)
        );
    }
}
