//! O saneador: troca cada segredo conhecido por `[removido:<tipo>]` antes de um texto capturado ser gravado. Sem
//! expressões regulares: cada padrão é uma varredura por prefixo e formato, legível e sem dependência nova.

const INICIO_DE_PEM: &str = "-----BEGIN ";
const FIM_DE_ROTULO_PEM: &str = "-----";
const ROTULO_DE_CHAVE_PRIVADA: &str = "PRIVATE KEY";

const PREFIXOS_DE_TOKEN: [&str; 7] = [
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "ghp_",
    "AKIA",
    "sk-",
];
/// Um prefixo seguido de menos que isto é palavra comum (`sk-learn`), e não token.
const MINIMO_DEPOIS_DO_PREFIXO: usize = 10;

/// O cabeçalho e a carga de um JWT são JSON em base64url, e `{"` vira sempre `eyJ`.
const INICIO_DE_JWT: &str = "eyJ";

const CHAVES_DE_SEGREDO: [&str; 3] = ["password", "secret", "token"];
const MARCA: &str = "[removido:";

/// Reconhece um segredo começando na posição dada e devolve onde ele termina e o que fica no lugar.
type Achador = fn(&[u8], usize) -> Option<(usize, String)>;

pub fn sanear(texto: &str) -> String {
    let texto = sem_chaves_privadas(texto);
    let texto = trocar(&texto, jwt_em);
    let texto = trocar(&texto, token_em);
    trocar(&texto, valor_de_segredo_em)
}

fn removido(tipo: &str) -> String {
    format!("{MARCA}{tipo}]")
}

/// Um bloco PEM de chave privada, do `BEGIN` ao `END` do mesmo rótulo. Sem o `END`, o bloco vai até o fim do texto:
/// uma chave cortada continua sendo chave.
fn sem_chaves_privadas(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(inicio) = resto.find(INICIO_DE_PEM) {
        let depois_do_inicio = inicio + INICIO_DE_PEM.len();
        let Some(tamanho_do_rotulo) = resto[depois_do_inicio..].find(FIM_DE_ROTULO_PEM) else {
            break;
        };
        let rotulo = &resto[depois_do_inicio..depois_do_inicio + tamanho_do_rotulo];
        if !rotulo.ends_with(ROTULO_DE_CHAVE_PRIVADA) || rotulo.contains('\n') {
            saida.push_str(&resto[..depois_do_inicio]);
            resto = &resto[depois_do_inicio..];
            continue;
        }
        saida.push_str(&resto[..inicio]);
        saida.push_str(&removido("chave_privada"));
        let fim = format!("-----END {rotulo}-----");
        resto = match resto[inicio..].find(&fim) {
            Some(posicao) => &resto[inicio + posicao + fim.len()..],
            None => "",
        };
    }
    saida.push_str(resto);
    saida
}

/// Percorre o texto e, onde `achar` reconhece um segredo começando na posição, troca o trecho pelo que ele devolve.
/// `achar` só reconhece começos ASCII e devolve fins depois de bytes ASCII: os cortes caem sempre entre caracteres.
fn trocar(texto: &str, achar: Achador) -> String {
    let bytes = texto.as_bytes();
    let mut saida = String::with_capacity(texto.len());
    let mut copiado_ate = 0;
    let mut i = 0;
    while i < bytes.len() {
        match achar(bytes, i) {
            Some((fim, substituto)) => {
                saida.push_str(&texto[copiado_ate..i]);
                saida.push_str(&substituto);
                copiado_ate = fim;
                i = fim;
            }
            None => i += 1,
        }
    }
    saida.push_str(&texto[copiado_ate..]);
    saida
}

fn de_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// Um segredo só começa onde uma palavra começa: `risk-` não é `sk-`.
fn comeca_palavra(bytes: &[u8], i: usize) -> bool {
    i == 0 || !de_token(bytes[i - 1])
}

fn fim_da_corrida(bytes: &[u8], desde: usize) -> usize {
    desde + bytes[desde..].iter().take_while(|b| de_token(**b)).count()
}

fn token_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    if !comeca_palavra(bytes, i) {
        return None;
    }
    let prefixo = PREFIXOS_DE_TOKEN
        .iter()
        .find(|p| bytes[i..].starts_with(p.as_bytes()))?;
    let depois = i + prefixo.len();
    let fim = fim_da_corrida(bytes, depois);
    (fim - depois >= MINIMO_DEPOIS_DO_PREFIXO).then(|| (fim, removido("token")))
}

/// Três partes em base64url separadas por ponto; a assinatura pode faltar (`alg: none`).
fn jwt_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    if !comeca_palavra(bytes, i) || !bytes[i..].starts_with(INICIO_DE_JWT.as_bytes()) {
        return None;
    }
    let fim_do_cabecalho = fim_da_corrida(bytes, i);
    let carga = fim_do_cabecalho + 1;
    if bytes.get(fim_do_cabecalho) != Some(&b'.')
        || !bytes[carga..].starts_with(INICIO_DE_JWT.as_bytes())
    {
        return None;
    }
    let fim_da_carga = fim_da_corrida(bytes, carga);
    if bytes.get(fim_da_carga) != Some(&b'.') {
        return None;
    }
    Some((fim_da_corrida(bytes, fim_da_carga + 1), removido("jwt")))
}

/// `password=`, `secret=` e `token=`, em qualquer caixa e também como fim de nome (`client_secret=`): o nome fica, o
/// valor sai. Um valor entre aspas vai até a aspa que fecha; sem aspas, até um espaço ou separador.
fn valor_de_segredo_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
        return None;
    }
    let chave = CHAVES_DE_SEGREDO.iter().find(|c| {
        bytes.len() > i + c.len()
            && bytes[i..i + c.len()].eq_ignore_ascii_case(c.as_bytes())
            && bytes[i + c.len()] == b'='
    })?;
    let mut inicio_do_valor = i + chave.len() + 1;
    let aspa = bytes
        .get(inicio_do_valor)
        .copied()
        .filter(|b| *b == b'"' || *b == b'\'');
    if aspa.is_some() {
        inicio_do_valor += 1;
    }
    let tamanho = bytes[inicio_do_valor..]
        .iter()
        .take_while(|b| match aspa {
            Some(aspa) => **b != aspa,
            None => !b.is_ascii_whitespace() && !b"&;,\"'".contains(b),
        })
        .count();
    let valor = &bytes[inicio_do_valor..inicio_do_valor + tamanho];
    if valor.is_empty() || valor.starts_with(MARCA.as_bytes()) {
        return None;
    }
    let nome = String::from_utf8_lossy(&bytes[i..inicio_do_valor]);
    Some((
        inicio_do_valor + tamanho,
        format!("{nome}{}", removido("segredo")),
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// C5: chave privada PEM, com e sem o fim do bloco.
    #[test]
    fn c5_chave_privada_pem() {
        let texto = "antes\n-----BEGIN RSA PRIVATE KEY-----\nMIIEow\nIBAAK\n-----END RSA PRIVATE KEY-----\ndepois";
        assert_eq!(sanear(texto), "antes\n[removido:chave_privada]\ndepois");
        let cortada = "x -----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1r";
        assert_eq!(sanear(cortada), "x [removido:chave_privada]");
        let publica = "-----BEGIN PUBLIC KEY-----\nMIIB\n-----END PUBLIC KEY-----";
        assert_eq!(sanear(publica), publica);
    }

    fn token_some(token: &str) {
        let texto = format!("use {token} aqui");
        assert_eq!(sanear(&texto), "use [removido:token] aqui", "{token}");
    }

    /// C5: tokens `sk-`.
    #[test]
    fn c5_token_sk() {
        token_some("sk-proj-abcDEF1234567890xyz");
    }

    /// C5: tokens `ghp_`.
    #[test]
    fn c5_token_ghp() {
        token_some("ghp_abcdefghijklmnopqrstuvwxyz0123456789");
    }

    /// C5: tokens `github_pat_`.
    #[test]
    fn c5_token_github_pat() {
        token_some("github_pat_11ABCDEFG0123456789_abcdefghijk");
    }

    /// C5: tokens `xoxb-`.
    #[test]
    fn c5_token_xoxb() {
        token_some("xoxb-123456789012-1234567890123-AbCdEf");
    }

    /// C5: tokens `xoxp-`.
    #[test]
    fn c5_token_xoxp() {
        token_some("xoxp-123456789012-1234567890123-AbCdEf");
    }

    /// C5: chaves de acesso `AKIA`.
    #[test]
    fn c5_token_akia() {
        token_some("AKIAIOSFODNN7EXAMPLE");
    }

    /// C5: tokens `glpat-`.
    #[test]
    fn c5_token_glpat() {
        token_some("glpat-xxxxXXXXxxxxXXXX1234");
    }

    /// C5: o prefixo no meio de uma palavra, ou seguido de pouco, não é token.
    #[test]
    fn c5_palavra_comum_nao_e_token() {
        for texto in [
            "risk-management-plan-2026",
            "sk-learn",
            "task-AKIAxyz",
            "AKIA",
        ] {
            assert_eq!(sanear(texto), texto);
        }
    }

    /// C5: JWTs, com e sem assinatura.
    #[test]
    fn c5_jwt() {
        let jwt =
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            sanear(&format!("Authorization: Bearer {jwt}")),
            "Authorization: Bearer [removido:jwt]"
        );
        assert_eq!(
            sanear("a eyJhbGciOiJub25lIn0.eyJ4IjoxfQ. b"),
            "a [removido:jwt] b"
        );
        assert_eq!(sanear("eyJx.nada"), "eyJx.nada");
    }

    /// C5: o valor depois de `password=`.
    #[test]
    fn c5_password() {
        assert_eq!(
            sanear("psql password=hunter2 host=x"),
            "psql password=[removido:segredo] host=x"
        );
        assert_eq!(
            sanear("DB_PASSWORD=\"com espaco\" ok"),
            "DB_PASSWORD=\"[removido:segredo]\" ok"
        );
    }

    /// C5: o valor depois de `secret=`.
    #[test]
    fn c5_secret() {
        assert_eq!(
            sanear("?client_secret=abc123&x=1"),
            "?client_secret=[removido:segredo]&x=1"
        );
    }

    /// C5: o valor depois de `token=`, e um token já removido não é removido de novo.
    #[test]
    fn c5_token_igual() {
        assert_eq!(sanear("TOKEN=abc;"), "TOKEN=[removido:segredo];");
        assert_eq!(
            sanear("token=ghp_abcdefghijklmnopqrstuvwxyz0123456789"),
            "token=[removido:token]"
        );
        assert_eq!(sanear("mytoken=abc"), "mytoken=abc");
    }

    #[test]
    fn texto_sem_segredo_fica_igual() {
        let texto = "Ação: editar src/main.rs — passe = 3, ver token e password depois.";
        assert_eq!(sanear(texto), texto);
    }
}
