//! Os arquivos do modelo de embeddings (spec 65): quais são, onde ficam e como chegam. `memoria modelo baixar` é o
//! único caminho de download, e só roda quando alguém o chama: o servidor e a inferência nunca falam com a rede.

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::process::Command;

use serde_json::json;
use sha2::{Digest, Sha256};

/// Um modelo que a memória sabe usar: de onde vêm os arquivos, o SHA-256 de cada um e como ele marca consulta e texto.
#[derive(Debug)]
pub struct Catalogado {
    pub nome: &'static str,
    /// O commit do repositório no Hugging Face: os hashes fixados valem para ele.
    pub revisao: &'static str,
    /// Nome do arquivo e o SHA-256 dele, em hexadecimal.
    pub arquivos: &'static [(&'static str, &'static str)],
    // Sem a feature `sentido`, só `baixar` usa o catálogo.
    #[cfg_attr(not(feature = "sentido"), allow(dead_code))]
    pub prefixo_da_consulta: &'static str,
    #[cfg_attr(not(feature = "sentido"), allow(dead_code))]
    pub prefixo_da_passagem: &'static str,
}

pub const PADRAO: &str = "intfloat/multilingual-e5-small";

/// Os modelos que a configuração pode escolher. Os três arquivos são os que a inferência lê: a configuração da rede,
/// os pesos em safetensors e o tokenizador.
pub const CATALOGO: &[Catalogado] = &[Catalogado {
    nome: PADRAO,
    revisao: "614241f622f53c4eeff9890bdc4f31cfecc418b3",
    arquivos: &[
        (
            "config.json",
            "69137736cab8b8903a07fe8afaafdda25aac55415a12a55d1bffa9f581abf959",
        ),
        (
            "model.safetensors",
            "1a55775f53449dac10a2bcbc312469fac40b96d53198c407081a831f81c98477",
        ),
        (
            "tokenizer.json",
            "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39",
        ),
    ],
    prefixo_da_consulta: "query: ",
    prefixo_da_passagem: "passage: ",
}];

/// De onde os arquivos vêm. `MEMORIA_MODELO_ORIGEM` troca por um espelho (ou por `file://`, nos testes).
const ORIGEM_PADRAO: &str = "https://huggingface.co";
/// Gravada na pasta do modelo depois que todos os arquivos conferem: sem ela, a pasta não tem modelo.
const MARCA: &str = "modelo.json";
const EXTENSAO_PARCIAL: &str = "parcial";

pub fn catalogado(nome: &str) -> Result<&'static Catalogado, String> {
    CATALOGO.iter().find(|m| m.nome == nome).ok_or_else(|| {
        let conhecidos: Vec<&str> = CATALOGO.iter().map(|m| m.nome).collect();
        format!(
            "o modelo {nome} não está entre os que a memória sabe usar ({})",
            conhecidos.join(", ")
        )
    })
}

/// Como obter o modelo, para as mensagens de quem não o achou.
pub fn como_obter(pasta: &Path) -> String {
    format!(
        "rode `memoria modelo baixar` para trazer os arquivos a {}; o servidor passa a usá-los na próxima subida",
        pasta.display()
    )
}

/// O modelo da configuração, se a pasta tem os arquivos dele conferidos por `baixar`. O erro diz o que falta e como
/// obter.
pub fn conferir(pasta: &Path, nome: &str) -> Result<&'static Catalogado, String> {
    let modelo = catalogado(nome)?;
    let marca: Option<serde_json::Value> = fs::read(pasta.join(MARCA))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let baixado = marca
        .as_ref()
        .and_then(|m| m["modelo"].as_str())
        .map(str::to_string);
    if baixado.as_deref() != Some(modelo.nome)
        || marca.as_ref().and_then(|m| m["revisao"].as_str()) != Some(modelo.revisao)
    {
        let achado = match baixado {
            Some(outro) => format!("a pasta {} tem o modelo {outro}", pasta.display()),
            None => format!("não há modelo em {}", pasta.display()),
        };
        return Err(format!(
            "{achado}, e a configuração pede {nome}: {}",
            como_obter(pasta)
        ));
    }
    if let Some((arquivo, _)) = modelo
        .arquivos
        .iter()
        .find(|(arquivo, _)| !pasta.join(arquivo).is_file())
    {
        return Err(format!(
            "falta {arquivo} em {}: {}",
            pasta.display(),
            como_obter(pasta)
        ));
    }
    Ok(modelo)
}

/// Baixa os arquivos do modelo para a pasta e confere o SHA-256 de cada um. Um arquivo que já está lá e confere não
/// é baixado de novo; um que não confere é apagado, e nada é dado por baixado. O download é do `curl`, que o macOS e
/// o Windows já trazem: o HTTPS no binário pediria um compilador C para o alvo (spec 60).
pub fn baixar(pasta: &Path, nome: &str, avisar: &mut dyn FnMut(&str)) -> Result<(), String> {
    let modelo = catalogado(nome)?;
    fs::create_dir_all(pasta)
        .map_err(|e| format!("não deu para criar {}: {e}", pasta.display()))?;
    // Sem a marca durante o download: uma pasta pela metade nunca parece ter modelo.
    match fs::remove_file(pasta.join(MARCA)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(format!("não deu para apagar a marca do modelo: {e}"));
        }
        _ => {}
    }
    let origem = std::env::var("MEMORIA_MODELO_ORIGEM")
        .ok()
        .filter(|o| !o.is_empty())
        .unwrap_or_else(|| ORIGEM_PADRAO.to_string());
    for (arquivo, esperado) in modelo.arquivos {
        let destino = pasta.join(arquivo);
        if sha256(&destino).ok().as_deref() == Some(*esperado) {
            avisar(&format!("{arquivo}: já estava aqui e confere"));
            continue;
        }
        let url = format!(
            "{}/{}/resolve/{}/{arquivo}",
            origem.trim_end_matches('/'),
            modelo.nome,
            modelo.revisao
        );
        avisar(&format!("{arquivo}: baixando de {url}"));
        let parcial = destino.with_extension(EXTENSAO_PARCIAL);
        let baixado = curl(&url, &parcial).and_then(|()| {
            let calculado = sha256(&parcial).map_err(|e| format!("não deu para ler {arquivo}: {e}"))?;
            if calculado == *esperado {
                Ok(())
            } else {
                Err(format!(
                    "{arquivo} veio com SHA-256 {calculado}, e o fixado é {esperado}: o arquivo foi descartado"
                ))
            }
        });
        if let Err(e) = baixado {
            let _ = fs::remove_file(&parcial);
            return Err(e);
        }
        fs::rename(&parcial, &destino)
            .map_err(|e| format!("não deu para gravar {arquivo}: {e}"))?;
        avisar(&format!("{arquivo}: confere"));
    }
    let marca = json!({"modelo": modelo.nome, "revisao": modelo.revisao});
    fs::write(pasta.join(MARCA), marca.to_string())
        .map_err(|e| format!("não deu para gravar a marca do modelo: {e}"))
}

fn curl(url: &str, destino: &Path) -> Result<(), String> {
    let status = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--retry",
            "3",
            "--silent",
            "--show-error",
            "--output",
        ])
        .arg(destino)
        .arg(url)
        .status()
        .map_err(|e| format!("o download precisa do curl, que não rodou: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("o curl não baixou {url} ({status})"))
    }
}

pub fn sha256(caminho: &Path) -> io::Result<String> {
    let mut arquivo = fs::File::open(caminho)?;
    let mut hash = Sha256::new();
    let mut pedaco = vec![0u8; 1 << 20];
    loop {
        let lidos = arquivo.read(&mut pedaco)?;
        if lidos == 0 {
            break;
        }
        hash.update(&pedaco[..lidos]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::path::PathBuf;

    fn pasta(nome: &str) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("memoria-modelo-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    /// C6: o SHA-256 é o de referência (o de "abc" no FIPS 180-2).
    #[test]
    fn c6_sha256_de_referencia() {
        let pasta = pasta("sha");
        fs::write(pasta.join("abc"), "abc").unwrap();
        assert_eq!(
            sha256(&pasta.join("abc")).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = fs::remove_dir_all(&pasta);
    }

    /// C4: sem a marca, ou com a marca de outro modelo, a pasta não tem modelo, e a mensagem diz como obter.
    #[test]
    fn c4_sem_marca_nao_ha_modelo() {
        let pasta = pasta("marca");
        let erro = conferir(&pasta, PADRAO).unwrap_err();
        assert!(erro.contains("memoria modelo baixar"), "{erro}");
        fs::write(
            pasta.join(MARCA),
            json!({"modelo": "outro/modelo", "revisao": "x"}).to_string(),
        )
        .unwrap();
        let erro = conferir(&pasta, PADRAO).unwrap_err();
        assert!(
            erro.contains("outro/modelo") && erro.contains("memoria modelo baixar"),
            "{erro}"
        );
        let modelo = catalogado(PADRAO).unwrap();
        fs::write(
            pasta.join(MARCA),
            json!({"modelo": PADRAO, "revisao": modelo.revisao}).to_string(),
        )
        .unwrap();
        let erro = conferir(&pasta, PADRAO).unwrap_err();
        assert!(erro.contains("falta config.json"), "{erro}");
        for (arquivo, _) in modelo.arquivos {
            fs::write(pasta.join(arquivo), "x").unwrap();
        }
        assert_eq!(conferir(&pasta, PADRAO).unwrap().nome, PADRAO);
        let _ = fs::remove_dir_all(&pasta);
    }

    /// A configuração só escolhe modelos do catálogo, cada um com o hash de todos os arquivos fixado.
    #[test]
    fn modelo_fora_do_catalogo_e_recusado() {
        assert!(catalogado("x/y").unwrap_err().contains(PADRAO));
        for modelo in CATALOGO {
            assert_eq!(modelo.revisao.len(), 40);
            for (_, hash) in modelo.arquivos {
                assert_eq!(hash.len(), 64);
                assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
            }
        }
    }
}
