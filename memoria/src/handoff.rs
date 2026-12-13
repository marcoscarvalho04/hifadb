//! Os handoffs: o trabalho que uma sessão deixa para a próxima retomar. Quem garante que um handoff é aceito uma vez só
//! é o núcleo: abrir soma 1 a `aberto`, aceitar e vencer subtraem 1, e a invariante `aberto >= 0` recusa o segundo
//! fechamento. Nada aqui confere isso antes de pedir.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::cliente::Pedidos;
use crate::diretorio::{NOME_DO_PARTICIPANTE, PROPOSITO};
use crate::projeto;
use crate::saneador::sanear;

pub const PRAZO_PADRAO_SEGUNDOS: u64 = 7 * 24 * 60 * 60;

pub const TIPO_ABERTO: &str = "handoff_aberto";
pub const TIPO_ACEITO: &str = "handoff_aceito";
pub const TIPO_VENCIDO: &str = "handoff_vencido";
/// Os acontecimentos de que a lista dos abertos precisa, para a travessia a partir do projeto.
pub const TIPOS: [&str; 3] = [TIPO_ABERTO, TIPO_ACEITO, TIPO_VENCIDO];

/// Bytes aleatórios no id, depois do instante: dois handoffs abertos no mesmo milissegundo não colidem.
const BYTES_ALEATORIOS_DO_ID: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Handoff {
    pub id: String,
    pub texto: String,
    /// Milissegundos desde 1970.
    pub vence_em: i64,
}

pub fn entidade(id: &str) -> String {
    format!("handoff:{id}")
}

pub fn novo_id(agora: i64) -> String {
    let aleatorio: String = cofre::bytes_aleatorios::<BYTES_ALEATORIOS_DO_ID>()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{agora:x}-{aleatorio}")
}

fn um() -> Value {
    json!({"t": "quantia", "q": 1, "u": "handoff"})
}

/// O acontecimento que abre o handoff. O texto passa pelo saneador, como o de uma página: a próxima sessão o lê.
pub fn abertura(projeto: &str, id: &str, texto: &str, agora: i64, duracao_ms: i64) -> Value {
    json!({
        "tipo": TIPO_ABERTO,
        "papeis": {"handoff": entidade(id), "projeto": projeto::entidade(projeto)},
        "dados": {
            "projeto": {"t": "referencia", "v": projeto::entidade(projeto)},
            "texto": {"t": "texto", "v": sanear(texto)},
            "um": um(),
            "vence_em": {"t": "instante", "v": agora + duracao_ms},
            "duracao": {"t": "quantia", "q": duracao_ms, "u": "ms"},
        },
        "autor": NOME_DO_PARTICIPANTE,
        "proposito": PROPOSITO,
        "chave": format!("{id}/{TIPO_ABERTO}"),
    })
}

/// Abre um handoff e devolve o id.
pub fn abrir(
    memoria: &impl Pedidos,
    projeto: &str,
    texto: &str,
    agora: i64,
    duracao_ms: i64,
) -> Result<Handoff, String> {
    let id = novo_id(agora);
    memoria.pedir_json(
        "POST",
        "/escrever",
        Some(&abertura(projeto, &id, texto, agora, duracao_ms)),
    )?;
    Ok(Handoff {
        id,
        texto: sanear(texto),
        vence_em: agora + duracao_ms,
    })
}

/// Fecha o handoff e devolve o texto dele. Sem chave de idempotência: a segunda aceitação precisa chegar ao decisor
/// para ser recusada, e não voltar como a primeira.
pub fn aceitar(
    memoria: &impl Pedidos,
    id: &str,
    sessao: Option<&str>,
    agora: i64,
) -> Result<Handoff, String> {
    let handoff = entidade(id);
    let Some(projeto) = texto_de(&memoria.ler(&handoff, "projeto")?) else {
        return Err(format!("não há handoff {id}"));
    };
    let vence_em = instante_de(&memoria.ler(&handoff, "prazo")?).unwrap_or(i64::MAX);
    if vence_em <= agora {
        return Err(format!("o handoff {id} venceu e não pode mais ser aceito"));
    }
    let mut dados = json!({"um": um()});
    if let Some(sessao) = sessao {
        dados["sessao"] = json!({"t": "referencia", "v": format!("sessao:{sessao}")});
    }
    let aceitacao = json!({
        "tipo": TIPO_ACEITO,
        "papeis": {"handoff": handoff, "projeto": projeto},
        "dados": dados,
        "autor": NOME_DO_PARTICIPANTE,
        "proposito": PROPOSITO,
    });
    memoria
        .pedir_json("POST", "/escrever", Some(&aceitacao))
        .map_err(|motivo| format!("o handoff {id} não está aberto: {motivo}"))?;
    let texto = texto_de(&memoria.ler(&handoff, "texto_do_handoff")?).unwrap_or_default();
    Ok(Handoff {
        id: id.to_string(),
        texto,
        vence_em,
    })
}

/// Os handoffs abertos do projeto, dos que vencem antes aos que vencem depois.
pub fn abertos(memoria: &impl Pedidos, projeto: &str, agora: i64) -> Result<Vec<Handoff>, String> {
    let entradas = memoria.atravessar(&[projeto::entidade(projeto)], &TIPOS, 1)?;
    confirmar(memoria, candidatos(&entradas, projeto, agora))
}

/// Os handoffs abertos do projeto pelas entradas da travessia: abertos, sem aceitação nem vencimento aceitos, e com o
/// prazo à frente. O prazo é conferido aqui também porque o vencimento é escrito pelo decisor entre uma volta e
/// outra, e um handoff vencido não pode aparecer nesse intervalo.
pub fn candidatos(entradas: &[Value], projeto: &str, agora: i64) -> Vec<Handoff> {
    let do_projeto = projeto::entidade(projeto);
    let mut fechados = BTreeSet::new();
    let mut abertos: BTreeMap<String, Handoff> = BTreeMap::new();
    for entrada in entradas {
        let (Some(handoff), Some(tipo)) = (
            entrada["papeis"]["handoff"].as_str(),
            entrada["tipo"].as_str(),
        ) else {
            continue;
        };
        if entrada["papeis"]["projeto"] != do_projeto.as_str() {
            continue;
        }
        let Some(id) = handoff.strip_prefix("handoff:") else {
            continue;
        };
        match tipo {
            TIPO_ABERTO => {
                let dados = &entrada["dados"];
                abertos.insert(
                    id.to_string(),
                    Handoff {
                        id: id.to_string(),
                        texto: texto_de(&dados["texto"]).unwrap_or_default(),
                        vence_em: instante_de(&dados["vence_em"]).unwrap_or(i64::MAX),
                    },
                );
            }
            TIPO_ACEITO | TIPO_VENCIDO => {
                fechados.insert(id.to_string());
            }
            _ => {}
        }
    }
    let mut lista: Vec<Handoff> = abertos
        .into_values()
        .filter(|h| !fechados.contains(&h.id) && h.vence_em > agora)
        .collect();
    lista.sort_by(|a, b| (a.vence_em, &a.id).cmp(&(b.vence_em, &b.id)));
    lista
}

/// Confere cada candidato no decisor: o índice da travessia pode não ter chegado à aceitação mais recente.
pub fn confirmar(memoria: &impl Pedidos, candidatos: Vec<Handoff>) -> Result<Vec<Handoff>, String> {
    let mut abertos = Vec::new();
    for handoff in candidatos {
        if memoria.ler(&entidade(&handoff.id), "aberto")?["q"].as_i64() == Some(1) {
            abertos.push(handoff);
        }
    }
    Ok(abertos)
}

fn texto_de(valor: &Value) -> Option<String> {
    valor["v"].as_str().map(str::to_string)
}

fn instante_de(valor: &Value) -> Option<i64> {
    valor["v"].as_i64()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn aberto(id: &str, projeto: &str, vence_em: i64) -> Value {
        json!({
            "tipo": TIPO_ABERTO,
            "papeis": {"handoff": entidade(id), "projeto": projeto::entidade(projeto)},
            "dados": {"texto": {"t": "texto", "v": format!("texto {id}")}, "vence_em": {"t": "instante", "v": vence_em}},
        })
    }

    fn fechado(tipo: &str, id: &str) -> Value {
        json!({"tipo": tipo, "papeis": {"handoff": entidade(id), "projeto": "projeto:p"}})
    }

    /// C12 e C13: ficam os abertos do projeto, sem os aceitos, os vencidos e os de prazo passado, do que vence
    /// antes ao que vence depois.
    #[test]
    fn c12_c13_candidatos() {
        let entradas = [
            aberto("a", "p", 300),
            aberto("b", "p", 200),
            aberto("aceito", "p", 900),
            fechado(TIPO_ACEITO, "aceito"),
            aberto("vencido", "p", 900),
            fechado(TIPO_VENCIDO, "vencido"),
            aberto("passado", "p", 100),
            aberto("outro", "q", 900),
        ];
        let lista = candidatos(&entradas, "p", 150);
        let ids: Vec<&str> = lista.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(lista[0].texto, "texto b");
        assert_eq!(lista[0].vence_em, 200);
    }

    /// C9: a abertura soma 1 a `aberto`, leva o prazo como instante e como duração, e sai saneada.
    #[test]
    fn c9_abertura() {
        let acontecimento = abertura("p", "x1", "segue token=abc", 1_000, 7_000);
        let dados = &acontecimento["dados"];
        assert_eq!(dados["um"], json!({"t": "quantia", "q": 1, "u": "handoff"}));
        assert_eq!(dados["vence_em"]["v"], 8_000);
        assert_eq!(dados["duracao"]["q"], 7_000);
        assert_eq!(dados["texto"]["v"], "segue token=[removido:segredo]");
        assert_eq!(acontecimento["papeis"]["handoff"], "handoff:x1");
    }

    #[test]
    fn ids_diferentes_no_mesmo_instante() {
        assert_ne!(novo_id(5), novo_id(5));
        assert!(novo_id(255).starts_with("ff-"));
    }
}
