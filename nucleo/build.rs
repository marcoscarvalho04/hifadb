//! Gera um teste por arquivo de `conformidade/cenarios/` e por diretório de `conformidade/registros/`.
//! Os arquivos são lidos de onde estão, sem cópia (spec 07, C1 e C2).

use std::fs;
use std::path::Path;

fn nome_de_teste(arquivo: &str) -> String {
    let base = arquivo.trim_end_matches(".json");
    let limpo: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("c_{limpo}")
}

fn listar(diretorio: &Path, quer_diretorio: bool) -> Vec<String> {
    let mut nomes: Vec<String> = fs::read_dir(diretorio)
        .unwrap_or_else(|e| panic!("{}: {e}", diretorio.display()))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir() == quer_diretorio)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| quer_diretorio || n.ends_with(".json"))
        .collect();
    nomes.sort();
    nomes
}

fn main() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("conformidade");
    println!("cargo:rerun-if-changed={}", raiz.join("cenarios").display());
    println!(
        "cargo:rerun-if-changed={}",
        raiz.join("registros").display()
    );

    let mut codigo = String::new();
    for arquivo in listar(&raiz.join("cenarios"), false) {
        // Cada cenário roda duas vezes: como está, e com segmentos minúsculos e fotografia antes de cada reinício.
        // Os dois precisam dar o mesmo resultado (spec 04, contrato técnico).
        let nome = nome_de_teste(&arquivo);
        codigo += &format!(
            "#[test]\nfn {nome}() {{ executar_cenario(\"{arquivo}\", Modo::Padrao); }}\n\
             #[test]\nfn {nome}_com_segmentos_e_fotografia() {{ \
             executar_cenario(\"{arquivo}\", Modo::SegmentosEFotografia); }}\n"
        );
    }
    for diretorio in listar(&raiz.join("registros"), true) {
        codigo += &format!(
            "#[test]\nfn registro_{}() {{ ler_registro_de_referencia(\"{diretorio}\"); }}\n",
            nome_de_teste(&diretorio)
        );
    }
    let destino = Path::new(&std::env::var("OUT_DIR").unwrap()).join("casos.rs");
    fs::write(destino, codigo).unwrap();
}
