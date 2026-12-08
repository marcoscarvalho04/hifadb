//! Entidades quentes em cotas (ARQUITETURA 3.6): o estado somável de uma entidade dividido entre partições, cada uma
//! decidindo sobre a sua cota sem falar com as outras.
//!
//! Se cada cota é >= 0, o total é >= 0. Mover saldo entre cotas é um repasse: a cota de origem decide a saída, e a
//! entrada na outra chega por compromisso interno (spec 14). No meio do caminho o total lido só pode ser menor.
//! Não há estado próprio aqui: as cotas e o total vêm do estado das partições.

use std::collections::{BTreeMap, HashSet};
use std::io;

use crate::acontecimento::{Acontecimento, Decisao};
use crate::dominio::{AUTOR_DAS_COTAS, Dominio, PROPOSITO_DAS_COTAS, Relacao, nomes_do_repasse};
use crate::ecossistema::{Ecossistema, indice_da_particao};
use crate::valor::{TipoDeValor, Valor};

fn invalido(motivo: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, motivo)
}

fn relacao_com_cotas<'a>(eco: &'a Ecossistema, relacao: &str) -> io::Result<(&'a Relacao, u32)> {
    let r = eco
        .dominio
        .relacoes
        .get(relacao)
        .ok_or_else(|| invalido(format!("relação desconhecida: {relacao}")))?;
    let n = r
        .cotas
        .ok_or_else(|| invalido(format!("{relacao} não declara cotas")))?;
    Ok((r, n))
}

/// As cotas da entidade, a primeira sendo ela mesma; cada uma noutra partição enquanto houver partição livre.
pub fn nomes(eco: &Ecossistema, entidade: &str, relacao: &str) -> io::Result<Vec<String>> {
    let (r, n) = relacao_com_cotas(eco, relacao)?;
    let total = eco.particoes_da_fonte(&r.dona);
    if total == 0 {
        return Err(invalido(format!("a fonte {} não tem partições", r.dona)));
    }
    Ok(nomes_em(entidade, n, total))
}

/// Os nomes das `n` cotas da entidade numa fonte de `total` partições (spec 40: a porta os calcula sem o ecossistema).
pub fn nomes_em(entidade: &str, n: u32, total: u32) -> Vec<String> {
    let mut nomes = vec![entidade.to_string()];
    let mut usadas = HashSet::from([indice_da_particao(entidade, total)]);
    let mut j = 0u64;
    while nomes.len() < n as usize {
        j += 1;
        let candidato = format!("{entidade}#{j}");
        let particao = indice_da_particao(&candidato, total);
        // A busca por partição livre é limitada: com CRC-32, poucas tentativas bastam.
        if usadas.len() as u32 >= total || usadas.insert(particao) || j > 64 * u64::from(n) {
            nomes.push(candidato);
        }
    }
    nomes
}

/// O papel âncora do acontecimento e a relação com cotas em que ele tem efeito, se houver (spec 40). O repasse e o
/// recebimento da relação ficam de fora: eles já nomeiam a cota certa.
pub fn da_ancora<'a>(
    dominio: &'a Dominio,
    acontecimento: &Acontecimento,
) -> Option<(&'a str, &'a str)> {
    let tipo = dominio.tipos.get(&acontecimento.tipo)?;
    let efeito = tipo.efeitos.iter().find(|e| {
        e.papel == tipo.ancora
            && dominio
                .relacoes
                .get(&e.relacao)
                .is_some_and(|r| r.cotas.is_some())
    })?;
    let (repasse, recebimento) = nomes_do_repasse(&efeito.relacao);
    if tipo.nome == repasse || tipo.nome == recebimento {
        return None;
    }
    Some((tipo.ancora.as_str(), efeito.relacao.as_str()))
}

fn unidade(r: &Relacao) -> String {
    match &r.tipo {
        TipoDeValor::Quantia(u) => u.clone(),
        _ => unreachable!("o domínio só aceita cotas em quantia"),
    }
}

/// O valor de cada cota, em unidades; cota sem valor conta zero.
fn saldos(eco: &Ecossistema, nomes: &[String], relacao: &str) -> Vec<i64> {
    nomes
        .iter()
        .map(|c| match eco.ler(c, relacao) {
            Some(Valor::Quantia { q, .. }) => q,
            _ => 0,
        })
        .collect()
}

/// A soma das cotas; `None` se nenhuma cota tem valor.
pub fn total(eco: &Ecossistema, entidade: &str, relacao: &str) -> io::Result<Option<Valor>> {
    let (r, _) = relacao_com_cotas(eco, relacao)?;
    let nomes = nomes(eco, entidade, relacao)?;
    if nomes.iter().all(|c| eco.ler(c, relacao).is_none()) {
        return Ok(None);
    }
    let soma = saldos(eco, &nomes, relacao).iter().sum();
    Ok(Some(Valor::quantia(soma, &unidade(r))))
}

fn repasse(r: &Relacao, de: &str, para: &str, q: i64) -> Acontecimento {
    Acontecimento {
        tipo: nomes_do_repasse(&r.nome).0,
        papeis: BTreeMap::from([("de".into(), de.into()), ("para".into(), para.into())]),
        dados: BTreeMap::from([("quantidade".into(), Valor::quantia(q, &unidade(r)))]),
        autor: AUTOR_DAS_COTAS.into(),
        proposito: PROPOSITO_DAS_COTAS.into(),
        chave: None,
    }
}

/// Divide o valor da entidade em partes iguais entre as cotas; o resto da divisão fica na entidade. Os
/// recebimentos chegam quando o encaminhador processa.
pub fn dividir(eco: &mut Ecossistema, entidade: &str, relacao: &str) -> io::Result<Vec<Decisao>> {
    let (r, n) = relacao_com_cotas(eco, relacao)?;
    let r = r.clone();
    let nomes = nomes(eco, entidade, relacao)?;
    let parte = saldos(eco, &nomes[..1], relacao)[0] / i64::from(n);
    if parte <= 0 {
        return Ok(Vec::new());
    }
    let repasses: Vec<_> = nomes[1..]
        .iter()
        .map(|cota| repasse(&r, entidade, cota, parte))
        .collect();
    eco.escrever_lote(&repasses)
}

/// Devolve tudo à entidade: cada outra cota repassa o seu saldo a ela.
pub fn juntar(eco: &mut Ecossistema, entidade: &str, relacao: &str) -> io::Result<Vec<Decisao>> {
    let r = relacao_com_cotas(eco, relacao)?.0.clone();
    let nomes = nomes(eco, entidade, relacao)?;
    let saldos = saldos(eco, &nomes, relacao);
    let repasses: Vec<_> = nomes
        .iter()
        .zip(&saldos)
        .skip(1)
        .filter(|(_, q)| **q > 0)
        .map(|(cota, q)| repasse(&r, cota, entidade, *q))
        .collect();
    eco.escrever_lote(&repasses)
}

/// Cada cota abaixo de `minimo` recebe da mais cheia até chegar a `minimo`, sem que a doadora fique abaixo dela.
pub fn repor(
    eco: &mut Ecossistema,
    entidade: &str,
    relacao: &str,
    minimo: i64,
) -> io::Result<Vec<Decisao>> {
    let r = relacao_com_cotas(eco, relacao)?.0.clone();
    let nomes = nomes(eco, entidade, relacao)?;
    let mut saldos = saldos(eco, &nomes, relacao);
    let mut repasses = Vec::new();
    for i in 0..nomes.len() {
        if saldos[i] >= minimo {
            continue;
        }
        let cheia = (0..nomes.len()).max_by_key(|&k| saldos[k]).unwrap();
        let q = (minimo - saldos[i]).min((saldos[cheia] - saldos[i]) / 2);
        if cheia == i || q <= 0 {
            continue;
        }
        saldos[cheia] -= q;
        saldos[i] += q;
        repasses.push(repasse(&r, &nomes[cheia], &nomes[i], q));
    }
    eco.escrever_lote(&repasses)
}

/// Escreve o acontecimento com a entidade de `papel` trocada por uma cota. Tenta a partir da cota escolhida pela
/// chave (ou da primeira) e segue em ordem circular enquanto a recusa for de invariante da relação.
pub fn escrever(
    eco: &mut Ecossistema,
    acontecimento: &Acontecimento,
    papel: &str,
    relacao: &str,
) -> io::Result<Decisao> {
    let (r, _) = relacao_com_cotas(eco, relacao)?;
    let invariantes: HashSet<String> = r.invariantes.iter().map(|i| i.nome.clone()).collect();
    let fonte = r.dona.clone();
    let entidade = acontecimento
        .papeis
        .get(papel)
        .ok_or_else(|| invalido(format!("o acontecimento não tem o papel {papel}")))?;
    let nomes = nomes(eco, entidade, relacao)?;
    // Uma chave já aceita por alguma cota devolve a mesma decisão: repetir não debita outra cota.
    if let Some(chave) = &acontecimento.chave {
        for cota in &nomes {
            let lembrada = eco.particao_de(&fonte, cota).decisao_lembrada(chave);
            if let Some(decisao @ Decisao::Aceita { .. }) = lembrada {
                return Ok(decisao.clone());
            }
        }
    }
    let inicio = acontecimento
        .chave
        .as_ref()
        .map_or(0, |c| crc32fast::hash(c.as_bytes()) as usize % nomes.len());
    let mut ultima = None;
    for k in 0..nomes.len() {
        let mut tentativa = acontecimento.clone();
        tentativa
            .papeis
            .insert(papel.into(), nomes[(inicio + k) % nomes.len()].clone());
        let decisao = eco.escrever(&tentativa)?;
        match &decisao {
            Decisao::Recusada(recusa) if invariantes.contains(&recusa.regra) => {
                ultima = Some(decisao)
            }
            _ => return Ok(decisao),
        }
    }
    Ok(ultima.expect("há ao menos duas cotas"))
}
