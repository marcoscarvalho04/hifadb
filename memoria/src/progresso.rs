//! O progresso da consolidação de uma sessão, em disco, ao lado das anotações do resumo (spec 70).
//!
//! O hook não pode perguntar ao servidor quantas observações a sessão tem: isso é uma travessia da sessão inteira, e o
//! hook tem 1,5 s. Por isso cada observação acrescenta 1 byte a `contagem`, e o tamanho do arquivo é a contagem.
//! `tentativa` guarda a contagem do último disparo, para uma falha não virar repetição a cada evento. `consolidado`
//! guarda até onde a última consolidação leu e as páginas que ela deixou, e é o que torna o pedido incremental.
//! `consolidando` é a trava: ela vale enquanto o arquivo fica aberto, e o sistema a solta se o processo morre.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::diretorio::{Diretorio, gravar_privado};

/// O quanto o corte recua ao pedir ao servidor: o relógio dele é o de parede e pode voltar. As observações que voltam
/// por causa da margem e já foram consolidadas são descartadas pelo `id`.
const TENTATIVAS_DA_TRAVA: u32 = 3;
const INTERVALO_DA_TRAVA: std::time::Duration = std::time::Duration::from_millis(50);

pub const MARGEM_DO_RELOGIO_MS: i64 = 60_000;

/// Até onde a última consolidação bem-sucedida de uma sessão leu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consolidado {
    /// O instante da observação mais nova incluída.
    pub instante: i64,
    /// O `id` sequencial dessa observação, como `memoria/p0/220`.
    pub id: String,
    /// A contagem do hook quando a rodada começou.
    pub contagem: u64,
    /// Os caminhos das páginas que o consolidador deixou a partir da sessão.
    pub paginas: Vec<String>,
}

impl Consolidado {
    fn json(&self) -> Value {
        json!({
            "instante": self.instante,
            "id": self.id,
            "contagem": self.contagem,
            "paginas": self.paginas,
        })
    }

    fn de_json(valor: &Value) -> Option<Consolidado> {
        Some(Consolidado {
            instante: valor["instante"].as_i64()?,
            id: valor["id"].as_str()?.to_string(),
            contagem: valor["contagem"].as_u64()?,
            paginas: valor["paginas"]
                .as_array()?
                .iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect(),
        })
    }
}

/// A partição e a posição de um `id` como `memoria/p0/220`.
pub fn posicao_do_id(id: &str) -> Option<(&str, u64)> {
    let (particao, posicao) = id.rsplit_once('/')?;
    Some((particao, posicao.parse().ok()?))
}

pub struct Progresso {
    pasta: PathBuf,
}

impl Progresso {
    pub fn da_sessao(diretorio: &Diretorio, sessao: &str) -> Progresso {
        Progresso {
            pasta: diretorio.sessoes().join(sessao),
        }
    }

    fn contagem_arquivo(&self) -> PathBuf {
        self.pasta.join("contagem")
    }

    fn tentativa_arquivo(&self) -> PathBuf {
        self.pasta.join("tentativa")
    }

    fn consolidado_arquivo(&self) -> PathBuf {
        self.pasta.join("consolidado.json")
    }

    fn trava_arquivo(&self) -> PathBuf {
        self.pasta.join("consolidando")
    }

    /// Uma observação a mais. Uma escrita só, em modo de acréscimo: processos diferentes não se pisam.
    pub fn contar_observacao(&self) -> io::Result<()> {
        fs::create_dir_all(&self.pasta)?;
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.contagem_arquivo())?
            .write_all(b".")
    }

    /// Quantas observações o hook viu nesta sessão: o tamanho do arquivo, sem ler nada.
    pub fn contagem(&self) -> u64 {
        fs::metadata(self.contagem_arquivo()).map_or(0, |m| m.len())
    }

    pub fn marcar_tentativa(&self, contagem: u64) -> io::Result<()> {
        fs::create_dir_all(&self.pasta)?;
        gravar_privado(&self.tentativa_arquivo(), contagem.to_string().as_bytes())
    }

    fn tentativa(&self) -> u64 {
        fs::read_to_string(self.tentativa_arquivo())
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or(0)
    }

    pub fn consolidado(&self) -> Option<Consolidado> {
        let texto = fs::read_to_string(self.consolidado_arquivo()).ok()?;
        Consolidado::de_json(&serde_json::from_str(&texto).ok()?)
    }

    pub fn gravar_consolidado(&self, consolidado: &Consolidado) -> io::Result<()> {
        fs::create_dir_all(&self.pasta)?;
        gravar_privado(
            &self.consolidado_arquivo(),
            consolidado.json().to_string().as_bytes(),
        )
    }

    /// A contagem a partir da qual se conta as observações novas: a do último disparo ou a da última consolidação,
    /// a que for maior. Uma consolidação feita à mão não deve ser seguida de outra logo em seguida.
    fn base(&self) -> u64 {
        self.tentativa()
            .max(self.consolidado().map_or(0, |c| c.contagem))
    }

    /// `a_cada` observações novas desde a base. `0` desliga.
    pub fn devida(&self, a_cada: u64) -> bool {
        a_cada > 0 && self.contagem().saturating_sub(self.base()) >= a_cada
    }

    /// Há observações que a última consolidação não leu. Sem `consolidado`, a sessão nunca foi consolidada, ou foi
    /// antes desta spec: nesse caso o que valia antes continua valendo, e quem decide é quem chama.
    pub fn tem_observacoes_novas(&self) -> Option<bool> {
        let consolidado = self.consolidado()?;
        Some(self.contagem() > consolidado.contagem)
    }

    /// Toma a trava da sessão. A trava vale enquanto o `File` vive.
    /// - `esperar`: bloqueia até a rodada em andamento terminar; é a rodada final do `SessionEnd`, que não pode sumir.
    /// - sem `esperar`: tenta algumas vezes e dá `None` se outra consolidação a tem; as tentativas cobrem o instante
    ///   em que `em_andamento` ou `sessoes_em_andamento` seguram a trava só para olhar.
    pub fn travar(&self, esperar: bool) -> io::Result<Option<File>> {
        fs::create_dir_all(&self.pasta)?;
        let arquivo = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.trava_arquivo())?;
        if esperar {
            arquivo.lock()?;
            return Ok(Some(arquivo));
        }
        for tentativa in 0..TENTATIVAS_DA_TRAVA {
            match arquivo.try_lock() {
                Ok(()) => return Ok(Some(arquivo)),
                Err(fs::TryLockError::WouldBlock) => {
                    if tentativa + 1 < TENTATIVAS_DA_TRAVA {
                        std::thread::sleep(INTERVALO_DA_TRAVA);
                    }
                }
                Err(fs::TryLockError::Error(e)) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Alguma consolidação desta sessão está rodando agora. Sem arquivo, não está.
    pub fn em_andamento(&self) -> bool {
        let Ok(arquivo) = OpenOptions::new().write(true).open(self.trava_arquivo()) else {
            return false;
        };
        matches!(arquivo.try_lock(), Err(fs::TryLockError::WouldBlock))
    }
}

/// Quantas sessões têm uma consolidação rodando agora.
pub fn sessoes_em_andamento(diretorio: &Diretorio) -> u64 {
    let Ok(pastas) = fs::read_dir(diretorio.sessoes()) else {
        return 0;
    };
    pastas
        .flatten()
        .filter(|p| {
            p.file_name()
                .to_str()
                .is_some_and(|sessao| Progresso::da_sessao(diretorio, sessao).em_andamento())
        })
        .count() as u64
}

#[cfg(test)]
mod testes {
    use super::*;

    fn progresso(nome: &str) -> Progresso {
        let pasta =
            std::env::temp_dir().join(format!("memoria-progresso-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        Progresso { pasta }
    }

    /// C3 e C14: cada observação soma 1 byte, e a contagem é o tamanho do arquivo.
    #[test]
    fn c3_c14_a_contagem_e_o_tamanho_do_arquivo() {
        let p = progresso("contagem");
        assert_eq!(p.contagem(), 0);
        for _ in 0..7 {
            p.contar_observacao().unwrap();
        }
        assert_eq!(p.contagem(), 7);
        assert_eq!(fs::metadata(p.contagem_arquivo()).unwrap().len(), 7);
    }

    /// C4 e C5: com N-1 observações novas nada é devido; com N, é.
    #[test]
    fn c4_c5_devida_so_com_n_observacoes_novas() {
        let p = progresso("devida");
        for _ in 0..39 {
            p.contar_observacao().unwrap();
        }
        assert!(!p.devida(40));
        p.contar_observacao().unwrap();
        assert!(p.devida(40));
        assert!(!p.devida(0), "0 desliga o disparo");
    }

    /// C7: depois de um disparo a contagem recomeça dali, falhe ou não; e a consolidação à mão também conta.
    #[test]
    fn c7_a_contagem_recomeca_do_ultimo_disparo() {
        let p = progresso("recomeca");
        for _ in 0..40 {
            p.contar_observacao().unwrap();
        }
        p.marcar_tentativa(40).unwrap();
        assert!(!p.devida(40));
        for _ in 0..39 {
            p.contar_observacao().unwrap();
        }
        assert!(!p.devida(40));
        p.contar_observacao().unwrap();
        assert!(p.devida(40));
        p.gravar_consolidado(&Consolidado {
            instante: 1,
            id: "memoria/p0/9".into(),
            contagem: 80,
            paginas: vec![],
        })
        .unwrap();
        assert!(!p.devida(40), "a consolidação à mão move a base");
    }

    /// C6: a segunda trava da mesma sessão não é concedida enquanto a primeira vive, e é solta ao soltar a primeira.
    #[test]
    fn c6_uma_trava_por_sessao() {
        let p = progresso("trava");
        assert!(!p.em_andamento());
        let primeira = p.travar(false).unwrap();
        assert!(primeira.is_some());
        assert!(p.em_andamento());
        assert!(p.travar(false).unwrap().is_none());
        assert!(p.em_andamento());
        drop(primeira);
        assert!(!p.em_andamento());
        assert!(p.travar(false).unwrap().is_some());
    }

    /// A rodada final espera a em andamento; a periódica tolera quem só olha a trava e desiste de quem a segura.
    #[test]
    fn c6_c11_travar_esperando_e_travar_com_tentativas() {
        let p = progresso("trava-espera");
        let segura = p.travar(false).unwrap().unwrap();
        let solta = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(segura);
        });
        let inicio = std::time::Instant::now();
        let esperada = p.travar(true).unwrap();
        assert!(esperada.is_some());
        assert!(inicio.elapsed() >= std::time::Duration::from_millis(200));
        solta.join().unwrap();
        drop(esperada);

        // Quem só olha segura a trava por um instante: as tentativas passam por ele.
        let olhando = p.travar(false).unwrap().unwrap();
        let solta = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            drop(olhando);
        });
        assert!(p.travar(false).unwrap().is_some());
        solta.join().unwrap();
    }

    #[test]
    fn o_consolidado_vai_e_volta_e_o_id_se_le() {
        let p = progresso("consolidado");
        assert_eq!(p.consolidado(), None);
        assert_eq!(p.tem_observacoes_novas(), None);
        let c = Consolidado {
            instante: 123,
            id: "memoria/p0/220".into(),
            contagem: 5,
            paginas: vec!["notas/x".into()],
        };
        p.gravar_consolidado(&c).unwrap();
        assert_eq!(p.consolidado(), Some(c));
        for _ in 0..5 {
            p.contar_observacao().unwrap();
        }
        assert_eq!(p.tem_observacoes_novas(), Some(false));
        p.contar_observacao().unwrap();
        assert_eq!(p.tem_observacoes_novas(), Some(true));
        assert_eq!(posicao_do_id("memoria/p0/220"), Some(("memoria/p0", 220)));
        assert_eq!(posicao_do_id("sem-barra"), None);
    }
}
