//! A varredura: as páginas que ninguém lê esfriam e saem do caminho. Uma sessão sem acesso há mais de 30 dias e uma
//! nota sem acesso há mais de 90 são arquivadas; regras, decisões, procedimentos, armadilhas e páginas fixadas nunca.
//! Arquivar é um acontecimento (`pagina_arquivada`): nada sai do registro, e `memoria_restaurar` desfaz.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cliente::Pedidos;
use crate::diretorio::NOME_DO_PARTICIPANTE;

pub const SESSAO_DIAS_PADRAO: f64 = 30.0;
pub const NOTA_DIAS_PADRAO: f64 = 90.0;
/// De quanto em quanto tempo o servidor no ar varre de novo.
pub const INTERVALO: Duration = Duration::from_secs(24 * 60 * 60);

pub const TIPO_ARQUIVADA: &str = "pagina_arquivada";
/// O propósito de `pagina_arquivada`: o mesmo do arquivamento que o registro faz sozinho quando `expira` chega, porque
/// a permissão de um tipo tem um propósito só. Todo arquivamento é a chegada de um prazo.
pub const PROPOSITO_DO_ARQUIVAMENTO: &str = "vencimento_de_prazo";
pub const MOTIVO_DESUSO: &str = "desuso";

const MS_POR_DIA: f64 = 86_400_000.0;

/// Quanto tempo sem acesso arquiva uma página de cada tipo que esfria.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limites {
    sessao_ms: i64,
    nota_ms: i64,
}

impl Limites {
    pub fn em_dias(sessao: f64, nota: f64) -> Limites {
        Limites {
            sessao_ms: (sessao * MS_POR_DIA) as i64,
            nota_ms: (nota * MS_POR_DIA) as i64,
        }
    }

    pub fn sessao_em_dias(&self) -> f64 {
        self.sessao_ms as f64 / MS_POR_DIA
    }

    pub fn nota_em_dias(&self) -> f64 {
        self.nota_ms as f64 / MS_POR_DIA
    }

    /// `None` para os tipos que nunca esfriam.
    fn do_tipo(&self, tipo: &str) -> Option<i64> {
        match tipo {
            "sessao" => Some(self.sessao_ms),
            "nota" => Some(self.nota_ms),
            _ => None,
        }
    }
}

/// O que a regra de arquivamento olha numa página.
#[derive(Clone, Debug, PartialEq)]
pub struct Uso {
    pub tipo: String,
    pub fixada: bool,
    pub arquivada: bool,
    /// O instante da última escrita: uma página nova ainda não teve tempo de ser lida.
    pub escrita_em: i64,
    pub acessado_em: Option<i64>,
}

/// Arquiva a página que esfria pelo tipo, não fixada, sem uso (escrita ou leitura) há mais que o limite do tipo.
pub fn deve_arquivar(uso: &Uso, agora: i64, limites: &Limites) -> bool {
    if uso.fixada || uso.arquivada {
        return false;
    }
    let Some(limite) = limites.do_tipo(&uso.tipo) else {
        return false;
    };
    let ultimo_uso = uso
        .acessado_em
        .map_or(uso.escrita_em, |a| a.max(uso.escrita_em));
    agora.saturating_sub(ultimo_uso) > limite
}

/// O acontecimento que arquiva uma página.
pub fn arquivamento(pagina: &str, projeto: &str, motivo: &str) -> Value {
    json!({
        "tipo": TIPO_ARQUIVADA,
        "papeis": {"pagina": pagina, "projeto": projeto},
        "dados": {
            "arquivada": {"t": "booleano", "v": true},
            "motivo": {"t": "texto", "v": motivo},
        },
        "autor": NOME_DO_PARTICIPANTE,
        "proposito": PROPOSITO_DO_ARQUIVAMENTO,
    })
}

/// Arquiva as páginas que esfriaram e devolve as arquivadas. Cada página é lida no decisor, e não no índice: um
/// acesso que o índice ainda não viu não pode deixar a página ser arquivada.
pub fn varrer(
    memoria: &impl Pedidos,
    agora: i64,
    limites: &Limites,
) -> Result<Vec<String>, String> {
    let mut arquivadas = Vec::new();
    for pagina in memoria.entidades("pagina")? {
        let tipo = memoria.ler(&pagina, "tipo_da_pagina")?;
        let Some(tipo) = tipo["v"].as_str() else {
            continue;
        };
        if limites.do_tipo(tipo).is_none() {
            continue;
        }
        let Some(escrita_em) = memoria.por_que(&pagina, "corpo")?["instante"].as_i64() else {
            continue;
        };
        let uso = Uso {
            tipo: tipo.to_string(),
            fixada: memoria.ler(&pagina, "fixada")?["v"].as_bool() == Some(true),
            arquivada: memoria.ler(&pagina, "arquivada")?["v"].as_bool() == Some(true),
            escrita_em,
            acessado_em: memoria.ler(&pagina, "acessado_em")?["v"].as_i64(),
        };
        if !deve_arquivar(&uso, agora, limites) {
            continue;
        }
        let projeto = memoria.ler(&pagina, "projeto")?;
        let Some(projeto) = projeto["v"].as_str() else {
            continue;
        };
        memoria.pedir_json(
            "POST",
            "/escrever",
            Some(&arquivamento(&pagina, projeto, MOTIVO_DESUSO)),
        )?;
        arquivadas.push(pagina);
    }
    Ok(arquivadas)
}

/// Quando o servidor varre: logo ao subir, e depois a cada `INTERVALO`.
pub struct Agenda {
    proxima: Instant,
    intervalo: Duration,
}

impl Agenda {
    pub fn nova(agora: Instant, intervalo: Duration) -> Agenda {
        Agenda {
            proxima: agora,
            intervalo,
        }
    }

    /// Se chegou a hora; se chegou, a próxima fica um intervalo à frente.
    pub fn vencida(&mut self, agora: Instant) -> bool {
        if agora < self.proxima {
            return false;
        }
        self.proxima = agora + self.intervalo;
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const DIA: i64 = 86_400_000;

    fn uso(tipo: &str, escrita_em: i64, acessado_em: Option<i64>) -> Uso {
        Uso {
            tipo: tipo.into(),
            fixada: false,
            arquivada: false,
            escrita_em,
            acessado_em,
        }
    }

    fn padrao() -> Limites {
        Limites::em_dias(SESSAO_DIAS_PADRAO, NOTA_DIAS_PADRAO)
    }

    /// C3: sessão sem acesso há mais de 30 dias e nota há mais de 90 são arquivadas; abaixo disso, não.
    #[test]
    fn c3_sessao_30_e_nota_90_dias() {
        let agora = 1_000 * DIA;
        let limites = padrao();
        assert!(deve_arquivar(
            &uso("sessao", agora - 31 * DIA, None),
            agora,
            &limites
        ));
        assert!(!deve_arquivar(
            &uso("sessao", agora - 29 * DIA, None),
            agora,
            &limites
        ));
        assert!(deve_arquivar(
            &uso("nota", agora - 91 * DIA, None),
            agora,
            &limites
        ));
        assert!(!deve_arquivar(
            &uso("nota", agora - 89 * DIA, None),
            agora,
            &limites
        ));
        assert!(!deve_arquivar(
            &uso("nota", agora - 31 * DIA, None),
            agora,
            &limites
        ));
    }

    /// C3: os dias são configuráveis.
    #[test]
    fn c3_limites_configuraveis() {
        let agora = 1_000 * DIA;
        let limites = Limites::em_dias(2.0, 5.0);
        assert!(deve_arquivar(
            &uso("sessao", agora - 3 * DIA, None),
            agora,
            &limites
        ));
        assert!(deve_arquivar(
            &uso("nota", agora - 6 * DIA, None),
            agora,
            &limites
        ));
        assert!(!deve_arquivar(
            &uso("nota", agora - 4 * DIA, None),
            agora,
            &limites
        ));
        assert_eq!(limites.sessao_em_dias(), 2.0);
        assert_eq!(limites.nota_em_dias(), 5.0);
    }

    /// C4: regra, decisão, procedimento e armadilha nunca; nem página fixada; nem a já arquivada outra vez.
    #[test]
    fn c4_tipos_que_nunca_esfriam_e_fixadas() {
        let agora = 10_000 * DIA;
        let limites = padrao();
        for tipo in ["regra", "decisao", "procedimento", "armadilha"] {
            assert!(
                !deve_arquivar(&uso(tipo, 0, None), agora, &limites),
                "{tipo}"
            );
        }
        for tipo in ["nota", "sessao"] {
            let mut fixada = uso(tipo, 0, None);
            fixada.fixada = true;
            assert!(!deve_arquivar(&fixada, agora, &limites), "{tipo}");
            let mut arquivada = uso(tipo, 0, None);
            arquivada.arquivada = true;
            assert!(!deve_arquivar(&arquivada, agora, &limites), "{tipo}");
        }
    }

    /// C5: nota criada há mais de 90 dias e acessada nos últimos 90 fica.
    #[test]
    fn c5_nota_velha_acessada_fica() {
        let agora = 1_000 * DIA;
        let limites = padrao();
        assert!(!deve_arquivar(
            &uso("nota", agora - 200 * DIA, Some(agora - 10 * DIA)),
            agora,
            &limites
        ));
        assert!(deve_arquivar(
            &uso("nota", agora - 200 * DIA, Some(agora - 100 * DIA)),
            agora,
            &limites
        ));
    }

    /// C12: a varredura vence logo ao subir, e depois só a cada 24 h.
    #[test]
    fn c12_agenda_ao_subir_e_a_cada_24h() {
        let inicio = Instant::now();
        let mut agenda = Agenda::nova(inicio, INTERVALO);
        assert!(agenda.vencida(inicio));
        assert!(!agenda.vencida(inicio + Duration::from_secs(60)));
        assert!(!agenda.vencida(inicio + INTERVALO - Duration::from_secs(1)));
        assert!(agenda.vencida(inicio + INTERVALO));
        assert!(!agenda.vencida(inicio + INTERVALO + Duration::from_secs(1)));
        assert!(agenda.vencida(inicio + INTERVALO * 2));
        assert_eq!(INTERVALO, Duration::from_secs(86_400));
    }

    #[test]
    fn arquivamento_marca_a_pagina() {
        let a = arquivamento("pagina:p/notas/x", "projeto:p", MOTIVO_DESUSO);
        assert_eq!(a["tipo"], TIPO_ARQUIVADA);
        assert_eq!(a["dados"]["arquivada"]["v"], true);
        assert_eq!(a["proposito"], PROPOSITO_DO_ARQUIVAMENTO);
        assert_eq!(a["papeis"]["projeto"], "projeto:p");
    }
}
