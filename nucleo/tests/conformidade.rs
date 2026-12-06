//! Executor da suíte de conformidade (conformidade/LEIAME.md) contra o núcleo em Rust.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use nucleo::{Acontecimento, Decisao, Dominio, Ecossistema, Opcoes, Valor};
use serde_json::{Value, json};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("conformidade")
}

/// Diretório temporário próprio, apagado ao sair.
struct Temporario(PathBuf);

impl Temporario {
    fn novo(rotulo: &str) -> Self {
        static CONTADOR: AtomicU32 = AtomicU32::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let caminho =
            std::env::temp_dir().join(format!("nucleo-{}-{rotulo}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).unwrap();
        Temporario(caminho)
    }
}

impl Drop for Temporario {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Começa em 0; cada leitura soma 1; `avancar` soma n.
fn relogio(agora: &Rc<Cell<i64>>) -> nucleo::Relogio {
    let agora = Rc::clone(agora);
    Box::new(move || {
        agora.set(agora.get() + 1);
        agora.get()
    })
}

fn particoes(dado: &Value) -> BTreeMap<String, u32> {
    serde_json::from_value(dado.clone()).unwrap()
}

/// Objetos esperados são subconjunto do obtido; listas, elemento a elemento e com o mesmo tamanho; o resto, igualdade.
fn contem(esperado: &Value, obtido: &Value) -> bool {
    match (esperado, obtido) {
        (Value::Object(e), Value::Object(o)) => e
            .iter()
            .all(|(k, v)| o.get(k).is_some_and(|ov| contem(v, ov))),
        (Value::Array(e), Value::Array(o)) => {
            e.len() == o.len() && e.iter().zip(o).all(|(e, o)| contem(e, o))
        }
        _ => esperado == obtido,
    }
}

fn valor(v: Option<Valor>) -> Value {
    v.map_or(Value::Null, |v| serde_json::to_value(v).unwrap())
}

/// Como o núcleo guarda o registro durante o cenário. O comportamento observável é o mesmo nos dois.
#[derive(Clone, Copy)]
enum Modo {
    Padrao,
    /// Segmentos de 2 entradas, e fotografia antes de cada `reiniciar`.
    SegmentosEFotografia,
}

impl Modo {
    fn opcoes(self) -> Opcoes {
        match self {
            Modo::Padrao => Opcoes::default(),
            Modo::SegmentosEFotografia => Opcoes {
                limite_de_segmento: 2,
                ..Opcoes::default()
            },
        }
    }
}

struct Guardado {
    id: String,
    instante: i64,
    particao: (String, u32),
}

struct Executor {
    nome: String,
    cenario: Value,
    diretorio: PathBuf,
    agora: Rc<Cell<i64>>,
    modo: Modo,
    guardados: HashMap<String, Guardado>,
    eco: Ecossistema,
}

impl Executor {
    fn novo(caminho: &Path, diretorio: &Path, modo: Modo) -> Self {
        let texto = fs::read_to_string(caminho).unwrap();
        let cenario: Value = serde_json::from_str(&texto).unwrap();
        let agora = Rc::new(Cell::new(0));
        let eco = Self::abrir(&cenario, diretorio, &agora, modo);
        Executor {
            nome: caminho.file_name().unwrap().to_string_lossy().into_owned(),
            cenario,
            diretorio: diretorio.into(),
            agora,
            modo,
            guardados: HashMap::new(),
            eco,
        }
    }

    fn abrir(cenario: &Value, diretorio: &Path, agora: &Rc<Cell<i64>>, modo: Modo) -> Ecossistema {
        let dominio = Dominio::carregar(
            &raiz()
                .join("dominios")
                .join(cenario["dominio"].as_str().unwrap()),
        )
        .unwrap();
        Ecossistema::abrir(
            diretorio,
            dominio,
            particoes(&cenario["particoes"]),
            relogio(agora),
            modo.opcoes(),
        )
        .unwrap()
    }

    fn executar(&mut self) {
        let passos = self.cenario["passos"].as_array().unwrap().clone();
        for (indice, passo) in passos.iter().enumerate() {
            let passo = passo.as_object().unwrap();
            let operacoes: Vec<&String> = passo
                .keys()
                .filter(|k| !["espera", "cobre", "guardar", "nota"].contains(&k.as_str()))
                .collect();
            assert_eq!(
                operacoes.len(),
                1,
                "{} passo {indice}: um passo tem exatamente uma operação",
                self.nome
            );
            let operacao = operacoes[0].as_str();
            let obtido = self.operar(operacao, &passo[operacao], passo);
            if let Some(esperado) = passo.get("espera")
                && !contem(esperado, &obtido)
            {
                panic!(
                    "{} passo {indice} ({operacao}): esperado {esperado}, obtido {obtido}",
                    self.nome
                );
            }
        }
    }

    fn operar(
        &mut self,
        operacao: &str,
        dado: &Value,
        passo: &serde_json::Map<String, Value>,
    ) -> Value {
        match operacao {
            "escrever" => {
                let acontecimento: Acontecimento = serde_json::from_value(dado.clone()).unwrap();
                let decisao = self.eco.escrever(&acontecimento).unwrap();
                if let (Some(id), Some(nome)) =
                    (decisao.id(), passo.get("guardar").and_then(Value::as_str))
                {
                    let guardado = self.guardado(&acontecimento, id);
                    self.guardados.insert(nome.into(), guardado);
                }
                self.decisao(&decisao, passo)
            }
            "escrever_lote" => {
                let acontecimentos: Vec<Acontecimento> =
                    serde_json::from_value(dado.clone()).unwrap();
                let decisoes = self.eco.escrever_lote(&acontecimentos).unwrap();
                Value::Array(decisoes.iter().map(|d| self.decisao(d, passo)).collect())
            }
            "simular" => {
                let acontecimento: Acontecimento = serde_json::from_value(dado.clone()).unwrap();
                let decisao = self.eco.simular(&acontecimento);
                self.decisao(&decisao, passo)
            }
            "ler" => valor(
                self.eco
                    .ler(texto(dado, "entidade"), texto(dado, "relacao")),
            ),
            "ler_em" => {
                let instante = match dado.get("antes_de") {
                    Some(nome) => self.guardados[nome.as_str().unwrap()].instante - 1,
                    None => dado["instante"].as_i64().unwrap(),
                };
                valor(
                    self.eco
                        .ler_em(texto(dado, "entidade"), texto(dado, "relacao"), instante)
                        .unwrap(),
                )
            }
            "avancar" => {
                self.agora.set(self.agora.get() + dado.as_i64().unwrap());
                Value::Null
            }
            "processar_prazos" => {
                let decisoes = self.eco.processar_prazos().unwrap();
                json!({"aceitas": decisoes.iter().filter(|d| d.aceita()).count()})
            }
            "reiniciar" => {
                if let Modo::SegmentosEFotografia = self.modo {
                    self.eco.fotografar().unwrap();
                }
                self.eco = Self::abrir(&self.cenario, &self.diretorio, &self.agora, self.modo);
                Value::Null
            }
            "registro" => {
                let particao = match dado.get("entidade") {
                    Some(entidade) => self
                        .eco
                        .particao_de(texto(dado, "fonte"), entidade.as_str().unwrap()),
                    None => self.eco.particao(
                        texto(dado, "fonte"),
                        dado["indice"].as_u64().unwrap() as u32,
                    ),
                };
                json!({"total": particao.total(), "ultima": particao.ultima()})
            }
            "ligacoes" => {
                let guardado = &self.guardados[texto(dado, "de")];
                let (fonte, indice) = &guardado.particao;
                json!(
                    self.eco
                        .particao(fonte, *indice)
                        .ligacoes_de(&guardado.id)
                        .unwrap()
                )
            }
            "carregar_dominio" => {
                match Dominio::carregar(&raiz().join("dominios").join(dado.as_str().unwrap())) {
                    Ok(_) => json!("carregado"),
                    Err(_) => json!("falha"),
                }
            }
            outra => panic!("{}: operação desconhecida {outra}", self.nome),
        }
    }

    fn guardado(&self, acontecimento: &Acontecimento, id: &str) -> Guardado {
        let tipo = &self.eco.dominio.tipos[&acontecimento.tipo];
        let particao = self
            .eco
            .particao_de(&tipo.fonte, &acontecimento.papeis[&tipo.ancora]);
        let entrada = particao.entrada(id).unwrap().unwrap();
        Guardado {
            id: id.into(),
            instante: entrada.instante,
            particao: (particao.fonte.clone(), particao.indice),
        }
    }

    fn decisao(&self, decisao: &Decisao, passo: &serde_json::Map<String, Value>) -> Value {
        let mut obtido = match decisao {
            Decisao::Aceita { id, .. } => json!({"aceita": true, "id": id}),
            Decisao::Recusada(r) => {
                json!({"aceita": false, "regra": r.regra, "versao": r.versao, "detalhes": r.detalhes})
            }
        };
        // `mesmo_id_de: r` vira o nome r quando o id é o do acontecimento guardado como r.
        if let Some(nome) = passo
            .get("espera")
            .and_then(|e| e.get("mesmo_id_de"))
            .and_then(Value::as_str)
        {
            let mesmo = decisao.id() == Some(self.guardados[nome].id.as_str());
            obtido["mesmo_id_de"] = if mesmo { json!(nome) } else { Value::Null };
        }
        obtido
    }
}

fn texto<'a>(dado: &'a Value, campo: &str) -> &'a str {
    dado[campo]
        .as_str()
        .unwrap_or_else(|| panic!("campo {campo} ausente em {dado}"))
}

fn executar_cenario(arquivo: &str, modo: Modo) {
    let temporario = Temporario::novo(arquivo.trim_end_matches(".json"));
    Executor::novo(&raiz().join("cenarios").join(arquivo), &temporario.0, modo).executar();
}

fn copiar(origem: &Path, destino: &Path) {
    fs::create_dir_all(destino).unwrap();
    for item in fs::read_dir(origem).unwrap() {
        let item = item.unwrap();
        let alvo = destino.join(item.file_name());
        if item.path().is_dir() {
            copiar(&item.path(), &alvo);
        } else {
            fs::copy(item.path(), alvo).unwrap();
        }
    }
}

/// Spec 07, C4: o núcleo Rust lê um registro gravado pelo Python com os valores que o Python lê.
fn ler_registro_de_referencia(diretorio: &str) {
    let origem = raiz().join("registros").join(diretorio);
    let esperado: Value =
        serde_json::from_str(&fs::read_to_string(origem.join("esperado.json")).unwrap()).unwrap();
    let temporario = Temporario::novo(diretorio);
    copiar(&origem.join("dados"), &temporario.0);
    let dominio = Dominio::carregar(
        &raiz()
            .join("dominios")
            .join(esperado["dominio"].as_str().unwrap()),
    )
    .unwrap();
    let agora = Rc::new(Cell::new(0));
    let eco = Ecossistema::abrir(
        &temporario.0,
        dominio,
        particoes(&esperado["particoes"]),
        relogio(&agora),
        Opcoes::default(),
    )
    .unwrap();
    for leitura in esperado["leituras"].as_array().unwrap() {
        let obtido = valor(eco.ler(texto(leitura, "entidade"), texto(leitura, "relacao")));
        assert_eq!(obtido, leitura["valor"], "{diretorio}: {leitura}");
    }
}

/// Spec 07, C3: uma divergência nomeia cenário, passo, esperado e obtido.
#[test]
fn divergencia_nomeia_cenario_passo_esperado_e_obtido() {
    // O mesmo cenário divergente que o executor Python usa no seu próprio teste.
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/cenario-divergente.json");
    let temporario = Temporario::novo("divergente");
    let resultado = std::panic::catch_unwind(|| {
        Executor::novo(&fixture, &temporario.0, Modo::Padrao).executar()
    });
    let erro = resultado.expect_err("o cenário divergente deveria falhar");
    let mensagem = erro.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(mensagem.contains("cenario-divergente.json"), "{mensagem}");
    assert!(mensagem.contains("passo 1"), "{mensagem}");
    assert!(
        mensagem.contains(r#"esperado {"t":"quantia","q":1,"u":"BRL"}"#),
        "{mensagem}"
    );
    assert!(
        mensagem.contains(r#"obtido {"t":"quantia","q":500000,"u":"BRL"}"#),
        "{mensagem}"
    );
}

include!(concat!(env!("OUT_DIR"), "/casos.rs"));
