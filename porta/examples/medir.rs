//! Spec 18, C7: vazão de escritas pela porta com 64 chamadores concorrentes numa partição.
//! `cargo run --release --example medir -p porta`

#[path = "../tests/comum.rs"]
mod comum;

use std::thread;
use std::time::Instant;

use comum::*;

const CHAMADORES: usize = 64;
const POR_CHAMADOR: usize = 200;

fn main() {
    let a = Ambiente::novo();
    let endereco = a.endereco();
    let sincronizacoes = |c: &mut Cliente| {
        let (_, saude) = c.pedir("GET", "/saude", Some("t-risco"), None);
        saude["particoes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["fonte"] == "banco")
            .unwrap()["sincronizacoes"]
            .as_u64()
            .unwrap()
    };
    let antes = sincronizacoes(&mut a.cliente());
    let inicio = Instant::now();
    let chamadores: Vec<_> = (0..CHAMADORES)
        .map(|t| {
            thread::spawn(move || {
                let mut c = Cliente::novo(endereco);
                (0..POR_CHAMADOR)
                    .filter(|i| {
                        let e = emissao(&format!("cartao:{t}-{i}"), 10);
                        c.pedir("POST", "/escrever", Some("t-emissor"), Some(&e)).0 == 200
                    })
                    .count()
            })
        })
        .collect();
    let aceitas: usize = chamadores.into_iter().map(|h| h.join().unwrap()).sum();
    let segundos = inicio.elapsed().as_secs_f64();
    let feitas = sincronizacoes(&mut a.cliente()) - antes;
    println!(
        "| chamadores | escritas aceitas | segundos | escritas/s | sincronizações | escritas por sync |"
    );
    println!("|---|---|---|---|---|---|");
    println!(
        "| {CHAMADORES} | {aceitas} | {segundos:.2} | {:.0} | {feitas} | {:.1} |",
        aceitas as f64 / segundos,
        aceitas as f64 / feitas as f64
    );
}
