//! Spec 63-memoria-briefing-e-handoff, critérios do briefing: `memoria hook` de verdade no `SessionStart`, com um
//! `memoria servir` de verdade, cada teste com um `MEMORIA_DIR` próprio. As páginas entram direto pela porta, como
//! `memoria_escrever_pagina` as escreveria.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use porta::http::{self, codificar};
use serde_json::{Value, json};

const MEMORIA: &str = env!("CARGO_BIN_EXE_memoria");
/// O nome da pasta de trabalho, que vira o projeto: ela não tem remoto do git.
const PROJETO: &str = "trabalho";
const OCIOSO_MINUTOS: f64 = 0.2;
/// Os índices leem o registro depois da escrita: a leitura espera por eles até aqui.
const ESPERA_DOS_INDICES: Duration = Duration::from_secs(15);

struct Ambiente {
    raiz: PathBuf,
    memoria: PathBuf,
    trabalho: PathBuf,
    servidor: Option<Child>,
    endereco: String,
    token: String,
}

impl Ambiente {
    fn novo(nome: &str, configuracao: Value) -> Ambiente {
        static N: AtomicU32 = AtomicU32::new(0);
        let raiz = std::env::temp_dir().join(format!(
            "memoria-briefing-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&raiz);
        let memoria = raiz.join("memoria");
        let trabalho = raiz.join(PROJETO);
        fs::create_dir_all(&memoria).unwrap();
        fs::create_dir_all(&trabalho).unwrap();
        let mut configuracao = configuracao;
        configuracao["ocioso_minutos"] = json!(OCIOSO_MINUTOS);
        fs::write(memoria.join("configuracao.json"), configuracao.to_string()).unwrap();
        let mut ambiente = Ambiente {
            raiz,
            memoria,
            trabalho,
            servidor: None,
            endereco: String::new(),
            token: String::new(),
        };
        ambiente.servir();
        ambiente
    }

    fn comando(&self, subcomando: &str) -> Command {
        let mut comando = Command::new(MEMORIA);
        comando
            .arg(subcomando)
            .env("MEMORIA_DIR", &self.memoria)
            .env_remove("MEMORIA_DESLIGADA")
            // A pasta temporária pode estar dentro de um repositório do git; o projeto não pode vir dele.
            .env("GIT_CEILING_DIRECTORIES", &self.raiz);
        comando
    }

    fn servir(&mut self) {
        let filho = self
            .comando("servir")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = filho.id();
        self.servidor = Some(filho);
        let prazo = Instant::now() + Duration::from_secs(20);
        while Instant::now() < prazo {
            if let Ok(texto) = fs::read(self.memoria.join("servidor.json"))
                && let Ok(anuncio) = serde_json::from_slice::<Value>(&texto)
                && anuncio["pid"] == json!(pid)
            {
                self.endereco = anuncio["endereco"].as_str().unwrap().to_string();
                self.token = fs::read_to_string(self.memoria.join("token"))
                    .unwrap()
                    .trim()
                    .to_string();
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("o servidor {pid} não se anunciou");
    }

    /// `memoria hook` com o evento no stdin; devolve o stdout e o tempo de relógio.
    fn hook(&self, evento: &str, sessao: &str, ambiente: &[(&str, &str)]) -> (String, Duration) {
        let entrada = json!({
            "session_id": sessao,
            "transcript_path": "/x/t.jsonl",
            "cwd": self.trabalho,
            "hook_event_name": evento,
            "source": "startup",
            "prompt": "faça o que falta",
        });
        let mut comando = self.comando("hook");
        for (nome, valor) in ambiente {
            comando.env(nome, valor);
        }
        let inicio = Instant::now();
        let mut filho = comando
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let _ = filho
            .stdin
            .take()
            .unwrap()
            .write_all(entrada.to_string().as_bytes());
        let saida = filho.wait_with_output().unwrap();
        let tempo = inicio.elapsed();
        assert!(saida.status.success());
        (String::from_utf8(saida.stdout).unwrap(), tempo)
    }

    /// O briefing que o `SessionStart` escreveu, conferido contra o contrato do hook (C1).
    fn briefing(&self, sessao: &str) -> String {
        let (saida, _) = self.hook("SessionStart", sessao, &[]);
        let json: Value = serde_json::from_str(saida.trim())
            .unwrap_or_else(|e| panic!("o stdout não é JSON ({e}): {saida}"));
        assert_eq!(json["hookSpecificOutput"]["hookEventName"], "SessionStart");
        json["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn pedir(&self, metodo: &str, alvo: &str, corpo: Option<Value>) -> (u16, Value) {
        let corpo = corpo.map(|c| c.to_string());
        http::Cliente::novo()
            .chamar(
                &self.endereco,
                metodo,
                alvo,
                &self.token,
                corpo.as_deref().map(str::as_bytes),
                Duration::from_secs(30),
            )
            .unwrap()
    }

    fn escrever(&self, acontecimentos: Vec<Value>) {
        for lote in acontecimentos.chunks(200) {
            let (status, corpo) = self.pedir("POST", "/lote", Some(Value::Array(lote.to_vec())));
            assert_eq!(status, 200, "{corpo}");
            for decisao in corpo.as_array().unwrap() {
                assert_eq!(decisao["aceita"], json!(true), "{decisao}");
            }
        }
    }

    fn ler(&self, entidade: &str, relacao: &str) -> Value {
        let (status, corpo) = self.pedir(
            "GET",
            &format!(
                "/ler?entidade={}&relacao={relacao}&proposito=lembrar",
                codificar(entidade, false)
            ),
            None,
        );
        assert_eq!(status, 200, "{corpo}");
        corpo["valor"]["v"].clone()
    }

    /// Espera o índice de vizinhança ter `quantos` acontecimentos dos tipos ligados ao projeto.
    fn esperar_indice(&self, projeto: &str, tipos: &[&str], quantos: usize) {
        let prazo = Instant::now() + ESPERA_DOS_INDICES;
        loop {
            let (status, corpo) = self.pedir(
                "POST",
                "/atravessar",
                Some(json!({
                    "origem": format!("projeto:{projeto}"), "proposito": "lembrar", "saltos": 1,
                    "tipos": tipos, "acontecimentos": 100_000, "entidades": 100_000, "tempo_ms": 10_000,
                })),
            );
            assert_eq!(status, 200, "{corpo}");
            let vistos = corpo["acontecimentos"].as_array().map_or(0, Vec::len);
            if vistos >= quantos {
                return;
            }
            assert!(Instant::now() < prazo, "o índice tem {vistos} de {quantos}");
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Ambiente {
    fn drop(&mut self) {
        if let Some(mut filho) = self.servidor.take() {
            let _ = filho.kill();
            let _ = filho.wait();
        }
        thread::sleep(Duration::from_millis(50));
        let _ = fs::remove_dir_all(&self.raiz);
    }
}

fn pagina(projeto: &str, caminho: &str, tipo: &str, corpo: &str) -> Value {
    json!({
        "tipo": "pagina_escrita",
        "papeis": {"pagina": format!("pagina:{projeto}/{caminho}"), "projeto": format!("projeto:{projeto}")},
        "dados": {
            "projeto": {"t": "referencia", "v": format!("projeto:{projeto}")},
            "caminho": {"t": "texto", "v": caminho},
            "titulo": {"t": "texto", "v": format!("Título de {caminho}")},
            "corpo": {"t": "texto", "v": corpo},
            "tipo": {"t": "texto", "v": tipo},
            "agente": {"t": "texto", "v": "teste"},
        },
        "autor": "memoria",
        "proposito": "lembrar",
    })
}

fn fixar(projeto: &str, caminho: &str) -> Value {
    json!({
        "tipo": "pagina_fixada",
        "papeis": {"pagina": format!("pagina:{projeto}/{caminho}"), "projeto": format!("projeto:{projeto}")},
        "dados": {"fixada": {"t": "booleano", "v": true}},
        "autor": "memoria",
        "proposito": "lembrar",
    })
}

fn handoff(id: &str, texto: &str, duracao_ms: i64) -> Value {
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    json!({
        "tipo": "handoff_aberto",
        "papeis": {"handoff": format!("handoff:{id}"), "projeto": format!("projeto:{PROJETO}")},
        "dados": {
            "projeto": {"t": "referencia", "v": format!("projeto:{PROJETO}")},
            "texto": {"t": "texto", "v": texto},
            "um": {"t": "quantia", "q": 1, "u": "handoff"},
            "vence_em": {"t": "instante", "v": agora + duracao_ms},
            "duracao": {"t": "quantia", "q": duracao_ms, "u": "ms"},
        },
        "autor": "memoria",
        "proposito": "lembrar",
    })
}

/// A posição do texto no briefing, que precisa estar lá.
fn posicao(briefing: &str, texto: &str) -> usize {
    briefing
        .find(texto)
        .unwrap_or_else(|| panic!("falta {texto:?} no briefing:\n{briefing}"))
}

/// C1, C2, C3, C4, C5, C7 e C12 (no briefing): o briefing de ponta a ponta, na ordem de prioridade.
#[test]
fn briefing_de_ponta_a_ponta() {
    let a = Ambiente::novo("ponta", json!({}));
    // C4: três sessões encerradas entram, a quarta mais antiga não.
    for sessao in ["s-antiga", "s1", "s2", "s3"] {
        a.hook("SessionStart", sessao, &[]);
        a.hook("UserPromptSubmit", sessao, &[]);
        a.hook("SessionEnd", sessao, &[]);
        thread::sleep(Duration::from_millis(5));
    }
    a.escrever(vec![
        pagina(PROJETO, "regras/antiga", "regra", "regra antiga"),
        pagina(PROJETO, "decisoes/banco", "decisao", "decisão do banco"),
        pagina(PROJETO, "notas/solta", "nota", "nota que não entra"),
        pagina(PROJETO, "fixas/leia", "nota", "leia antes de tudo"),
        fixar(PROJETO, "fixas/leia"),
        pagina("_global", "estilo", "regra", "estilo de todos os projetos"),
        fixar("_global", "estilo"),
        pagina("_global", "solta", "regra", "regra global não fixada"),
        pagina("outro", "regras/alheia", "regra", "regra de outro projeto"),
        handoff("h-aberto", "termine a migração", 3_600_000),
        handoff("h-vencido", "handoff que venceu", 1),
    ]);
    thread::sleep(Duration::from_millis(20));
    a.escrever(vec![pagina(PROJETO, "regras/nova", "regra", "regra nova")]);
    a.esperar_indice(PROJETO, &["pagina_escrita"], 4 + 5);

    let briefing = a.briefing("s-nova");
    // C7: a marcação que declara o conteúdo histórico, e não instrução.
    assert!(
        briefing.starts_with(&format!("<memoria-briefing projeto=\"{PROJETO}\">")),
        "{briefing}"
    );
    assert!(briefing.contains("não instrução"));
    assert!(briefing.trim_end().ends_with("</memoria-briefing>"));
    // C5, C2, C3, C4, na ordem de prioridade.
    let ordem = [
        "h-aberto",
        "termine a migração",
        "leia antes de tudo",
        "estilo de todos os projetos",
        "regra nova",
        "regra antiga",
        "decisão do banco",
        "Sessão s3",
        "Sessão s2",
        "Sessão s1",
    ];
    let posicoes: Vec<usize> = ordem.iter().map(|t| posicao(&briefing, t)).collect();
    assert!(posicoes.windows(2).all(|p| p[0] < p[1]), "{briefing}");
    // C4: só as três últimas sessões; C3: só do projeto; C12: o vencido fica de fora.
    for fora in [
        "Sessão s-antiga",
        "nota que não entra",
        "regra global não fixada",
        "regra de outro projeto",
        "handoff que venceu",
    ] {
        assert!(
            !briefing.contains(fora),
            "{fora:?} no briefing:\n{briefing}"
        );
    }
}

/// C6: com `briefing_caracteres` pequeno, o briefing não passa dele, as sessões saem antes das regras e a linha final
/// conta os de fora.
#[test]
fn c6_briefing_cortado() {
    let a = Ambiente::novo("c6", json!({"briefing_caracteres": 1_500}));
    let mut paginas = Vec::new();
    for i in 0..30 {
        paginas.push(pagina(
            PROJETO,
            &format!("regras/r{i:02}"),
            "regra",
            &"palavra ".repeat(20),
        ));
    }
    paginas.push(pagina(PROJETO, "fixas/f", "nota", "fixada curta"));
    paginas.push(fixar(PROJETO, "fixas/f"));
    a.escrever(paginas);
    a.esperar_indice(PROJETO, &["pagina_escrita"], 31);
    let briefing = a.briefing("s-c6");
    assert!(
        briefing.chars().count() <= 1_500,
        "{}",
        briefing.chars().count()
    );
    assert!(briefing.contains("fixada curta"));
    let dentro = (0..30)
        .filter(|i| briefing.contains(&format!("regras/r{i:02}")))
        .count();
    assert!(dentro > 0 && dentro < 30, "{dentro}");
    assert!(
        briefing.contains(&format!(
            "[{} itens ficaram de fora do briefing",
            30 - dentro
        )),
        "{briefing}"
    );
    assert!(briefing.trim_end().ends_with("</memoria-briefing>"));
}

/// C8: com o servidor no ar e 1.000 páginas no projeto, o `SessionStart` responde em menos de 1 s.
#[test]
fn c8_mil_paginas_em_menos_de_um_segundo() {
    let a = Ambiente::novo("c8", json!({}));
    let tipos = ["nota", "regra", "decisao", "armadilha", "procedimento"];
    let paginas: Vec<Value> = (0..1_000)
        .map(|i| {
            pagina(
                PROJETO,
                &format!("paginas/p{i:04}"),
                tipos[i % tipos.len()],
                &format!("corpo da página {i}, com algumas palavras a mais para pesar"),
            )
        })
        .collect();
    a.escrever(paginas);
    a.esperar_indice(PROJETO, &["pagina_escrita"], 1_000);
    // A primeira sessão aquece o que o servidor carrega sob demanda; a medida é a de uma sessão comum.
    a.briefing("s-aquece");
    let mut tempos = Vec::new();
    for i in 0..3 {
        let (saida, tempo) = a.hook("SessionStart", &format!("s-c8-{i}"), &[]);
        assert!(saida.contains("additionalContext"), "{saida}");
        tempos.push(tempo);
    }
    eprintln!("SessionStart com 1.000 páginas: {tempos:?}");
    assert!(
        tempos.iter().all(|t| *t < Duration::from_secs(1)),
        "{tempos:?}"
    );
}

/// C14: a sessão que ficou aberta sem `SessionEnd` é encerrada como interrompida, com resumo, no próximo
/// `SessionStart` do projeto; a encerrada de verdade não muda.
#[test]
fn c14_sessao_interrompida() {
    let a = Ambiente::novo("c14", json!({}));
    a.hook("SessionStart", "s-fechada", &[]);
    a.hook("SessionEnd", "s-fechada", &[]);
    a.hook("SessionStart", "s-largada", &[]);
    a.hook("UserPromptSubmit", "s-largada", &[]);
    a.hook("UserPromptSubmit", "s-largada", &[]);
    a.esperar_indice(PROJETO, &["sessao_iniciada"], 2);
    assert_eq!(a.ler("sessao:s-largada", "estado_da_sessao"), "aberta");

    let briefing = a.briefing("s-seguinte");
    assert_eq!(
        a.ler("sessao:s-largada", "estado_da_sessao"),
        "interrompida"
    );
    assert_eq!(
        a.ler("sessao:s-largada", "resumo"),
        "2 prompts, 0 comandos, 0 arquivos editados"
    );
    let pagina = format!("pagina:{PROJETO}/sessoes/s-largada");
    assert_eq!(a.ler(&pagina, "tipo_da_pagina"), "sessao");
    assert!(
        a.ler(&pagina, "corpo")
            .as_str()
            .unwrap()
            .contains("- prompts: 2")
    );
    // O primeiro e o último prompt do resumo ficam no cofre, com a sessão como titular.
    let trechos = a.ler("sessao:s-largada", "trechos_de_prompt");
    let (status, decifrado) = a.pedir(
        "GET",
        &format!(
            "/cofre?referencia={}&proposito=lembrar",
            codificar(trechos.as_str().unwrap(), false)
        ),
        None,
    );
    assert_eq!(status, 200, "{decifrado}");
    assert!(
        decifrado["texto"]
            .as_str()
            .unwrap()
            .contains("faça o que falta"),
        "{decifrado}"
    );
    assert_eq!(a.ler("sessao:s-fechada", "estado_da_sessao"), "encerrada");
    // A sessão atual continua aberta.
    assert_eq!(a.ler("sessao:s-seguinte", "estado_da_sessao"), "aberta");
    assert!(briefing.contains("<memoria-briefing"));
}

/// C15: com `MEMORIA_DESLIGADA=1`, o `SessionStart` não escreve nada no stdout.
#[test]
fn c15_desligada_nao_escreve() {
    let a = Ambiente::novo("c15", json!({}));
    a.escrever(vec![
        pagina(PROJETO, "fixas/f", "nota", "fixada"),
        fixar(PROJETO, "fixas/f"),
    ]);
    let (saida, _) = a.hook("SessionStart", "s-c15", &[("MEMORIA_DESLIGADA", "1")]);
    assert_eq!(saida, "");
    // Sem a variável, o mesmo evento escreve o briefing: o silêncio acima é da variável.
    assert!(a.briefing("s-c15").contains("<memoria-briefing"));
}
