//! Spec 42, C1: o domínio do exemplo da Câmara abre e declara as três fontes.

use std::path::Path;

use nucleo::Dominio;

#[test]
fn c1_dominio_da_camara_abre_com_as_tres_fontes() {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR")).join("../exemplos/camara/dominio.json");
    let dominio = Dominio::carregar(&caminho).unwrap();
    for fonte in ["cadastro", "legislativo", "despesas"] {
        assert!(dominio.fontes.contains_key(fonte), "{fonte}");
    }
}
