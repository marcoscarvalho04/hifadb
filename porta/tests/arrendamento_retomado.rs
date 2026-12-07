//! Quem foi deposto por uma pausa longa, sem que ninguém assumisse, retoma na época seguinte; quem foi deposto porque
//! outra dona assumiu, não retoma.

use std::io;
use std::thread;
use std::time::Duration;

use porta::arrendamento::{Candidata, ConfiguracaoDeArrendamento};

fn diretorio(nome: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("porta-retomado-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn deposto_sem_sucessor_retoma_na_epoca_seguinte() {
    let d = diretorio("sem-sucessor");
    let candidata =
        Candidata::nova(&ConfiguracaoDeArrendamento::em_diretorio(&d, 200, "a")).unwrap();
    let mut arrendado = candidata.tomar_se_livre().unwrap().unwrap();
    // A pausa: a renovação chega depois de a época vencer.
    thread::sleep(Duration::from_millis(300));
    assert!(!arrendado.renovar().unwrap());
    let retomado = arrendado
        .retomar()
        .unwrap()
        .expect("a época venceu sem sucessor");
    assert_eq!(retomado.epoca, arrendado.epoca + 1);
}

#[test]
fn deposto_com_sucessor_nao_retoma() {
    let d = diretorio("com-sucessor");
    let a = Candidata::nova(&ConfiguracaoDeArrendamento::em_diretorio(&d, 200, "a")).unwrap();
    let b = Candidata::nova(&ConfiguracaoDeArrendamento::em_diretorio(&d, 200, "b")).unwrap();
    let mut de_a = a.tomar_se_livre().unwrap().unwrap();
    thread::sleep(Duration::from_millis(300));
    let de_b = b.tomar_se_livre().unwrap().expect("a época de a venceu");
    assert!(!de_a.renovar().unwrap());
    let erro = de_a.retomar().err().expect("b assumiu");
    assert_eq!(erro.kind(), io::ErrorKind::AlreadyExists);
    assert!(de_b.epoca > de_a.epoca);
}

#[test]
fn epoca_ainda_valida_nao_e_retomada() {
    let d = diretorio("ainda-valida");
    let candidata =
        Candidata::nova(&ConfiguracaoDeArrendamento::em_diretorio(&d, 5_000, "a")).unwrap();
    let arrendado = candidata.tomar_se_livre().unwrap().unwrap();
    assert!(arrendado.retomar().unwrap().is_none());
}
