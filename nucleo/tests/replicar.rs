//! Spec 23-replica-e-troca-de-decisor, critérios C1 a C3 (o núcleo).

mod comum;

use comum::*;
use nucleo::Entrada;

fn entradas(m: &Mundo) -> Vec<Entrada> {
    m.eco
        .particoes()
        .flat_map(|p| p.trecho(0, usize::MAX).unwrap())
        .collect()
}

fn origem_com_escritas() -> Mundo {
    let mut origem = Mundo::novo(4);
    for reais in [100, 250, 75] {
        assert!(origem.escrever(emissao(CARTAO, reais)).aceita());
    }
    assert!(origem.escrever(emissao(OUTRO, 9)).aceita());
    origem
}

#[test]
fn c1_replica_le_o_mesmo_que_a_origem() {
    let origem = origem_com_escritas();
    let mut replica = Mundo::novo(4);
    assert_eq!(replica.eco.replicar(&entradas(&origem)).unwrap(), 4);
    for cartao in [CARTAO, OUTRO] {
        assert_eq!(
            replica.eco.ler(cartao, "limite_disponivel"),
            origem.eco.ler(cartao, "limite_disponivel")
        );
    }
}

#[test]
fn c2_repetida_nao_duplica_e_lacuna_e_erro() {
    let origem = origem_com_escritas();
    let todas = entradas(&origem);
    let mut replica = Mundo::novo(4);
    replica.eco.replicar(&todas[..2]).unwrap();
    assert_eq!(replica.eco.replicar(&todas).unwrap(), 2);
    assert_eq!(replica.banco().total(), origem.banco().total());

    let mut outra = Mundo::novo(4);
    let erro = outra.eco.replicar(&todas[1..2]).unwrap_err();
    assert_eq!(erro.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(outra.banco().total(), 0);
}

#[test]
fn c3_reaberta_mantem_o_replicado() {
    let origem = origem_com_escritas();
    let mut replica = Mundo::novo(4);
    replica.eco.replicar(&entradas(&origem)).unwrap();
    replica.reiniciar();
    assert_eq!(replica.banco().total(), origem.banco().total());
    assert_eq!(
        replica.eco.ler(CARTAO, "limite_disponivel"),
        origem.eco.ler(CARTAO, "limite_disponivel")
    );
}
