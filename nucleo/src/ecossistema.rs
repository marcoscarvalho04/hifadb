//! Fontes, domínio e roteamento por entidade (ARQUITETURA.md, seção 3.1; conformidade/LEIAME.md).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::acontecimento::{Acontecimento, Decisao, Entrada, Recusa};
use crate::dominio::Dominio;
use crate::particao::Particao;
use crate::regras::decidir;
use crate::valor::Valor;

pub type Relogio = Box<dyn FnMut() -> i64>;

/// Parâmetros físicos do ecossistema, que não mudam o comportamento observável.
#[derive(Clone, Debug)]
pub struct Opcoes {
    /// Entradas por segmento do registro, antes de ele ser fechado (ARQUITETURA 4.2).
    pub limite_de_segmento: usize,
    /// Índices de segmentos fechados guardados em memória por partição (spec 10).
    pub indices_em_memoria: usize,
    /// Armazenamento frio, para onde descem os segmentos antigos do registro (ARQUITETURA 10; spec 22).
    pub frio: Option<PathBuf>,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes {
            limite_de_segmento: 100_000,
            indices_em_memoria: 64,
            frio: None,
        }
    }
}

/// `reserva:R1@cartao:4411` fica junto de `cartao:4411` (ARQUITETURA 3.5, âncora e agrupamento).
pub fn chave_de_agrupamento(entidade: &str) -> &str {
    entidade.rsplit('@').next().unwrap_or(entidade)
}

/// CRC-32 (IEEE) da chave de agrupamento: a mesma entidade cai sempre na mesma partição.
pub fn indice_da_particao(entidade: &str, total: u32) -> u32 {
    crc32fast::hash(chave_de_agrupamento(entidade).as_bytes()) % total
}

/// As partições a que o acontecimento faz pedidos: a da âncora de cada tipo pedido, na fonte dele (spec 39). `None` é
/// o pedido cuja partição não se sabe: sem a entidade da âncora, ou a uma fonte sem partições neste ecossistema.
pub fn particoes_dos_pedidos(
    dominio: &Dominio,
    totais: &BTreeMap<String, u32>,
    acontecimento: &Acontecimento,
) -> Vec<Option<(String, u32)>> {
    let Some(tipo) = dominio.tipos.get(&acontecimento.tipo) else {
        return Vec::new();
    };
    tipo.pedidos
        .iter()
        .map(|pedido| {
            let alvo = dominio.tipos.get(&pedido.tipo)?;
            let origem = pedido.papeis.get(&alvo.ancora)?;
            let entidade = acontecimento.papeis.get(origem)?;
            let total = totais.get(&alvo.fonte).copied().filter(|t| *t > 0)?;
            Some((alvo.fonte.clone(), indice_da_particao(entidade, total)))
        })
        .collect()
}

/// A partição dona de um acontecimento: a da âncora dele, na fonte do tipo. Sem tipo conhecido ou sem âncora, nenhuma
/// partição é dona, e volta a recusa, decidida sem ler estado nem tocar partição.
pub fn particao_do_acontecimento(
    dominio: &Dominio,
    totais: &BTreeMap<String, u32>,
    acontecimento: &Acontecimento,
) -> Result<(String, u32), Box<Decisao>> {
    let recusa = |regra: &str, motivo: &str, campo: &str, valor: &str| {
        let mut detalhes = Map::new();
        detalhes.insert(campo.into(), Value::String(valor.into()));
        Box::new(Decisao::Recusada(Recusa {
            regra: regra.into(),
            versao: 0,
            motivo: motivo.into(),
            detalhes,
        }))
    };
    let Some(tipo) = dominio.tipos.get(&acontecimento.tipo) else {
        return Err(recusa(
            "tipo_desconhecido",
            "o domínio não declara este tipo de acontecimento",
            "tipo",
            &acontecimento.tipo,
        ));
    };
    let Some(ancora) = acontecimento.papeis.get(&tipo.ancora) else {
        // Sem a âncora, a recusa é a que a decisão daria (permissão, papéis ausentes), decidida sem ler estado.
        let decisao = decidir(dominio, tipo, acontecimento, |_, _| None, |_| false);
        return Err(match decisao {
            Decisao::Recusada(_) => Box::new(decisao),
            Decisao::Aceita { .. } => recusa(
                "ancora_ausente",
                "falta o papel da âncora",
                "ancora",
                &tipo.ancora,
            ),
        });
    };
    match totais.get(&tipo.fonte).copied() {
        Some(total) if total > 0 => Ok((tipo.fonte.clone(), indice_da_particao(ancora, total))),
        _ => Err(recusa(
            "fonte_sem_particoes",
            "a fonte do tipo não tem partições neste ecossistema",
            "fonte",
            &tipo.fonte,
        )),
    }
}

pub struct Ecossistema {
    pub dominio: Dominio,
    diretorio: PathBuf,
    total: BTreeMap<String, u32>,
    /// Em ordem de (fonte, índice): a ordem em que os prazos são processados.
    particoes: BTreeMap<(String, u32), Particao>,
    relogio: Relogio,
    opcoes: Opcoes,
}

impl Ecossistema {
    /// Abre todas as partições de cada fonte, reconstruindo cada uma a partir do próprio registro.
    pub fn abrir(
        diretorio: &Path,
        dominio: Dominio,
        particoes_por_fonte: BTreeMap<String, u32>,
        relogio: Relogio,
        opcoes: Opcoes,
    ) -> io::Result<Self> {
        let todas = particoes_por_fonte
            .iter()
            .flat_map(|(fonte, &total)| (0..total).map(move |i| (fonte.clone(), i)))
            .collect();
        Self::abrir_parte(
            diretorio,
            dominio,
            particoes_por_fonte,
            &todas,
            relogio,
            opcoes,
        )
    }

    /// Abre só as partições `locais`; as outras ficam em outros nós (spec 25). O total de cada fonte continua o do
    /// ecossistema inteiro, para a mesma entidade cair na mesma partição em qualquer nó.
    pub fn abrir_parte(
        diretorio: &Path,
        dominio: Dominio,
        particoes_por_fonte: BTreeMap<String, u32>,
        locais: &BTreeSet<(String, u32)>,
        relogio: Relogio,
        opcoes: Opcoes,
    ) -> io::Result<Self> {
        let mut particoes = BTreeMap::new();
        for (fonte, &total) in &particoes_por_fonte {
            for indice in 0..total {
                if !locais.contains(&(fonte.clone(), indice)) {
                    continue;
                }
                let base = diretorio.join(fonte).join(format!("p{indice}"));
                let particao =
                    Particao::abrir(&dominio, fonte, indice, total, base, opcoes.clone())?;
                particoes.insert((fonte.clone(), indice), particao);
            }
        }
        Ok(Ecossistema {
            dominio,
            diretorio: diretorio.to_path_buf(),
            total: particoes_por_fonte,
            particoes,
            relogio,
            opcoes,
        })
    }

    /// Abre uma partição com o ecossistema aberto, do que estiver no disco: a que chega de outro nó (spec 38). Já
    /// aberta, nada muda.
    pub fn abrir_particao(&mut self, fonte: &str, indice: u32) -> io::Result<()> {
        let chave = (fonte.to_string(), indice);
        if self.particoes.contains_key(&chave) {
            return Ok(());
        }
        let total = self
            .total
            .get(fonte)
            .copied()
            .filter(|t| indice < *t)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("partição desconhecida: {fonte}/p{indice}"),
                )
            })?;
        let base = self.diretorio.join(fonte).join(format!("p{indice}"));
        let particao = Particao::abrir(
            &self.dominio,
            fonte,
            indice,
            total,
            base,
            self.opcoes.clone(),
        )?;
        self.particoes.insert(chave, particao);
        Ok(())
    }

    /// Fecha uma partição que passou a outro nó (spec 38). Os arquivos ficam no disco.
    pub fn fechar_particao(&mut self, fonte: &str, indice: u32) {
        self.particoes.remove(&(fonte.to_string(), indice));
    }

    pub fn diretorio(&self) -> &Path {
        &self.diretorio
    }

    /// Se a partição está aberta aqui (e não em outro nó).
    pub fn tem_particao(&self, fonte: &str, indice: u32) -> bool {
        self.particoes.contains_key(&(fonte.to_string(), indice))
    }

    pub fn particao(&self, fonte: &str, indice: u32) -> &Particao {
        &self.particoes[&(fonte.to_string(), indice)]
    }

    /// Quantas partições a fonte tem; 0 se ela não existe neste ecossistema.
    pub fn particoes_da_fonte(&self, fonte: &str) -> u32 {
        self.total.get(fonte).copied().unwrap_or(0)
    }

    pub fn particao_de(&self, fonte: &str, entidade: &str) -> &Particao {
        self.particao(fonte, indice_da_particao(entidade, self.total[fonte]))
    }

    /// Aplica entradas decididas por outro decisor, cada uma na partição que o id dela diz (spec 23). Devolve quantas
    /// eram novas.
    pub fn replicar(&mut self, entradas: &[Entrada]) -> io::Result<u64> {
        let mut por_particao: BTreeMap<(String, u32), Vec<Entrada>> = BTreeMap::new();
        for entrada in entradas {
            let chave = entrada
                .id
                .split_once("/p")
                .and_then(|(fonte, resto)| {
                    let (indice, _) = resto.split_once('/')?;
                    Some((fonte.to_string(), indice.parse::<u32>().ok()?))
                })
                .filter(|chave| self.particoes.contains_key(chave))
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("id sem partição conhecida: {}", entrada.id),
                    )
                })?;
            por_particao.entry(chave).or_default().push(entrada.clone());
        }
        let mut novas = 0;
        for (chave, entradas) in por_particao {
            let particao = self.particoes.get_mut(&chave).expect("conferida acima");
            novas += particao.replicar(&self.dominio, &entradas)?;
        }
        Ok(novas)
    }

    /// Desce para o frio os segmentos fechados de cada partição, menos os `manter` mais recentes (P17).
    pub fn descer(&mut self, manter: usize) -> io::Result<u64> {
        let mut descidos = 0;
        for particao in self.particoes.values_mut() {
            descidos += particao.descer(manter)?;
        }
        Ok(descidos)
    }

    pub fn particoes(&self) -> impl Iterator<Item = &Particao> {
        self.particoes.values()
    }

    pub fn escrever(&mut self, acontecimento: &Acontecimento) -> io::Result<Decisao> {
        let mut decisoes = self.escrever_lote(std::slice::from_ref(acontecimento))?;
        Ok(decisoes.pop().expect("uma decisão por acontecimento"))
    }

    /// Decide na ordem de entrada, lendo o relógio uma vez por aceito, e sincroniza uma vez cada partição tocada. Só
    /// devolve depois disso. Em erro, as partições tocadas voltam ao que está no disco; quem chamou repete com as
    /// mesmas chaves de idempotência (spec 09).
    pub fn escrever_lote(&mut self, acontecimentos: &[Acontecimento]) -> io::Result<Vec<Decisao>> {
        let mut tocadas = BTreeSet::new();
        let mut decisoes = Vec::with_capacity(acontecimentos.len());
        let mut erro = None;
        for acontecimento in acontecimentos {
            let chave = match particao_do_acontecimento(&self.dominio, &self.total, acontecimento) {
                Ok(chave) => chave,
                Err(recusa) => {
                    decisoes.push(*recusa);
                    continue;
                }
            };
            let Some(particao) = self.particoes.get_mut(&chave) else {
                erro = Some(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("a partição {}/p{} não está neste nó", chave.0, chave.1),
                ));
                break;
            };
            tocadas.insert(chave);
            match particao.gravar(&self.dominio, acontecimento, &mut self.relogio) {
                Ok(decisao) => decisoes.push(decisao),
                Err(e) => {
                    erro = Some(e);
                    break;
                }
            }
        }
        // Depois de um erro, cada partição tocada volta ao disco em vez de sincronizar o que tem.
        for chave in tocadas {
            let particao = self.particoes.get_mut(&chave).expect("tocada");
            let ate_aqui = match erro {
                Some(_) => Err(io::Error::other("lote interrompido")),
                None => Ok(()),
            };
            if let Err(e) = particao.concluir(&self.dominio, ate_aqui) {
                erro.get_or_insert(e);
            }
        }
        match erro {
            Some(e) => Err(e),
            None => Ok(decisoes),
        }
    }

    /// Simula na partição dona, que precisa estar neste nó.
    pub fn simular(&self, acontecimento: &Acontecimento) -> Decisao {
        match particao_do_acontecimento(&self.dominio, &self.total, acontecimento) {
            Ok(chave) => self.particoes[&chave].simular(&self.dominio, acontecimento),
            Err(recusa) => *recusa,
        }
    }

    /// Dispara os prazos vencidos de todas as partições. O relógio é lido uma vez por chamada.
    pub fn processar_prazos(&mut self) -> io::Result<Vec<Decisao>> {
        self.processar_prazos_exceto(&BTreeSet::new())
    }

    /// Como `processar_prazos`, sem as partições `fora`: as que este nó tem e não decide, como a que chega de outro
    /// nó (spec 38).
    pub fn processar_prazos_exceto(
        &mut self,
        fora: &BTreeSet<(String, u32)>,
    ) -> io::Result<Vec<Decisao>> {
        let agora = (self.relogio)();
        let mut decisoes = Vec::new();
        for (chave, particao) in self.particoes.iter_mut() {
            if fora.contains(chave) {
                continue;
            }
            decisoes.extend(particao.processar_prazos(&self.dominio, agora, &mut self.relogio)?);
        }
        Ok(decisoes)
    }

    /// Grava a fotografia de todas as partições.
    pub fn fotografar(&mut self) -> io::Result<()> {
        self.particoes
            .values_mut()
            .try_for_each(Particao::fotografar)
    }

    /// A entrada de um acontecimento pelo id (`fonte/p<i>/<posição>`), lida da partição dona: o sentido de ida.
    pub fn entrada(&self, id: &str) -> io::Result<Option<Entrada>> {
        let mut partes = id.split('/');
        let (Some(fonte), Some(particao)) = (partes.next(), partes.next()) else {
            return Ok(None);
        };
        let Some(indice) = particao.strip_prefix('p').and_then(|i| i.parse().ok()) else {
            return Ok(None);
        };
        match self.particoes.get(&(fonte.to_string(), indice)) {
            Some(particao) => particao.entrada(id),
            None => Ok(None),
        }
    }

    /// O acontecimento que produziu o valor vigente de (entidade, relação).
    pub fn por_que(&self, entidade: &str, relacao: &str) -> io::Result<Option<Entrada>> {
        let dona = &self.dominio.relacoes[relacao].dona;
        self.particao_de(dona, entidade).por_que(entidade, relacao)
    }

    /// Lê na partição da entidade dentro da fonte dona da relação.
    pub fn ler(&self, entidade: &str, relacao: &str) -> Option<Valor> {
        let dona = &self.dominio.relacoes[relacao].dona;
        self.particao_de(dona, entidade).ler(entidade, relacao)
    }

    pub fn ler_em(
        &self,
        entidade: &str,
        relacao: &str,
        instante: i64,
    ) -> io::Result<Option<Valor>> {
        let dona = &self.dominio.relacoes[relacao].dona;
        self.particao_de(dona, entidade)
            .ler_em(entidade, relacao, instante)
    }
}
