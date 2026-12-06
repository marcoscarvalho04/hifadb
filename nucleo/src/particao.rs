//! Uma partição: decisor único, estado vigente em memória, registro em segmentos (ARQUITETURA.md, 3 e 4).
//!
//! Em memória fica só o que é quente: o valor vigente de cada par, os prazos pendentes, as chaves de idempotência
//! e o segmento aberto. Histórico, ligações e origem dos valores são lidos dos segmentos.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::PathBuf;

use crate::acontecimento::{Acontecimento, Decisao, Entrada};
use crate::dominio::Dominio;
use crate::ecossistema::{Opcoes, indice_da_particao};
use crate::fotografia::{ChaveAceita, Fotografia, PrazoPendente, ValorVigente};
use crate::regras::decidir;
use crate::segmentos::{Segmentos, posicao_do_id};
use crate::valor::Valor;

struct Vigente {
    valor: Valor,
    instante: i64,
    acontecimento: String,
}

/// Uma decisão lembrada pela chave. Recusas ficam só em memória (`instante` vazio); aceitas vão para a fotografia.
struct Lembrada {
    decisao: Decisao,
    instante: Option<i64>,
}

/// O que a partição guarda em memória, para observação (spec 04, C10).
#[derive(Debug, PartialEq, Eq)]
pub struct Memoria {
    pub pares: usize,
    pub entradas_do_segmento_aberto: usize,
    pub chaves: usize,
    pub prazos: usize,
    /// Índices de segmentos fechados em memória (spec 10, C6).
    pub indices: usize,
}

pub struct Particao {
    pub fonte: String,
    pub indice: u32,
    total: u32,
    base: PathBuf,
    opcoes: Opcoes,
    caminho_da_fotografia: PathBuf,
    segmentos: Segmentos,
    estado: HashMap<(String, String), Vigente>,
    idempotencia: HashMap<String, Lembrada>,
    prazos: Vec<PrazoPendente>,
    proximo_prazo: u64,
    ultimo_instante: i64,
    janela_de_idempotencia: Option<i64>,
    /// Quantas entradas do registro foram aplicadas ao abrir (spec 04, C2).
    pub aplicadas_na_recuperacao: u64,
}

impl Particao {
    /// Abre a partição: carrega a fotografia válida, se houver, e aplica só o registro depois dela, sem decidir de
    /// novo. Sem fotografia válida, aplica o registro inteiro.
    pub fn abrir(
        dominio: &Dominio,
        fonte: &str,
        indice: u32,
        total: u32,
        base: PathBuf,
        opcoes: Opcoes,
    ) -> io::Result<Self> {
        let frio = opcoes
            .frio
            .as_ref()
            .map(|f| f.join(fonte).join(format!("p{indice}")));
        let segmentos = Segmentos::abrir(
            base.clone(),
            frio,
            opcoes.limite_de_segmento,
            opcoes.indices_em_memoria,
        )?;
        let caminho_da_fotografia = base.with_extension("fotografia.json");
        let mut particao = Particao {
            fonte: fonte.into(),
            indice,
            total,
            base,
            opcoes,
            caminho_da_fotografia,
            segmentos,
            estado: HashMap::new(),
            idempotencia: HashMap::new(),
            prazos: Vec::new(),
            proximo_prazo: 0,
            ultimo_instante: 0,
            janela_de_idempotencia: dominio
                .fontes
                .get(fonte)
                .and_then(|f| f.janela_de_idempotencia),
            aplicadas_na_recuperacao: 0,
        };
        let total_no_registro = particao.segmentos.total();
        let posicao = match Fotografia::ler(
            &particao.caminho_da_fotografia,
            fonte,
            indice,
            total_no_registro,
        ) {
            Some(fotografia) => particao.restaurar(fotografia),
            None => 0,
        };
        for entrada in particao.segmentos.desde(posicao)? {
            particao.aplicar(dominio, &entrada);
            particao.aplicadas_na_recuperacao += 1;
        }
        particao.segmentos.segmentos_lidos.set(0);
        Ok(particao)
    }

    fn restaurar(&mut self, fotografia: Fotografia) -> u64 {
        for v in fotografia.estado {
            let vigente = Vigente {
                valor: v.valor,
                instante: v.instante,
                acontecimento: v.acontecimento,
            };
            self.estado.insert((v.entidade, v.relacao), vigente);
        }
        for c in fotografia.chaves {
            let decisao = Decisao::Aceita {
                id: Some(c.acontecimento),
                efeitos: c.efeitos,
            };
            self.idempotencia.insert(
                c.chave,
                Lembrada {
                    decisao,
                    instante: Some(c.instante),
                },
            );
        }
        self.prazos = fotografia.prazos;
        self.proximo_prazo = fotografia.proximo_prazo;
        self.ultimo_instante = fotografia.ultimo_instante;
        fotografia.posicao
    }

    /// Grava a fotografia do que é quente agora. Chaves fora da janela saem da fotografia e da memória.
    pub fn fotografar(&mut self) -> io::Result<()> {
        if let Some(janela) = self.janela_de_idempotencia {
            let limite = self.ultimo_instante - janela;
            self.idempotencia
                .retain(|_, l| l.instante.is_none_or(|i| i >= limite));
        }
        let estado = self
            .estado
            .iter()
            .map(|((entidade, relacao), v)| ValorVigente {
                entidade: entidade.clone(),
                relacao: relacao.clone(),
                valor: v.valor.clone(),
                instante: v.instante,
                acontecimento: v.acontecimento.clone(),
            })
            .collect();
        let chaves = self
            .idempotencia
            .iter()
            .filter_map(|(chave, l)| match (&l.decisao, l.instante) {
                (
                    Decisao::Aceita {
                        id: Some(id),
                        efeitos,
                    },
                    Some(instante),
                ) => Some(ChaveAceita {
                    chave: chave.clone(),
                    acontecimento: id.clone(),
                    instante,
                    efeitos: efeitos.clone(),
                }),
                _ => None,
            })
            .collect();
        Fotografia {
            fonte: self.fonte.clone(),
            indice: self.indice,
            posicao: self.segmentos.total(),
            ultimo_instante: self.ultimo_instante,
            estado,
            prazos: self.prazos.clone(),
            proximo_prazo: self.proximo_prazo,
            chaves,
        }
        .gravar(&self.caminho_da_fotografia)
    }

    pub fn caminho_da_fotografia(&self) -> &PathBuf {
        &self.caminho_da_fotografia
    }

    // ---------- leitura (superfície) ----------

    pub fn ler(&self, entidade: &str, relacao: &str) -> Option<Valor> {
        self.vigente(entidade, relacao).map(|v| v.valor.clone())
    }

    /// O valor vigente em `instante`: o da memória se ele já valia; senão, o dos segmentos.
    pub fn ler_em(
        &self,
        entidade: &str,
        relacao: &str,
        instante: i64,
    ) -> io::Result<Option<Valor>> {
        match self.vigente(entidade, relacao) {
            None => Ok(None),
            Some(v) if v.instante <= instante => Ok(Some(v.valor.clone())),
            Some(_) => self.segmentos.valor_em(entidade, relacao, instante),
        }
    }

    /// O acontecimento que produziu o valor vigente.
    pub fn origem_de(&self, entidade: &str, relacao: &str) -> Option<&str> {
        self.vigente(entidade, relacao)
            .map(|v| v.acontecimento.as_str())
    }

    /// A entrada do acontecimento que produziu o valor vigente.
    pub fn por_que(&self, entidade: &str, relacao: &str) -> io::Result<Option<Entrada>> {
        match self.origem_de(entidade, relacao) {
            Some(id) => self.entrada(id),
            None => Ok(None),
        }
    }

    pub fn entrada(&self, acontecimento_id: &str) -> io::Result<Option<Entrada>> {
        self.segmentos.entrada(posicao_do_id(acontecimento_id))
    }

    pub fn ligacoes_de(&self, acontecimento_id: &str) -> io::Result<BTreeMap<String, String>> {
        Ok(self
            .entrada(acontecimento_id)?
            .map(|e| e.ligacoes())
            .unwrap_or_default())
    }

    /// O fluxo da partição: as entradas depois de `posicao`, em ordem.
    pub fn desde(&self, posicao: u64) -> io::Result<Vec<Entrada>> {
        self.segmentos.desde(posicao)
    }

    /// Até `maximo` entradas depois de `posicao`, em ordem (spec 11).
    pub fn trecho(&self, posicao: u64, maximo: usize) -> io::Result<Vec<Entrada>> {
        self.segmentos.trecho(posicao, maximo)
    }

    /// Desce para o frio os segmentos fechados, menos os `manter` mais recentes (spec 22).
    pub fn descer(&mut self, manter: usize) -> io::Result<u64> {
        self.segmentos.descer(manter)
    }

    /// Quantos arquivos frios as leituras abriram (spec 22).
    pub fn frios_lidos(&self) -> u64 {
        self.segmentos.frios_lidos.get()
    }

    pub fn total(&self) -> u64 {
        self.segmentos.total()
    }

    pub fn ultima(&self) -> Option<&Entrada> {
        self.segmentos.ultima()
    }

    pub fn segmentos_lidos(&self) -> u64 {
        self.segmentos.segmentos_lidos.get()
    }

    /// Quantos índices de segmento fechado esta partição leu do disco desde que foi aberta (spec 10).
    pub fn indices_lidos(&self) -> u64 {
        self.segmentos.indices_lidos.get()
    }

    pub fn memoria(&self) -> Memoria {
        Memoria {
            pares: self.estado.len(),
            entradas_do_segmento_aberto: self.segmentos.entradas_em_memoria(),
            chaves: self.idempotencia.len(),
            prazos: self.prazos.len(),
            indices: self.segmentos.indices_em_memoria(),
        }
    }

    fn vigente(&self, entidade: &str, relacao: &str) -> Option<&Vigente> {
        self.estado
            .get(&(entidade.to_string(), relacao.to_string()))
    }

    // ---------- escrita ----------

    /// A decisão já tomada para esta chave de idempotência, se a partição ainda a lembra.
    pub fn decisao_lembrada(&self, chave: &str) -> Option<&Decisao> {
        self.idempotencia.get(chave).map(|l| &l.decisao)
    }

    pub fn simular(&self, dominio: &Dominio, acontecimento: &Acontecimento) -> Decisao {
        if let Some(lembrada) = acontecimento
            .chave
            .as_ref()
            .and_then(|c| self.idempotencia.get(c))
        {
            return lembrada.decisao.clone();
        }
        self.decidir(dominio, acontecimento)
    }

    /// Um lote de um acontecimento: só devolve "aceita" depois de a entrada estar sincronizada com o disco.
    pub fn escrever(
        &mut self,
        dominio: &Dominio,
        acontecimento: &Acontecimento,
        relogio: &mut dyn FnMut() -> i64,
    ) -> io::Result<Decisao> {
        let mut decisoes =
            self.escrever_lote(dominio, std::slice::from_ref(acontecimento), relogio)?;
        Ok(decisoes.pop().expect("uma decisão por acontecimento"))
    }

    /// Decide em ordem, cada um vendo os efeitos dos anteriores; uma sincronização no fim (spec 09).
    pub fn escrever_lote(
        &mut self,
        dominio: &Dominio,
        acontecimentos: &[Acontecimento],
        relogio: &mut dyn FnMut() -> i64,
    ) -> io::Result<Vec<Decisao>> {
        let gravadas = acontecimentos
            .iter()
            .map(|a| self.gravar(dominio, a, relogio))
            .collect::<io::Result<Vec<Decisao>>>();
        let decisoes = self.concluir(dominio, gravadas)?;
        Ok(decisoes)
    }

    /// Fecha um lote: sincroniza o que foi gravado. Se o lote ou a sincronização falhou, a partição volta ao que está
    /// no disco, para a memória nunca mostrar o que não é verdade.
    pub(crate) fn concluir<T>(
        &mut self,
        dominio: &Dominio,
        resultado: io::Result<T>,
    ) -> io::Result<T> {
        match resultado.and_then(|r| self.segmentos.sincronizar().map(|()| r)) {
            Ok(r) => Ok(r),
            Err(erro) => {
                self.reconstituir(dominio)?;
                Err(erro)
            }
        }
    }

    fn reconstituir(&mut self, dominio: &Dominio) -> io::Result<()> {
        self.segmentos.descartar_nao_sincronizado()?;
        *self = Particao::abrir(
            dominio,
            &self.fonte,
            self.indice,
            self.total,
            self.base.clone(),
            self.opcoes.clone(),
        )?;
        Ok(())
    }

    /// Quantas vezes o registro desta partição foi sincronizado com o disco desde que ela foi aberta.
    pub fn sincronizacoes(&self) -> u64 {
        self.segmentos.sincronizacoes
    }

    /// Decide e acrescenta ao registro, sem sincronizar. Só `concluir` torna o lote verdade.
    pub(crate) fn gravar(
        &mut self,
        dominio: &Dominio,
        acontecimento: &Acontecimento,
        relogio: &mut dyn FnMut() -> i64,
    ) -> io::Result<Decisao> {
        if let Some(lembrada) = acontecimento
            .chave
            .as_ref()
            .and_then(|c| self.idempotencia.get(c))
        {
            return Ok(lembrada.decisao.clone());
        }
        let mut decisao = self.decidir(dominio, acontecimento);
        if let Decisao::Aceita { id, efeitos } = &mut decisao {
            let tipo = &dominio.tipos[&acontecimento.tipo];
            let entrada = Entrada {
                id: format!(
                    "{}/p{}/{}",
                    self.fonte,
                    self.indice,
                    self.segmentos.total() + 1
                ),
                tipo: acontecimento.tipo.clone(),
                versao_tipo: tipo.versao,
                fonte: self.fonte.clone(),
                papeis: acontecimento.papeis.clone(),
                dados: acontecimento.dados.clone(),
                autor: acontecimento.autor.clone(),
                proposito: acontecimento.proposito.clone(),
                chave: acontecimento.chave.clone(),
                instante: relogio(),
                sensibilidade: tipo.sensibilidade.clone(),
                efeitos: efeitos.clone(),
            };
            self.segmentos.acrescentar(&entrada)?;
            *id = Some(entrada.id.clone());
            self.aplicar(dominio, &entrada);
        } else if let Some(chave) = &acontecimento.chave {
            self.idempotencia.insert(
                chave.clone(),
                Lembrada {
                    decisao: decisao.clone(),
                    instante: None,
                },
            );
        }
        Ok(decisao)
    }

    /// Gera, como acontecimentos da própria fonte, os prazos vencidos até `agora`.
    pub fn processar_prazos(
        &mut self,
        dominio: &Dominio,
        agora: i64,
        relogio: &mut dyn FnMut() -> i64,
    ) -> io::Result<Vec<Decisao>> {
        let (mut vencidos, pendentes): (Vec<PrazoPendente>, Vec<PrazoPendente>) =
            std::mem::take(&mut self.prazos)
                .into_iter()
                .partition(|p| p.vence_em <= agora);
        self.prazos = pendentes;
        vencidos.sort_by_key(|p| (p.vence_em, p.ordem));
        vencidos
            .iter()
            .map(|p| self.escrever(dominio, &p.acontecimento, relogio))
            .collect()
    }

    // ---------- interno ----------

    fn decidir(&self, dominio: &Dominio, acontecimento: &Acontecimento) -> Decisao {
        let tipo = &dominio.tipos[&acontecimento.tipo];
        let (indice, total) = (self.indice, self.total);
        decidir(
            dominio,
            tipo,
            acontecimento,
            |entidade, relacao| self.ler(entidade, relacao),
            |entidade| indice_da_particao(entidade, total) == indice,
        )
    }

    /// Acrescenta e aplica entradas decididas por outro decisor, como na recuperação, e sincroniza antes de devolver
    /// (spec 23). Uma entrada que a partição já tem é pulada; uma que pula posição é erro, e nada depois dela entra.
    pub fn replicar(&mut self, dominio: &Dominio, entradas: &[Entrada]) -> io::Result<u64> {
        let prefixo = format!("{}/p{}/", self.fonte, self.indice);
        let mut novas = 0;
        let mut erro = None;
        for entrada in entradas {
            if !entrada.id.starts_with(&prefixo) {
                erro = Some(format!("{} não é desta partição ({prefixo})", entrada.id));
                break;
            }
            let posicao = posicao_do_id(&entrada.id);
            let total = self.segmentos.total();
            if posicao <= total {
                continue;
            }
            if posicao != total + 1 {
                erro = Some(format!(
                    "lacuna: a partição tem {total} e chegou {}",
                    entrada.id
                ));
                break;
            }
            self.segmentos.acrescentar(entrada)?;
            self.aplicar(dominio, entrada);
            novas += 1;
        }
        self.segmentos.sincronizar()?;
        match erro {
            Some(motivo) => Err(io::Error::new(io::ErrorKind::InvalidData, motivo)),
            None => Ok(novas),
        }
    }

    /// Aplica os efeitos registrados. A recuperação usa o mesmo caminho, sem decidir de novo.
    fn aplicar(&mut self, dominio: &Dominio, entrada: &Entrada) {
        for (entidade, relacao, valor) in &entrada.efeitos {
            let vigente = Vigente {
                valor: valor.clone(),
                instante: entrada.instante,
                acontecimento: entrada.id.clone(),
            };
            self.estado
                .insert((entidade.clone(), relacao.clone()), vigente);
        }
        if let Some(chave) = &entrada.chave {
            let decisao = Decisao::Aceita {
                id: Some(entrada.id.clone()),
                efeitos: entrada.efeitos.clone(),
            };
            self.idempotencia.insert(
                chave.clone(),
                Lembrada {
                    decisao,
                    instante: Some(entrada.instante),
                },
            );
        }
        self.ultimo_instante = self.ultimo_instante.max(entrada.instante);
        self.agendar_prazo(dominio, entrada);
    }

    fn agendar_prazo(&mut self, dominio: &Dominio, entrada: &Entrada) {
        let tipo = &dominio.tipos[&entrada.tipo];
        let (Some(campo), Some(ao_vencer)) = (&tipo.prazo_campo, &tipo.ao_vencer) else {
            return;
        };
        let Some(Valor::Quantia { q: duracao, .. }) = entrada.dados.get(campo) else {
            return;
        };
        self.prazos.push(PrazoPendente {
            vence_em: entrada.instante + duracao,
            ordem: self.proximo_prazo,
            acontecimento: Acontecimento {
                tipo: ao_vencer.clone(),
                papeis: entrada.papeis.clone(),
                dados: entrada.dados.clone(),
                autor: format!("fonte:{}", self.fonte),
                proposito: "vencimento_de_prazo".into(),
                chave: None,
            },
        });
        self.proximo_prazo += 1;
    }
}
