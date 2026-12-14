//! O saneador: troca cada segredo conhecido por `[removido:<tipo>]` antes de um texto capturado ser gravado. Sem
//! expressões regulares: cada padrão é uma varredura por prefixo e formato, legível e sem dependência nova.
//!
//! O que ele reconhece (specs 62 e 69): chave privada PEM, JWT, senha dentro de URI, `Authorization`, o valor depois
//! de uma chave de segredo (em JSON, em YAML e com `=`), tokens por prefixo, CNPJ, CPF e número de cartão. O registro
//! é imutável e o corpo das páginas fica sem cifra: o que passar por aqui não tem como ser tirado depois.

use std::collections::BTreeMap;

const INICIO_DE_PEM: &str = "-----BEGIN ";
const FIM_DE_ROTULO_PEM: &str = "-----";
const ROTULO_DE_CHAVE_PRIVADA: &str = "PRIVATE KEY";

/// Os caracteres que o corpo de um token aceita depois do prefixo.
#[derive(Clone, Copy)]
enum Corpo {
    /// Letras, dígitos, `_` e `-`.
    Livre,
    /// Como `Livre`, e também `.` no meio (`ya29.` e `SG.`).
    ComPonto,
    /// Só letras e dígitos: `npm_config_registry` é variável de ambiente, e não token.
    Alfanumerico,
    /// Só maiúsculas e dígitos, como o ID de chave da AWS: `ASIA-PACIFIC-REGION` não é chave.
    Maiusculas,
}

/// Cada prefixo de token e o corpo que ele aceita.
const PREFIXOS_DE_TOKEN: [(&str, Corpo); 24] = [
    ("github_pat_", Corpo::Livre),
    ("glpat-", Corpo::Livre),
    ("xoxb-", Corpo::Livre),
    ("xoxp-", Corpo::Livre),
    ("xoxa-", Corpo::Livre),
    ("xoxs-", Corpo::Livre),
    ("xapp-", Corpo::Livre),
    ("ghp_", Corpo::Livre),
    ("ghs_", Corpo::Livre),
    ("gho_", Corpo::Livre),
    ("ghu_", Corpo::Livre),
    ("ghr_", Corpo::Livre),
    ("sk_live_", Corpo::Livre),
    ("rk_live_", Corpo::Livre),
    ("sk-", Corpo::Livre),
    ("npm_", Corpo::Alfanumerico),
    ("pypi-", Corpo::Livre),
    ("AKIA", Corpo::Livre),
    ("ASIA", Corpo::Maiusculas),
    ("AIza", Corpo::Livre),
    ("ATATT", Corpo::Livre),
    ("ATBB", Corpo::Livre),
    ("ya29.", Corpo::ComPonto),
    ("SG.", Corpo::ComPonto),
];
/// Um prefixo seguido de menos que isto é palavra comum (`sk-learn`), e não token.
const MINIMO_DEPOIS_DO_PREFIXO: usize = 10;

/// O cabeçalho e a carga de um JWT são JSON em base64url, e `{"` vira sempre `eyJ`.
const INICIO_DE_JWT: &str = "eyJ";

/// Os nomes de chave cujo valor é segredo. Casam como fim de nome: `DB_PASSWORD`, `client_secret` e `ClientSecret`
/// valem; `mytoken` e `tokenizer` não.
const NOMES_DE_SEGREDO: [&str; 18] = [
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "accesskey",
    "access_key",
    "access-key",
    "accesstoken",
    "access_token",
    "access-token",
    "privatekey",
    "private_key",
    "private-key",
    "credential",
];
/// O menor valor sem aspas que um `chave: valor` (YAML) remove: abaixo disso é prosa (`token: o valor muda`).
const MINIMO_DO_VALOR_EM_YAML: usize = 6;
/// Quanto de uma URI, depois de `://`, é olhado atrás de uma senha.
const LIMITE_DA_AUTORIDADE: usize = 2048;
/// O mais que se anda para trás atrás do nome de uma chave.
const LIMITE_DO_NOME_DA_CHAVE: usize = 128;
const MINIMO_DO_VALOR_DE_AUTORIZACAO: usize = 8;
const ESQUEMAS_DE_AUTORIZACAO: [&str; 3] = ["bearer", "basic", "token"];
const MARCA: &str = "[removido:";
/// Quantas vezes a sequência de achadores se repete, no máximo, até o texto parar de mudar.
const RODADAS_NO_MAXIMO: usize = 8;

/// Reconhece um segredo começando na posição dada e devolve onde ele termina e o que fica no lugar.
type Achador = fn(&[u8], usize) -> Option<(usize, String)>;

/// Quantos trechos o saneador trocou, por tipo (`cartao`, `cpf`, `token`…). Só conta o que ele trocou agora: uma marca
/// que já estava no texto não entra.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Contagem(BTreeMap<String, usize>);

impl Contagem {
    pub fn total(&self) -> usize {
        self.0.values().sum()
    }

    pub fn somar(&mut self, outra: &Contagem) {
        for (tipo, quantos) in &outra.0 {
            *self.0.entry(tipo.clone()).or_default() += quantos;
        }
    }

    /// `2 trechos removidos (cartao: 1, cpf: 1)`, ou nada quando o saneador não trocou coisa alguma.
    pub fn descricao(&self) -> Option<String> {
        let total = self.total();
        if total == 0 {
            return None;
        }
        let tipos: Vec<String> = self.0.iter().map(|(t, n)| format!("{t}: {n}")).collect();
        let trechos = if total == 1 {
            "trecho removido"
        } else {
            "trechos removidos"
        };
        Some(format!("{total} {trechos} ({})", tipos.join(", ")))
    }

    /// Conta o tipo da última marca que o substituto traz (`valor[removido:segredo]` é `segredo`).
    fn contar(&mut self, substituto: &str) {
        let Some(inicio) = substituto.rfind(MARCA) else {
            return;
        };
        let depois = &substituto[inicio + MARCA.len()..];
        if let Some(fim) = depois.find(']') {
            *self.0.entry(depois[..fim].to_string()).or_default() += 1;
        }
    }
}

pub fn sanear(texto: &str) -> String {
    sanear_com_contagem(texto).0
}

/// O texto saneado e quantos trechos de cada tipo foram trocados. Os achadores rodam nesta ordem, e cada um só vê o
/// que o anterior deixou: um número de 14 dígitos que passa como CNPJ nunca é testado como cartão. Trocar um trecho
/// pode mudar o que um achador anterior enxerga (um `/` que sai deixa a autoridade de uma URI mais longa), então a
/// sequência se repete até o texto parar de mudar: é isso que faz `sanear(sanear(x)) == sanear(x)`.
pub fn sanear_com_contagem(texto: &str) -> (String, Contagem) {
    let mut contagem = Contagem::default();
    let mut atual = texto.to_string();
    for _ in 0..RODADAS_NO_MAXIMO {
        let proximo = uma_rodada(&atual, &mut contagem);
        if proximo == atual {
            break;
        }
        atual = proximo;
    }
    (atual, contagem)
}

fn uma_rodada(texto: &str, contagem: &mut Contagem) -> String {
    let texto = sem_chaves_privadas(texto, contagem);
    let texto = trocar(&texto, jwt_em, contagem);
    let texto = trocar(&texto, senha_de_uri_em, contagem);
    let texto = trocar(&texto, autorizacao_em, contagem);
    let texto = trocar(&texto, valor_de_chave_entre_aspas_em, contagem);
    let texto = trocar(&texto, token_em, contagem);
    let texto = trocar(&texto, valor_de_chave_em, contagem);
    trocar(&texto, documento_em, contagem)
}

fn removido(tipo: &str) -> String {
    format!("{MARCA}{tipo}]")
}

/// Um bloco PEM de chave privada, do `BEGIN` ao `END` do mesmo rótulo. Sem o `END`, o bloco vai até o fim do texto:
/// uma chave cortada continua sendo chave.
fn sem_chaves_privadas(texto: &str, contagem: &mut Contagem) -> String {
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
        let marca = removido("chave_privada");
        contagem.contar(&marca);
        saida.push_str(&marca);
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
fn trocar(texto: &str, achar: Achador, contagem: &mut Contagem) -> String {
    let bytes = texto.as_bytes();
    let mut saida = String::with_capacity(texto.len());
    let mut copiado_ate = 0;
    let mut i = 0;
    while i < bytes.len() {
        match achar(bytes, i) {
            Some((fim, substituto)) => {
                saida.push_str(&texto[copiado_ate..i]);
                contagem.contar(&substituto);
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
    let (prefixo, corpo) = PREFIXOS_DE_TOKEN
        .iter()
        .find(|(p, _)| bytes[i..].starts_with(p.as_bytes()))?;
    let aceita = |b: u8| match corpo {
        Corpo::Livre => de_token(b),
        Corpo::ComPonto => de_token(b) || b == b'.',
        Corpo::Alfanumerico => b.is_ascii_alphanumeric(),
        Corpo::Maiusculas => b.is_ascii_uppercase() || b.is_ascii_digit(),
    };
    let depois = i + prefixo.len();
    let mut fim = depois + bytes[depois..].iter().take_while(|b| aceita(**b)).count();
    // O ponto que fecha a frase não é do token.
    while matches!(corpo, Corpo::ComPonto) && fim > depois && bytes[fim - 1] == b'.' {
        fim -= 1;
    }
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

/// `esquema://usuario:senha@host`: só a senha sai; o esquema, o usuário e o host ficam, que é o que serve a quem lê a
/// memória. O achador começa no `://` e devolve o substituto a partir dele. A autoridade vai até o primeiro `/`, `?`,
/// `#`, espaço ou aspa, e a senha é o que fica entre o primeiro `:` depois do usuário e o último `@`.
fn senha_de_uri_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    if i == 0 || !bytes[i..].starts_with(b"://") {
        return None;
    }
    let esquema = bytes[i - 1];
    if !(esquema.is_ascii_alphanumeric() || b"+-.".contains(&esquema)) {
        return None;
    }
    let inicio = i + 3;
    let limite = (inicio + LIMITE_DA_AUTORIDADE).min(bytes.len());
    let tamanho = bytes[inicio..limite]
        .iter()
        .take_while(|b| !b"/?#\"'".contains(b) && !b.is_ascii_whitespace())
        .count();
    let autoridade = &bytes[inicio..inicio + tamanho];
    let arroba = autoridade.iter().rposition(|b| *b == b'@')?;
    let credencial = &autoridade[..arroba];
    let dois_pontos = primeiro_dois_pontos_fora_de_marca(credencial)?;
    let senha = &credencial[dois_pontos + 1..];
    if senha.is_empty() || senha.starts_with(MARCA.as_bytes()) {
        return None;
    }
    let usuario = String::from_utf8_lossy(&credencial[..dois_pontos]);
    Some((
        inicio + credencial.len(),
        format!("://{usuario}:{}", removido("senha_uri")),
    ))
}

/// O primeiro `:` que não é de uma marca `[removido:…]`: uma marca posta por outro achador não separa usuário de senha.
fn primeiro_dois_pontos_fora_de_marca(bytes: &[u8]) -> Option<usize> {
    let mut k = 0;
    while k < bytes.len() {
        if bytes[k..].starts_with(MARCA.as_bytes()) {
            k += bytes[k..]
                .iter()
                .position(|b| *b == b']')
                .map_or(bytes.len() - k, |f| f + 1);
        } else if bytes[k] == b':' {
            return Some(k);
        } else {
            k += 1;
        }
    }
    None
}

/// `Authorization: Bearer|Basic|Token <valor>`, em qualquer caixa e também como `"Authorization": "Bearer …"`: o
/// valor sai, seja ou não um JWT. O nome, o separador e o esquema ficam.
fn autorizacao_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    const NOME: &[u8] = b"authorization";
    if !comeca_palavra(bytes, i)
        || bytes.len() < i + NOME.len()
        || !bytes[i..i + NOME.len()].eq_ignore_ascii_case(NOME)
    {
        return None;
    }
    let pular = |de: usize, aceita: &dyn Fn(u8) -> bool| {
        de + bytes[de..].iter().take_while(|b| aceita(**b)).count()
    };
    let espaco = |b: u8| b == b' ' || b == b'\t';
    let aspa = |b: u8| b == b'"' || b == b'\'';
    let mut j = pular(i + NOME.len(), &aspa);
    j = pular(j, &espaco);
    if !matches!(bytes.get(j), Some(b':' | b'=')) {
        return None;
    }
    j = pular(j + 1, &espaco);
    j = pular(j, &aspa);
    let esquema = ESQUEMAS_DE_AUTORIZACAO.iter().find(|e| {
        bytes.len() > j + e.len()
            && bytes[j..j + e.len()].eq_ignore_ascii_case(e.as_bytes())
            && espaco(bytes[j + e.len()])
    })?;
    let inicio_do_valor = pular(j + esquema.len(), &espaco);
    let tamanho = bytes[inicio_do_valor..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(b))
        .count();
    if tamanho < MINIMO_DO_VALOR_DE_AUTORIZACAO {
        return None;
    }
    // Do começo do nome ao começo do valor só passamos por bytes ASCII.
    let ate_o_valor = String::from_utf8_lossy(&bytes[i..inicio_do_valor]);
    Some((
        inicio_do_valor + tamanho,
        format!("{ate_o_valor}{}", removido("autorizacao")),
    ))
}

fn de_chave(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

/// A chave termina num nome de segredo, e o nome começa onde uma palavra começa: depois de um separador, no começo
/// da chave ou numa maiúscula que segue minúscula ou dígito (`ClientSecret`). `mytoken` não casa.
fn chave_de_segredo(chave: &[u8]) -> bool {
    NOMES_DE_SEGREDO.iter().any(|nome| {
        let nome = nome.as_bytes();
        let Some(inicio) = chave.len().checked_sub(nome.len()) else {
            return false;
        };
        chave[inicio..].eq_ignore_ascii_case(nome)
            && (inicio == 0
                || !chave[inicio - 1].is_ascii_alphanumeric()
                || (chave[inicio].is_ascii_uppercase()
                    && (chave[inicio - 1].is_ascii_lowercase()
                        || chave[inicio - 1].is_ascii_digit())))
    })
}

/// O mais longo que um valor pode ser e ainda ser só o lugar de um segredo (`<senha>`, `%DB_PASS%`, `******`).
const MAIOR_MARCADOR: usize = 256;

/// Um valor que começa como variável, objeto, lista ou marca já posta. Decidido só pelo começo, antes de varrer o
/// valor: um texto com milhares de `password=${` seguidos não pode custar uma varredura inteira por ocorrência.
fn comeca_como_marcador(valor: &[u8]) -> bool {
    valor.starts_with(MARCA.as_bytes())
        || valor.starts_with(b"${")
        || valor.starts_with(b"{")
        || valor.starts_with(b"[")
}

/// Um valor que é só o lugar de um segredo: variável (`$X`, `%X%`), modelo (`<x>`), asteriscos, `xxx` e as palavras
/// de quem ainda não pôs valor. Valor longo nunca é só isso, e o limite mantém o custo por ocorrência fixo.
fn e_marcador(valor: &[u8]) -> bool {
    let sem_nome = |resto: &[u8]| {
        resto
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
    };
    comeca_como_marcador(valor)
        || (valor.len() <= MAIOR_MARCADOR
            && ((valor.starts_with(b"$") && sem_nome(&valor[1..]))
                || (valor.starts_with(b"%") && valor.ends_with(b"%"))
                || (valor.starts_with(b"<") && valor.ends_with(b">"))
                || valor.iter().all(|b| *b == b'*')
                || (valor.len() >= 3 && valor.iter().all(|b| b.eq_ignore_ascii_case(&b'x')))
                || ["changeme"]
                    .iter()
                    .any(|palavra| valor.eq_ignore_ascii_case(palavra.as_bytes()))))
}

/// O valor depois de uma chave de segredo, com `=` (`Password=x`, `DB_PWD=x`) ou com `:` (`"token": "x"`,
/// `password: x`): o nome fica, o valor sai. Um valor entre aspas vai até a aspa que fecha. Sem aspas, com `=` vai até
/// um espaço ou separador, e com `:` precisa ter 6 caracteres ou mais, para `token: o valor muda` ficar como está.
/// Com `so_chave_entre_aspas`, só o JSON (`"chave": valor`) entra.
fn valor_depois_da_chave(
    bytes: &[u8],
    i: usize,
    so_chave_entre_aspas: bool,
) -> Option<(usize, String)> {
    let separador = bytes[i];
    if separador != b'=' && separador != b':' {
        return None;
    }
    if separador == b':' && bytes.get(i + 1) == Some(&b'/') {
        return None;
    }
    let mut fim_da_chave = i;
    if separador == b':' {
        while fim_da_chave > 0 && matches!(bytes[fim_da_chave - 1], b' ' | b'\t') {
            fim_da_chave -= 1;
        }
    }
    let entre_aspas = fim_da_chave > 0 && matches!(bytes[fim_da_chave - 1], b'"' | b'\'');
    if entre_aspas {
        fim_da_chave -= 1;
    }
    if so_chave_entre_aspas && !entre_aspas {
        return None;
    }
    let mut inicio_da_chave = fim_da_chave;
    while inicio_da_chave > 0
        && fim_da_chave - inicio_da_chave < LIMITE_DO_NOME_DA_CHAVE
        && de_chave(bytes[inicio_da_chave - 1])
    {
        inicio_da_chave -= 1;
    }
    if !chave_de_segredo(&bytes[inicio_da_chave..fim_da_chave]) {
        return None;
    }
    let mut inicio_do_valor = i + 1;
    if separador == b':' {
        while matches!(bytes.get(inicio_do_valor), Some(b' ' | b'\t')) {
            inicio_do_valor += 1;
        }
    }
    let aspa = bytes
        .get(inicio_do_valor)
        .copied()
        .filter(|b| *b == b'"' || *b == b'\'');
    if aspa.is_some() {
        inicio_do_valor += 1;
    }
    if comeca_como_marcador(&bytes[inicio_do_valor..]) {
        return None;
    }
    let tamanho = match aspa {
        // Entre aspas o valor vai até a aspa que fecha; `\"` dentro do valor não fecha.
        Some(aspa) => {
            let mut k = inicio_do_valor;
            while k < bytes.len() && bytes[k] != aspa {
                k += if bytes[k] == b'\\' && k + 1 < bytes.len() {
                    2
                } else {
                    1
                };
            }
            k.min(bytes.len()) - inicio_do_valor
        }
        None => bytes[inicio_do_valor..]
            .iter()
            .take_while(|b| match () {
                () if separador == b'=' => !b.is_ascii_whitespace() && !b"&;,\"'".contains(b),
                () => !b.is_ascii_whitespace() && !b",;}\"'".contains(b),
            })
            .count(),
    };
    let valor = &bytes[inicio_do_valor..inicio_do_valor + tamanho];
    if valor.is_empty()
        || e_marcador(valor)
        || (aspa.is_none() && separador == b':' && valor.len() < MINIMO_DO_VALOR_EM_YAML)
    {
        return None;
    }
    // Do separador ao começo do valor só passamos por separador, espaço e aspa: tudo ASCII.
    let ate_o_valor = String::from_utf8_lossy(&bytes[i..inicio_do_valor]);
    Some((
        inicio_do_valor + tamanho,
        format!("{ate_o_valor}{}", removido("segredo")),
    ))
}

fn valor_de_chave_entre_aspas_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    valor_depois_da_chave(bytes, i, true)
}

fn valor_de_chave_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    valor_depois_da_chave(bytes, i, false)
}

/// CNPJ, CPF e cartão, nesta ordem: o primeiro que reconhece o trecho fica com ele.
fn documento_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    if !bytes[i].is_ascii_alphanumeric() || (i > 0 && bytes[i - 1].is_ascii_alphanumeric()) {
        return None;
    }
    cnpj_em(bytes, i)
        .or_else(|| cpf_em(bytes, i))
        .or_else(|| cartao_em(bytes, i))
}

/// Nenhuma letra ou dígito logo depois: o documento não é pedaço de uma palavra ou de um número maior.
fn termina_sozinho(bytes: &[u8], fim: usize) -> bool {
    bytes.get(fim).is_none_or(|b| !b.is_ascii_alphanumeric())
}

/// Os 11 dígitos de um CPF, pontuado (`529.982.247-25`) ou não.
fn cpf_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    let formatado = bytes.len() >= i + 14
        && (0..14).all(|k| match k {
            3 | 7 => bytes[i + k] == b'.',
            11 => bytes[i + k] == b'-',
            _ => bytes[i + k].is_ascii_digit(),
        });
    let (fim, digitos): (usize, Vec<u32>) = if formatado {
        let digitos = bytes[i..i + 14]
            .iter()
            .filter(|b| b.is_ascii_digit())
            .map(|b| u32::from(b - b'0'))
            .collect();
        (i + 14, digitos)
    } else {
        if bytes.len() < i + 11 || !bytes[i..i + 11].iter().all(u8::is_ascii_digit) {
            return None;
        }
        (
            i + 11,
            bytes[i..i + 11]
                .iter()
                .map(|b| u32::from(b - b'0'))
                .collect(),
        )
    };
    (termina_sozinho(bytes, fim) && !todos_iguais(&digitos) && dv_do_cpf(&digitos))
        .then(|| (fim, removido("cpf")))
}

fn todos_iguais<T: PartialEq>(valores: &[T]) -> bool {
    valores.windows(2).all(|par| par[0] == par[1])
}

fn dv_do_cpf(digitos: &[u32]) -> bool {
    [9usize, 10].iter().all(|&n| {
        let soma: u32 = (0..n).map(|k| digitos[k] * (n as u32 + 1 - k as u32)).sum();
        soma * 10 % 11 % 10 == digitos[n]
    })
}

/// O CNPJ pontuado, que desde a Instrução Normativa RFB 2.229/2024 também pode ter letras maiúsculas nos 12 primeiros
/// caracteres (`12.ABC.345/01DE-35`), ou os 14 dígitos soltos.
fn cnpj_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    let base = |b: u8| b.is_ascii_digit() || b.is_ascii_uppercase();
    let formatado = bytes.len() >= i + 18
        && (0..18).all(|k| match k {
            2 | 6 => bytes[i + k] == b'.',
            10 => bytes[i + k] == b'/',
            15 => bytes[i + k] == b'-',
            16 | 17 => bytes[i + k].is_ascii_digit(),
            _ => base(bytes[i + k]),
        });
    let (fim, caracteres): (usize, Vec<u8>) = if formatado {
        let caracteres = bytes[i..i + 18]
            .iter()
            .copied()
            .filter(|b| !matches!(b, b'.' | b'/' | b'-'))
            .collect();
        (i + 18, caracteres)
    } else {
        if bytes.len() < i + 14 || !bytes[i..i + 14].iter().all(u8::is_ascii_digit) {
            return None;
        }
        (i + 14, bytes[i..i + 14].to_vec())
    };
    let valores: Vec<u32> = caracteres.iter().map(|b| u32::from(*b) - 48).collect();
    (termina_sozinho(bytes, fim) && !todos_iguais(&caracteres) && dv_do_cnpj(&valores))
        .then(|| (fim, removido("cnpj")))
}

fn dv_do_cnpj(valores: &[u32]) -> bool {
    const PESOS: [u32; 13] = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
    let dv = |ate: usize| {
        let soma: u32 = (0..ate)
            .map(|k| valores[k] * PESOS[PESOS.len() - ate + k])
            .sum();
        match soma % 11 {
            resto if resto < 2 => 0,
            resto => 11 - resto,
        }
    };
    dv(12) == valores[12] && dv(13) == valores[13]
}

/// De 13 a 19 dígitos, com um espaço ou um hífen entre grupos de 3 dígitos ou mais, começando por 2 a 6 (o que as
/// bandeiras usam) e passando na verificação de Luhn. O primeiro dígito e o tamanho derrubam instantes em
/// milissegundos e identificadores que passam em Luhn por acaso. Vale o trecho mais longo que confere.
fn cartao_em(bytes: &[u8], i: usize) -> Option<(usize, String)> {
    if !(b'2'..=b'6').contains(&bytes[i]) {
        return None;
    }
    let mut digitos = [0u32; 19];
    let mut quantos = 0;
    let mut j = i;
    let mut achado = None;
    loop {
        let inicio_do_grupo = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            if quantos == digitos.len() {
                return achado;
            }
            digitos[quantos] = u32::from(bytes[j] - b'0');
            quantos += 1;
            j += 1;
        }
        let separado = matches!(bytes.get(j), Some(b' ' | b'-'))
            && bytes.get(j + 1).is_some_and(u8::is_ascii_digit);
        // Grupo de 1 ou 2 dígitos só vale como o último (`4222 2222 2222 2`).
        if j == inicio_do_grupo || (j - inicio_do_grupo < 3 && separado) {
            return achado;
        }
        if quantos >= 13 && termina_sozinho(bytes, j) && luhn(&digitos[..quantos]) {
            achado = Some((j, removido("cartao")));
        }
        if !separado {
            return achado;
        }
        j += 1;
    }
}

fn luhn(digitos: &[u32]) -> bool {
    let soma: u32 = digitos
        .iter()
        .rev()
        .enumerate()
        .map(|(k, d)| match k % 2 {
            1 if d * 2 > 9 => d * 2 - 9,
            1 => d * 2,
            _ => *d,
        })
        .sum();
    soma.is_multiple_of(10)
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

/// Spec 69: o saneador ampliado. Os valores são todos inventados; os cartões e o CPF são os públicos de teste.
#[cfg(test)]
mod testes_spec69 {
    use super::*;
    use std::time::Instant;

    /// Texto de entrada e o que sai, de C1 a C9.
    fn positivos() -> Vec<(&'static str, &'static str)> {
        vec![
            // C1: só a senha da URI sai.
            (
                "mongodb+srv://usuario:S3nh4Forte@cluster0.abc.mongodb.net/db",
                "mongodb+srv://usuario:[removido:senha_uri]@cluster0.abc.mongodb.net/db",
            ),
            (
                "postgres://app:pg-pass-123@db.interno:5432/cards",
                "postgres://app:[removido:senha_uri]@db.interno:5432/cards",
            ),
            (
                "amqp://guest:guest123@rabbit:5672/vhost",
                "amqp://guest:[removido:senha_uri]@rabbit:5672/vhost",
            ),
            (
                "redis://:redisSenha9@cache:6379/0",
                "redis://:[removido:senha_uri]@cache:6379/0",
            ),
            (
                "https://ci:tok3n-abc@git.exemplo.com/a/b.git",
                "https://ci:[removido:senha_uri]@git.exemplo.com/a/b.git",
            ),
            (
                "sftp://deploy:s3nh4@files.exemplo.com/in",
                "sftp://deploy:[removido:senha_uri]@files.exemplo.com/in",
            ),
            (
                "mongodb://u:p@ss@host/db",
                "mongodb://u:[removido:senha_uri]@host/db",
            ),
            // C2: os nomes novos, com `=`.
            (
                "ConductorIntegrationOption__AccessToken=abc123",
                "ConductorIntegrationOption__AccessToken=[removido:segredo]",
            ),
            ("DB_PWD=abc", "DB_PWD=[removido:segredo]"),
            (
                "Server=sql01;User Id=sa;Pwd=Abc12345;Encrypt=true",
                "Server=sql01;User Id=sa;Pwd=[removido:segredo];Encrypt=true",
            ),
            ("passwd=x1", "passwd=[removido:segredo]"),
            ("apikey=k3y", "apikey=[removido:segredo]"),
            ("API_KEY=k3y", "API_KEY=[removido:segredo]"),
            ("x-api-key=k3y", "x-api-key=[removido:segredo]"),
            ("AccessKey=k3y", "AccessKey=[removido:segredo]"),
            ("access_key=k3y", "access_key=[removido:segredo]"),
            ("accesstoken=k3y", "accesstoken=[removido:segredo]"),
            ("PrivateKey=k3y", "PrivateKey=[removido:segredo]"),
            ("private_key=k3y", "private_key=[removido:segredo]"),
            ("Credential=k3y", "Credential=[removido:segredo]"),
            // C3: JSON.
            (
                r#"{"ClientSecret": "abc123"}"#,
                r#"{"ClientSecret": "[removido:segredo]"}"#,
            ),
            (r#"{'token':'abc'}"#, r#"{'token':'[removido:segredo]'}"#),
            (
                r#"{"password":"com espaco"}"#,
                r#"{"password":"[removido:segredo]"}"#,
            ),
            (
                r#"{"apiKey" : "k3y"}"#,
                r#"{"apiKey" : "[removido:segredo]"}"#,
            ),
            (
                r#"{"Kafka": {"SaslPassword": "abc"}}"#,
                r#"{"Kafka": {"SaslPassword": "[removido:segredo]"}}"#,
            ),
            // C4: YAML e `.env` com dois pontos.
            (
                "senha_do_banco_password: abc12345",
                "senha_do_banco_password: [removido:segredo]",
            ),
            (
                "db:\n  password: hunter22\n  host: x",
                "db:\n  password: [removido:segredo]\n  host: x",
            ),
            // C5: Authorization.
            (
                "Authorization: Bearer abcdefgh1234",
                "Authorization: Bearer [removido:autorizacao]",
            ),
            (
                "authorization: basic dXNlcjpwYXNz",
                "authorization: basic [removido:autorizacao]",
            ),
            (
                "Authorization: Token abc123def456",
                "Authorization: Token [removido:autorizacao]",
            ),
            (
                r#"{"Authorization": "Bearer opaque-token-12345"}"#,
                r#"{"Authorization": "Bearer [removido:autorizacao]"}"#,
            ),
            // C6: os prefixos novos.
            (
                "use ghs_abcdefghij1234567890 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use gho_abcdefghij1234567890 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use ghu_abcdefghij1234567890 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use ghr_abcdefghij1234567890 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use AIzaSyA1B2C3D4E5F6G7H8 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use ya29.a0AfH6SMBx-1234567890 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use xapp-1-A0123456789-abcdef aqui",
                "use [removido:token] aqui",
            ),
            (
                "use xoxa-2-123456789012-abc aqui",
                "use [removido:token] aqui",
            ),
            (
                "use xoxs-123456789-abcdefg aqui",
                "use [removido:token] aqui",
            ),
            ("use ASIAIOSFODNN7EXAMPLE aqui", "use [removido:token] aqui"),
            (
                "use ATATT3xFfGF0abcdefghij aqui",
                "use [removido:token] aqui",
            ),
            (
                "use ATBBabcdefghijklmnopqrstu aqui",
                "use [removido:token] aqui",
            ),
            (
                "use sk_live_abcdefghij1234 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use rk_live_abcdefghij1234 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use npm_abcdefghijklmnop1234 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use pypi-AgEIcHlwaS5vcmc1234 aqui",
                "use [removido:token] aqui",
            ),
            (
                "use SG.abcdefghijklmnop.qrstuvwxyz0123 aqui",
                "use [removido:token] aqui",
            ),
            ("fim ghs_abcdefghij1234567890.", "fim [removido:token]."),
            // C7: cartão.
            (
                "cartao 4111 1111 1111 1111 aprovado",
                "cartao [removido:cartao] aprovado",
            ),
            ("cartao 4111-1111-1111-1111.", "cartao [removido:cartao]."),
            ("pan=5555555555554444", "pan=[removido:cartao]"),
            ("amex 378282246310005 ok", "amex [removido:cartao] ok"),
            ("amex 3782 822463 10005 ok", "amex [removido:cartao] ok"),
            // C8: CPF.
            ("CPF 529.982.247-25 ok", "CPF [removido:cpf] ok"),
            ("CPF 52998224725 ok", "CPF [removido:cpf] ok"),
            // C9: CNPJ, inclusive o alfanumérico.
            ("CNPJ 11.222.333/0001-81 ok", "CNPJ [removido:cnpj] ok"),
            ("CNPJ 11222333000181 ok", "CNPJ [removido:cnpj] ok"),
            ("CNPJ 12.ABC.345/01DE-35 ok", "CNPJ [removido:cnpj] ok"),
        ]
    }

    /// O que não é segredo e fica idêntico (C10).
    fn negativos() -> Vec<&'static str> {
        vec![
            "https://github.com/a/b",
            "ssh://git@host:22/a/b",
            "https://exemplo.com:8443/caminho?email=u@h.com",
            "a6b9a51a67858b0365a19bd532adaa02caf8a881",
            "commit a6b9a51a67858b0365a19bd532adaa02caf8a881 no main",
            "123e4567-e89b-42d3-a456-426614174000",
            "registry.exemplo.com/app:a6b9a51a67858b0365a19bd532adaa02caf8a881",
            "docker pull registry.exemplo.com/app:v1.2.3",
            "instante 1797012888867 em ms",
            "slack 1797012888.867409",
            "visa 4111111111111112",
            "mascarado 411111******1111",
            "CPF errado 529.982.247-26 e 52998224726",
            "CPF repetido 111.111.111-11",
            "CNPJ errado 11.222.333/0001-82 e 11222333000182",
            "mypwd=abc",
            "tokenizer=abc",
            "token: o valor muda",
            "password=${DB_PASS}",
            "password=$DB_PASS",
            "password=%DB_PASS%",
            "password: {{ senha }}",
            "secret: <senha>",
            "token=changeme",
            "senha_password=******",
            "token=xxxxxxxx",
            r#"{"password": "${DB_PASS}"}"#,
            r#"{"secret": {"a": 1}}"#,
            "Authorization: Bearer curto",
            "Authorization: Digest abcdefgh1234",
            "export npm_config_registry=https://r.exemplo.com",
            "regiao ASIA-PACIFIC-REGION-1 e ASIAN-PACIFIC-REGION",
            "Hora 10:02:57 em 2026-12-14 11:02:57",
            "Ação: editar src/main.rs — passe = 3, ver token e password depois.",
        ]
    }

    /// C1 a C9: cada positivo vira exatamente o esperado.
    #[test]
    fn c1_a_c9_positivos() {
        for (entrada, esperado) in positivos() {
            assert_eq!(sanear(entrada), esperado, "{entrada}");
        }
    }

    /// Ajustes pelo lado seguro depois do veredito: C2, C3, C4 e C7.
    #[test]
    fn ajustes_pelo_lado_seguro() {
        // C2: só os marcadores de C10 ficam; `null`, `true` etc. depois de uma chave de segredo saem.
        for valor in ["null", "none", "true", "false", "undefined"] {
            assert_eq!(
                sanear(&format!("password={valor}")),
                "password=[removido:segredo]",
                "{valor}"
            );
        }
        assert_eq!(sanear("password=changeme"), "password=changeme");
        // C3: aspa escapada não encerra o valor.
        assert_eq!(
            sanear(r#"{"password": "ab\"cd1234"}"#),
            r#"{"password": "[removido:segredo]"}"#
        );
        // C4: sai a primeira palavra do valor sem aspas (6 ou mais caracteres); `token: o valor muda` fica.
        assert_eq!(
            sanear("password: correct horse"),
            "password: [removido:segredo] horse"
        );
        assert_eq!(sanear("token: o valor muda"), "token: o valor muda");
        // C7: o último grupo pode ter 1 ou 2 dígitos.
        assert_eq!(sanear("4222 2222 2222 2"), "[removido:cartao]");
        assert_eq!(sanear("4222 2222 2222 3"), "4222 2222 2222 3");
    }

    /// C5: um JWT depois de `Authorization` sai como `jwt`, e não como `autorizacao` (a spec 62 manda; a 69 só
    /// acrescenta os valores que não são JWT).
    #[test]
    fn c5_jwt_depois_de_authorization_segue_jwt() {
        let jwt =
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            sanear(&format!("Authorization: Bearer {jwt}")),
            "Authorization: Bearer [removido:jwt]"
        );
        assert_eq!(
            sanear(&format!("{{\"Authorization\": \"Bearer {jwt}\"}}")),
            "{\"Authorization\": \"Bearer [removido:jwt]\"}"
        );
        let (_, contagem) = sanear_com_contagem(&format!("Authorization: Bearer {jwt}"));
        assert_eq!(
            contagem.descricao().as_deref(),
            Some("1 trecho removido (jwt: 1)")
        );
    }

    /// C10: os negativos ficam idênticos.
    #[test]
    fn c10_negativos_ficam_iguais() {
        for entrada in negativos() {
            assert_eq!(sanear(entrada), entrada, "{entrada}");
        }
    }

    /// C11: sanear de novo não muda nada, no corpus de positivos (entrada e saída) e no de negativos.
    #[test]
    fn c11_idempotencia() {
        let mut textos: Vec<String> = negativos().into_iter().map(String::from).collect();
        for (entrada, esperado) in positivos() {
            textos.push(entrada.to_string());
            textos.push(esperado.to_string());
        }
        for texto in textos {
            let uma_vez = sanear(&texto);
            assert_eq!(sanear(&uma_vez), uma_vez, "{texto}");
        }
    }

    /// C12: cada padrão grudado em caracteres de 2, 3 e 4 bytes, e cortado em todo ponto, não derruba o saneador.
    #[test]
    fn c12_sem_panico_com_utf8() {
        let vizinhos = ["é", "€", "😀", "日本"];
        for (entrada, _) in positivos() {
            for vizinho in vizinhos {
                sanear(&format!("{vizinho}{entrada}{vizinho}"));
                sanear(&format!("{entrada}{vizinho}{entrada}"));
            }
            for (corte, _) in entrada.char_indices() {
                sanear(&entrada[..corte]);
                sanear(&entrada[corte..]);
            }
        }
    }

    /// C12: textos montados ao acaso, com os pedaços de todos os padrões e caracteres de vários tamanhos.
    #[test]
    fn c12_sem_panico_ao_acaso() {
        let pedacos = [
            "://",
            "@",
            ":",
            "=",
            "\"",
            "'",
            " ",
            "\n",
            "-",
            ".",
            "/",
            "password",
            "Token",
            "pwd",
            "4111",
            "1111",
            "0",
            "52998224725",
            "Authorization",
            "Bearer ",
            "eyJ",
            "ghp_",
            "sk-",
            "é",
            "€",
            "😀",
            "{",
            "}",
            "[",
            "]",
            "12.ABC.345/01DE-35",
            "[removido:",
            "ASIA",
            "SG.",
        ];
        let mut estado = 0x2545_f491_4f6c_dd1d_u64;
        let mut proximo = move || {
            estado ^= estado << 13;
            estado ^= estado >> 7;
            estado ^= estado << 17;
            estado
        };
        // `SANEADOR_RODADAS` aumenta a varredura quando se mexe nos achadores; o padrão é rápido.
        let rodadas = std::env::var("SANEADOR_RODADAS")
            .ok()
            .and_then(|r| r.parse().ok())
            .unwrap_or(3_000);
        for _ in 0..rodadas {
            let tamanho = (proximo() % 40) as usize;
            let texto: String = (0..tamanho)
                .map(|_| pedacos[(proximo() % pedacos.len() as u64) as usize])
                .collect();
            let uma_vez = sanear(&texto);
            assert_eq!(sanear(&uma_vez), uma_vez, "{texto:?}");
        }
    }

    /// C13: 1 MiB de texto adversarial termina em menos de 2 s.
    #[test]
    fn c13_um_mebibyte_adversarial() {
        let pedacos = [
            "://",
            "12345678901234567890",
            "password= ",
            "a://b:c@d ",
            "4111 1111 1111 1111 ",
            "Authorization: Bearer ",
            "\"token\":\"x\", ",
            "1 1 1 1 1 1 1 1 1 1 1 1 ",
            "aaaaaaaaaaaaaaaaaaaa:",
            "ghp_",
            "password=${",
            "password=<a>",
            "secret=%a%",
            "token=[",
            "pwd={",
        ];
        let mut texto = String::new();
        let mut k = 0;
        while texto.len() < 1024 * 1024 {
            texto.push_str(pedacos[k % pedacos.len()]);
            k += 1;
        }
        let inicio = Instant::now();
        let saida = sanear(&texto);
        let gasto = inicio.elapsed();
        assert!(!saida.is_empty());
        assert!(gasto.as_secs_f64() < 2.0, "levou {gasto:?}");
        let sem_segredo = "texto comum sem nada a esconder, ".repeat(32 * 1024);
        let inicio = Instant::now();
        assert_eq!(sanear(&sem_segredo), sem_segredo);
        assert!(inicio.elapsed().as_secs_f64() < 2.0);
    }

    /// C13: cada forma que não consome o valor (marcador logo depois da chave), repetida até 1 MiB, termina em menos de
    /// 2 s: o custo por ocorrência não pode depender do tamanho do resto do texto.
    #[test]
    fn c13_formas_que_nao_consomem_o_valor() {
        for unidade in [
            "password=${",
            "password=<a>",
            "secret=%a%",
            "token=[",
            "pwd={",
            "token: ${",
            "k=\"${",
        ] {
            let texto = unidade.repeat(1024 * 1024 / unidade.len());
            let inicio = Instant::now();
            let _ = sanear(&texto);
            let gasto = inicio.elapsed();
            assert!(gasto.as_secs_f64() < 2.0, "{unidade}: levou {gasto:?}");
        }
    }

    /// C15: a contagem por tipo e a frase da resposta; marca que já estava no texto não conta.
    #[test]
    fn c15_contagem() {
        let (saida, contagem) =
            sanear_com_contagem("cartao 4111 1111 1111 1111 e CPF 529.982.247-25");
        assert_eq!(saida, "cartao [removido:cartao] e CPF [removido:cpf]");
        assert_eq!(
            contagem.descricao().as_deref(),
            Some("2 trechos removidos (cartao: 1, cpf: 1)")
        );
        let (_, uma) = sanear_com_contagem("token=abc");
        assert_eq!(
            uma.descricao().as_deref(),
            Some("1 trecho removido (segredo: 1)")
        );
        let (_, nenhuma) = sanear_com_contagem("password=[removido:segredo] e [removido:cpf]");
        assert_eq!(nenhuma.total(), 0);
        assert_eq!(nenhuma.descricao(), None);
        let (_, pem) =
            sanear_com_contagem("-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----");
        assert_eq!(
            pem.descricao().as_deref(),
            Some("1 trecho removido (chave_privada: 1)")
        );
    }
}
