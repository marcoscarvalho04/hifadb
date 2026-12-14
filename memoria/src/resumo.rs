//! O resumo de uma sessão, montado sem modelo de linguagem. Cada hook anota em `<dir>/sessoes/<id>/` o pouco que o
//! resumo pede, e o `SessionEnd` o monta dali: ler de volta o conteúdo das observações exigiria abrir o cofre uma vez
//! por arquivo editado, deixando um rastro de leitura para cada um, e não caberia no prazo do hook.
//!
//! Só o primeiro e o último prompt ficam escritos, já saneados e cortados, que é o que a página da sessão mostra. Eles
//! não vão ao corpo da página no registro, que é imutável: vão ao cofre, com a sessão como titular, para que esquecer
//! a sessão os apague junto com as observações (spec 64, C11).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::captura::Agente;
use crate::diretorio::{Diretorio, gravar_privado};

/// Os caracteres de cada prompt que o resumo mostra.
pub const CARACTERES_DO_PROMPT: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResumoDaSessao {
    pub prompts: u64,
    pub comandos: u64,
    /// Na ordem da primeira edição, sem repetir.
    pub arquivos: Vec<String>,
    pub primeiro_prompt: Option<String>,
    pub ultimo_prompt: Option<String>,
}

/// Uma linha de `anotacoes.jsonl`. Acrescentar uma linha por vez deixa dois hooks paralelos da mesma sessão (dois
/// `PostToolUse` de ferramentas em paralelo) anotarem sem que um apague o outro.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Anotacao {
    Prompt,
    Comando,
    Arquivo(String),
}

pub struct Anotacoes {
    pasta: PathBuf,
}

impl Anotacoes {
    pub fn da_sessao(diretorio: &Diretorio, sessao: &str) -> Anotacoes {
        Anotacoes {
            pasta: diretorio.sessoes().join(sessao),
        }
    }

    fn linhas(&self) -> PathBuf {
        self.pasta.join("anotacoes.jsonl")
    }

    fn primeiro(&self) -> PathBuf {
        self.pasta.join("primeiro_prompt")
    }

    fn ultimo(&self) -> PathBuf {
        self.pasta.join("ultimo_prompt")
    }

    fn arquivo_do_agente(&self) -> PathBuf {
        self.pasta.join("agente")
    }

    /// Anotado no `SessionStart`: fechar a sessão como interrompida acontece no hook de outra sessão, que pode ser de
    /// outro agente.
    pub fn agente(&self, agente: Agente) -> io::Result<()> {
        fs::create_dir_all(&self.pasta)?;
        gravar_privado(&self.arquivo_do_agente(), agente.nome().as_bytes())
    }

    /// O agente anotado, ou o Claude Code para as sessões anotadas antes do Codex.
    pub fn agente_da_sessao(&self) -> Agente {
        fs::read_to_string(self.arquivo_do_agente())
            .ok()
            .and_then(|nome| Agente::do_nome(nome.trim()))
            .unwrap_or_default()
    }

    fn acrescentar(&self, anotacao: &Anotacao) -> io::Result<()> {
        fs::create_dir_all(&self.pasta)?;
        let mut linha = serde_json::to_vec(anotacao).map_err(io::Error::other)?;
        linha.push(b'\n');
        // Uma escrita só por linha: em modo de acréscimo, as linhas de processos diferentes não se misturam.
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.linhas())?
            .write_all(&linha)
    }

    pub fn prompt(&self, texto: &str) -> io::Result<()> {
        self.acrescentar(&Anotacao::Prompt)?;
        let cortado = cortar_em_caracteres(texto, CARACTERES_DO_PROMPT);
        if !self.primeiro().exists() {
            gravar_privado(&self.primeiro(), cortado.as_bytes())?;
        }
        gravar_privado(&self.ultimo(), cortado.as_bytes())
    }

    pub fn comando(&self) -> io::Result<()> {
        self.acrescentar(&Anotacao::Comando)
    }

    pub fn arquivo(&self, caminho: &str) -> io::Result<()> {
        self.acrescentar(&Anotacao::Arquivo(caminho.to_string()))
    }

    /// O que foi anotado. Uma linha ilegível (cortada por uma queda) é pulada.
    pub fn resumo(&self) -> ResumoDaSessao {
        let mut resumo = ResumoDaSessao {
            primeiro_prompt: fs::read_to_string(self.primeiro()).ok(),
            ultimo_prompt: fs::read_to_string(self.ultimo()).ok(),
            ..ResumoDaSessao::default()
        };
        let texto = fs::read_to_string(self.linhas()).unwrap_or_default();
        for anotacao in texto
            .lines()
            .filter_map(|l| serde_json::from_str::<Anotacao>(l).ok())
        {
            match anotacao {
                Anotacao::Prompt => resumo.prompts += 1,
                Anotacao::Comando => resumo.comandos += 1,
                Anotacao::Arquivo(caminho) => {
                    if !resumo.arquivos.contains(&caminho) {
                        resumo.arquivos.push(caminho);
                    }
                }
            }
        }
        resumo
    }
}

pub fn cortar_em_caracteres(texto: &str, maximo: usize) -> String {
    match texto.char_indices().nth(maximo) {
        Some((fim, _)) => format!("{}…", &texto[..fim]),
        None => texto.to_string(),
    }
}

pub fn titulo(sessao: &str) -> String {
    format!("Sessão {sessao}")
}

/// Uma linha para a relação `resumo` da sessão.
pub fn linha(resumo: &ResumoDaSessao) -> String {
    format!(
        "{} prompts, {} comandos, {} arquivos editados",
        resumo.prompts,
        resumo.comandos,
        resumo.arquivos.len()
    )
}

/// O corpo da página `sessoes/<id>` no registro, em markdown: as contagens e os arquivos editados, sem os prompts.
pub fn corpo(sessao: &str, resumo: &ResumoDaSessao) -> String {
    let mut corpo = format!(
        "# {}\n\n- prompts: {}\n- comandos: {}\n- arquivos editados: {}\n",
        titulo(sessao),
        resumo.prompts,
        resumo.comandos,
        resumo.arquivos.len()
    );
    for arquivo in &resumo.arquivos {
        corpo.push_str(&format!("  - {arquivo}\n"));
    }
    corpo
}

/// O primeiro e o último prompt, em markdown: o que vai ao cofre e a leitura da página junta ao corpo.
pub fn trechos_de_prompt(resumo: &ResumoDaSessao) -> String {
    let nenhum = "(nenhum)".to_string();
    format!(
        "## Primeiro prompt\n\n{}\n\n## Último prompt\n\n{}\n",
        resumo.primeiro_prompt.as_ref().unwrap_or(&nenhum),
        resumo.ultimo_prompt.as_ref().unwrap_or(&nenhum),
    )
}

/// A página da sessão como a leitura a mostra: o corpo do registro e, enquanto a sessão não foi esquecida, os trechos
/// decifrados do cofre.
pub fn juntar(corpo: &str, trechos: Option<&str>) -> String {
    match trechos {
        Some(trechos) => format!("{}\n\n{}", corpo.trim_end(), trechos),
        None => corpo.to_string(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(nome: &str) -> Diretorio {
        let raiz =
            std::env::temp_dir().join(format!("memoria-resumo-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        Diretorio::new(raiz)
    }

    /// C11: o resumo conta os prompts e os comandos, lista os arquivos sem repetir e guarda o primeiro e o último
    /// prompt cortados em 200 caracteres. Os prompts ficam fora do corpo do registro e a leitura os junta a ele.
    #[test]
    fn c11_resumo_das_anotacoes() {
        let diretorio = pasta("c11");
        let anotacoes = Anotacoes::da_sessao(&diretorio, "s1");
        let longo = "x".repeat(250);
        anotacoes.prompt(&longo).unwrap();
        anotacoes.comando().unwrap();
        anotacoes.arquivo("src/a.rs").unwrap();
        anotacoes.arquivo("src/b.rs").unwrap();
        anotacoes.arquivo("src/a.rs").unwrap();
        anotacoes.comando().unwrap();
        anotacoes.prompt("último").unwrap();
        let resumo = anotacoes.resumo();
        assert_eq!(resumo.prompts, 2);
        assert_eq!(resumo.comandos, 2);
        assert_eq!(resumo.arquivos, ["src/a.rs", "src/b.rs"]);
        assert_eq!(
            resumo.primeiro_prompt.as_deref(),
            Some(format!("{}…", "x".repeat(200)).as_str())
        );
        assert_eq!(resumo.ultimo_prompt.as_deref(), Some("último"));
        let corpo = corpo("s1", &resumo);
        assert!(corpo.contains("- prompts: 2"), "{corpo}");
        assert!(corpo.contains("- comandos: 2"), "{corpo}");
        assert!(corpo.contains("  - src/b.rs"), "{corpo}");
        assert!(!corpo.contains("último"), "{corpo}");
        let trechos = trechos_de_prompt(&resumo);
        assert!(trechos.contains("## Último prompt\n\núltimo"), "{trechos}");
        let pagina = juntar(&corpo, Some(&trechos));
        assert!(pagina.starts_with(corpo.trim_end()), "{pagina}");
        assert!(pagina.ends_with(&trechos), "{pagina}");
        assert_eq!(juntar(&corpo, None), corpo);
        let _ = fs::remove_dir_all(&diretorio.raiz);
    }

    /// Spec 68, C11: o agente anotado no começo da sessão, e o Claude Code quando não há anotação.
    #[test]
    fn spec68_c11_agente_da_sessao() {
        let diretorio = pasta("agente");
        let anotacoes = Anotacoes::da_sessao(&diretorio, "s3");
        assert_eq!(anotacoes.agente_da_sessao(), Agente::ClaudeCode);
        anotacoes.agente(Agente::Codex).unwrap();
        assert_eq!(anotacoes.agente_da_sessao(), Agente::Codex);
        let _ = fs::remove_dir_all(&diretorio.raiz);
    }

    /// C11: sem anotação, um resumo vazio.
    #[test]
    fn c11_sessao_sem_anotacao() {
        let diretorio = pasta("vazia");
        assert_eq!(
            Anotacoes::da_sessao(&diretorio, "s2").resumo(),
            ResumoDaSessao::default()
        );
    }

    #[test]
    fn corte_em_caracteres_e_nao_em_bytes() {
        assert_eq!(cortar_em_caracteres("ação", 2), "aç…");
        assert_eq!(cortar_em_caracteres("ação", 4), "ação");
    }
}
