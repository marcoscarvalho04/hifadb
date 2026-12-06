//! O registro de uma partição em segmentos (ARQUITETURA.md, 4.2).
//!
//! O segmento aberto fica em `<base>.jsonl` e recebe as escritas. Ao atingir o limite, ele é fechado: ganha um índice
//! e é movido para `<base>/<primeira posição>.jsonl`. Segmentos fechados são imutáveis. Só o aberto fica em memória,
//! e ele tem tamanho limitado.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::acontecimento::Entrada;
use crate::valor::Valor;

/// Uma mudança de um par (entidade, relação) dentro de um segmento: (instante, posição, valor novo).
type Mudanca = (i64, u64, Valor);

/// O índice de um segmento fechado, gravado ao lado dele.
#[derive(Serialize, Deserialize)]
struct Indice {
    primeira: u64,
    quantidade: u64,
    /// Byte de início de cada entrada, na ordem das posições.
    deslocamentos: Vec<u64>,
    /// entidade -> relação -> mudanças em ordem de instante.
    pares: BTreeMap<String, BTreeMap<String, Vec<Mudanca>>>,
}

impl Indice {
    /// Menor e maior instante entre as mudanças; `None` se o segmento não muda nenhum par.
    fn faixa(&self) -> Option<(i64, i64)> {
        let instantes = self
            .pares
            .values()
            .flat_map(|r| r.values())
            .flatten()
            .map(|m| m.0);
        instantes.fold(None, |f, i| match f {
            None => Some((i, i)),
            Some((menor, maior)) => Some((menor.min(i), maior.max(i))),
        })
    }

    fn de(primeira: u64, entradas: &[Entrada], deslocamentos: &[u64]) -> Indice {
        let mut pares: BTreeMap<String, BTreeMap<String, Vec<Mudanca>>> = BTreeMap::new();
        for (i, entrada) in entradas.iter().enumerate() {
            for (entidade, relacao, valor) in &entrada.efeitos {
                pares
                    .entry(entidade.clone())
                    .or_default()
                    .entry(relacao.clone())
                    .or_default()
                    .push((entrada.instante, primeira + i as u64, valor.clone()));
            }
        }
        Indice {
            primeira,
            quantidade: entradas.len() as u64,
            deslocamentos: deslocamentos.to_vec(),
            pares,
        }
    }
}

/// Os índices de segmentos fechados usados há pouco, com limite; sai o de uso menos recente (spec 10).
struct Cache {
    limite: usize,
    indices: HashMap<u64, Rc<Indice>>,
    /// Do uso menos recente ao mais recente, pela primeira posição do segmento.
    uso: VecDeque<u64>,
    /// Aprendida ao carregar ou fechar um segmento; fica mesmo depois de o índice sair do cache.
    faixas: HashMap<u64, Option<(i64, i64)>>,
}

impl Cache {
    fn pegar(&mut self, primeira: u64) -> Option<Rc<Indice>> {
        let indice = self.indices.get(&primeira).cloned()?;
        self.uso.retain(|p| *p != primeira);
        self.uso.push_back(primeira);
        Some(indice)
    }

    fn guardar(&mut self, primeira: u64, indice: Rc<Indice>) {
        self.faixas.insert(primeira, indice.faixa());
        if self.limite == 0 {
            return;
        }
        while self.indices.len() >= self.limite {
            let Some(velho) = self.uso.pop_front() else {
                break;
            };
            self.indices.remove(&velho);
        }
        self.indices.insert(primeira, indice);
        self.uso.push_back(primeira);
    }
}

#[derive(Clone, Copy)]
struct Fechado {
    primeira: u64,
    quantidade: u64,
    /// O segmento está no armazenamento frio (spec 22).
    frio: bool,
}

impl Fechado {
    fn ultima(&self) -> u64 {
        self.primeira + self.quantidade - 1
    }
}

pub struct Segmentos {
    base: PathBuf,
    /// Onde ficam os segmentos que desceram; `None` sem armazenamento frio.
    frio: Option<PathBuf>,
    limite: usize,
    fechados: Vec<Fechado>,
    aberto: Vec<Entrada>,
    deslocamentos_abertos: Vec<u64>,
    bytes_abertos: u64,
    /// Bytes do segmento aberto que já estão sincronizados com o disco; o resto foi escrito e ainda não é verdade.
    bytes_sincronizados: u64,
    primeira_aberta: u64,
    arquivo: Option<File>,
    ultima: Option<Entrada>,
    /// Quantos arquivos de segmento fechado foram lidos (para observação: spec 04, C13).
    pub segmentos_lidos: Cell<u64>,
    /// Quantos índices de segmento fechado foram lidos do disco (spec 10).
    pub indices_lidos: Cell<u64>,
    /// Quantos arquivos frios (segmento ou índice) foram abertos (spec 22).
    pub frios_lidos: Cell<u64>,
    cache: RefCell<Cache>,
    /// Quantas vezes o registro foi sincronizado com o disco (spec 09, C5–C7).
    pub sincronizacoes: u64,
}

/// Os nomes `.jsonl` de uma pasta, se ela existe.
fn nomes_de_segmentos(pasta: &Path) -> io::Result<Vec<String>> {
    if !pasta.is_dir() {
        return Ok(Vec::new());
    }
    Ok(fs::read_dir(pasta)?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".jsonl"))
        .collect())
}

/// Apagar o que já não existe não é erro.
fn ausente(e: io::Error) -> io::Result<()> {
    if e.kind() == io::ErrorKind::NotFound {
        Ok(())
    } else {
        Err(e)
    }
}

fn nome(primeira: u64) -> String {
    format!("{primeira:020}")
}

/// Lê um arquivo JSONL, com o byte de início de cada entrada.
fn ler_com_deslocamentos(caminho: &Path) -> io::Result<(Vec<Entrada>, Vec<u64>, u64)> {
    let mut leitor = BufReader::new(File::open(caminho)?);
    let (mut entradas, mut deslocamentos, mut posicao) = (Vec::new(), Vec::new(), 0u64);
    let mut linha = String::new();
    loop {
        linha.clear();
        let lidos = leitor.read_line(&mut linha)? as u64;
        if lidos == 0 {
            break;
        }
        if !linha.trim().is_empty() {
            deslocamentos.push(posicao);
            entradas.push(serde_json::from_str(&linha).map_err(io::Error::other)?);
        }
        posicao += lidos;
    }
    Ok((entradas, deslocamentos, posicao))
}

/// Grava num temporário, sincroniza e troca de nome: ou o arquivo inteiro passa a valer, ou nada muda.
pub(crate) fn gravar_atomicamente(caminho: &Path, conteudo: &[u8]) -> io::Result<()> {
    let temporario = caminho.with_extension("tmp");
    {
        let mut arquivo = File::create(&temporario)?;
        arquivo.write_all(conteudo)?;
        arquivo.sync_all()?;
    }
    fs::rename(&temporario, caminho)
}

impl Segmentos {
    pub fn abrir(
        base: PathBuf,
        frio: Option<PathBuf>,
        limite: usize,
        indices_em_memoria: usize,
    ) -> io::Result<Self> {
        assert!(limite > 0, "o limite de entradas por segmento é positivo");
        if let Some(pai) = base.parent() {
            fs::create_dir_all(pai)?;
        }
        let mut fechados = Vec::new();
        // Os índices lidos ao abrir já entram em memória: abrir conta como a primeira leitura deles.
        let mut lidos = Vec::new();
        let mornos = nomes_de_segmentos(&base)?;
        let frios = match &frio {
            Some(f) => nomes_de_segmentos(f)?,
            None => Vec::new(),
        };
        // Um segmento nos dois lugares caiu entre copiar e apagar: a cópia fria já foi conferida, e a descida termina.
        for nome_do_arquivo in mornos.iter().filter(|n| frios.contains(n)) {
            let caminho = base.join(nome_do_arquivo);
            fs::remove_file(caminho.with_extension("indice.json")).or_else(ausente)?;
            fs::remove_file(&caminho)?;
        }
        let mut nomes: Vec<(String, bool)> = mornos
            .into_iter()
            .filter(|n| !frios.contains(n))
            .map(|n| (n, false))
            .chain(frios.iter().map(|n| (n.clone(), true)))
            .collect();
        nomes.sort();
        // Desce sempre o começo do registro: se o primeiro segmento não começa em 1, uma parte dele não foi achada
        // (o frio fora do ar, por exemplo). Abrir assim perderia entradas em silêncio.
        if let Some((primeiro, _)) = nomes.first()
            && primeiro.trim_end_matches(".jsonl").parse::<u64>().ok() != Some(1)
        {
            return Err(io::Error::other(format!(
                "{}: faltam segmentos antes de {primeiro}; o armazenamento frio está acessível?",
                base.display()
            )));
        }
        if !nomes.is_empty() {
            // O nome diz onde cada segmento começa; a quantidade sai da diferença para o seguinte. Só o índice do
            // último é lido, para a abertura não crescer com o número de segmentos (spec 04, intenção).
            let primeiras = nomes
                .iter()
                .map(|(n, _)| {
                    n.trim_end_matches(".jsonl")
                        .parse::<u64>()
                        .map_err(io::Error::other)
                })
                .collect::<io::Result<Vec<u64>>>()?;
            for (k, (nome_do_arquivo, e_frio)) in nomes.iter().enumerate() {
                let pasta = if *e_frio {
                    frio.as_ref().expect("listado do frio")
                } else {
                    &base
                };
                let caminho = pasta.join(nome_do_arquivo);
                let quantidade = match primeiras.get(k + 1) {
                    Some(seguinte) if caminho.with_extension("indice.json").exists() => {
                        seguinte - primeiras[k]
                    }
                    _ => {
                        let indice = Self::indice_ou_reconstruir(&caminho)?;
                        let quantidade = indice.quantidade;
                        lidos.push((primeiras[k], Rc::new(indice)));
                        quantidade
                    }
                };
                fechados.push(Fechado {
                    primeira: primeiras[k],
                    quantidade,
                    frio: *e_frio,
                });
            }
        }
        let primeira_aberta = fechados.last().map_or(1, |f| f.ultima() + 1);
        let caminho_aberto = base.with_extension("jsonl");
        let (aberto, deslocamentos_abertos, bytes_abertos) = if caminho_aberto.exists() {
            ler_com_deslocamentos(&caminho_aberto)?
        } else {
            Default::default()
        };
        if let Some(primeira) = aberto.first()
            && posicao_do_id(&primeira.id) != primeira_aberta
        {
            return Err(io::Error::other(format!(
                "{}: o segmento aberto começa em {} e os fechados acabam em {}; o armazenamento frio está acessível?",
                base.display(),
                posicao_do_id(&primeira.id),
                primeira_aberta - 1
            )));
        }
        let arquivo = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&caminho_aberto)?;
        let mut segmentos = Segmentos {
            base,
            frio,
            limite,
            fechados,
            ultima: aberto.last().cloned(),
            aberto,
            deslocamentos_abertos,
            bytes_abertos,
            bytes_sincronizados: bytes_abertos,
            primeira_aberta,
            arquivo: Some(arquivo),
            segmentos_lidos: Cell::new(0),
            indices_lidos: Cell::new(0),
            frios_lidos: Cell::new(0),
            cache: RefCell::new(Cache {
                limite: indices_em_memoria,
                indices: HashMap::new(),
                uso: VecDeque::new(),
                faixas: HashMap::new(),
            }),
            sincronizacoes: 0,
        };
        segmentos.indices_lidos.set(lidos.len() as u64);
        for (primeira, indice) in lidos {
            segmentos.cache.borrow_mut().guardar(primeira, indice);
        }
        if segmentos.ultima.is_none() && !segmentos.fechados.is_empty() {
            let ultima = segmentos.fechados.last().unwrap().ultima();
            segmentos.ultima = segmentos.entrada(ultima)?;
            segmentos.segmentos_lidos.set(0);
        }
        Ok(segmentos)
    }

    /// Um segmento fechado sem índice (queda entre gravar o índice e mover o segmento) tem o índice refeito.
    fn indice_ou_reconstruir(segmento: &Path) -> io::Result<Indice> {
        let caminho_indice = segmento.with_extension("indice.json");
        if let Ok(texto) = fs::read_to_string(&caminho_indice)
            && let Ok(indice) = serde_json::from_str::<Indice>(&texto)
        {
            return Ok(indice);
        }
        let (entradas, deslocamentos, _) = ler_com_deslocamentos(segmento)?;
        let primeira = posicao_do_id(
            &entradas
                .first()
                .ok_or_else(|| io::Error::other("segmento vazio"))?
                .id,
        );
        let indice = Indice::de(primeira, &entradas, &deslocamentos);
        gravar_atomicamente(
            &caminho_indice,
            &serde_json::to_vec(&indice).map_err(io::Error::other)?,
        )?;
        Ok(indice)
    }

    /// Da memória, se estiver lá; senão do disco. Um índice ausente ou ilegível é refeito a partir do segmento, que é
    /// a verdade.
    fn ler_indice(&self, fechado: Fechado) -> io::Result<Rc<Indice>> {
        if let Some(indice) = self.cache.borrow_mut().pegar(fechado.primeira) {
            return Ok(indice);
        }
        self.contar_frio(fechado);
        let indice = Rc::new(Self::indice_ou_reconstruir(
            &self.caminho_do_fechado(fechado),
        )?);
        self.indices_lidos.set(self.indices_lidos.get() + 1);
        self.cache
            .borrow_mut()
            .guardar(fechado.primeira, Rc::clone(&indice));
        Ok(indice)
    }

    /// Quantos índices estão em memória agora.
    pub fn indices_em_memoria(&self) -> usize {
        self.cache.borrow().indices.len()
    }

    fn caminho_do_fechado(&self, fechado: Fechado) -> PathBuf {
        let pasta = match (&self.frio, fechado.frio) {
            (Some(frio), true) => frio,
            _ => &self.base,
        };
        pasta.join(format!("{}.jsonl", nome(fechado.primeira)))
    }

    fn contar_frio(&self, fechado: Fechado) {
        if fechado.frio {
            self.frios_lidos.set(self.frios_lidos.get() + 1);
        }
    }

    /// Desce para o frio os fechados mornos, menos os `manter` mais recentes. Cada um é copiado, sincronizado,
    /// conferido pelo crc32 e só então apagado do morno; uma conferência que falha não apaga nada.
    pub fn descer(&mut self, manter: usize) -> io::Result<u64> {
        let Some(frio) = self.frio.clone() else {
            return Ok(0);
        };
        let ate = self.fechados.len().saturating_sub(manter);
        let mut descidos = 0;
        for k in 0..ate {
            let fechado = self.fechados[k];
            if fechado.frio {
                continue;
            }
            fs::create_dir_all(&frio)?;
            let morno = self.caminho_do_fechado(fechado);
            let destino = frio.join(format!("{}.jsonl", nome(fechado.primeira)));
            let bytes = fs::read(&morno)?;
            if let Ok(indice) = fs::read(morno.with_extension("indice.json")) {
                gravar_atomicamente(&destino.with_extension("indice.json"), &indice)?;
            }
            gravar_atomicamente(&destino, &bytes)?;
            if crc32fast::hash(&fs::read(&destino)?) != crc32fast::hash(&bytes) {
                // A cópia ruim sai do frio: ao reabrir, ela não pode passar por uma descida interrompida.
                fs::remove_file(&destino).or_else(ausente)?;
                fs::remove_file(destino.with_extension("indice.json")).or_else(ausente)?;
                return Err(io::Error::other(format!(
                    "a cópia fria de {} não confere",
                    morno.display()
                )));
            }
            self.fechados[k].frio = true;
            fs::remove_file(morno.with_extension("indice.json")).or_else(ausente)?;
            fs::remove_file(&morno)?;
            descidos += 1;
        }
        Ok(descidos)
    }

    fn fechado_com(&self, posicao: u64) -> Option<Fechado> {
        let i = self.fechados.partition_point(|f| f.ultima() < posicao);
        self.fechados
            .get(i)
            .copied()
            .filter(|f| f.primeira <= posicao)
    }

    pub fn total(&self) -> u64 {
        self.primeira_aberta - 1 + self.aberto.len() as u64
    }

    pub fn ultima(&self) -> Option<&Entrada> {
        self.ultima.as_ref()
    }

    pub fn entradas_em_memoria(&self) -> usize {
        self.aberto.len()
    }

    /// Acrescenta sem sincronizar. Ao atingir o limite, sincroniza e fecha o segmento: um segmento fechado é sempre
    /// inteiro verdade.
    pub fn acrescentar(&mut self, entrada: &Entrada) -> io::Result<()> {
        let mut linha = serde_json::to_string(entrada).map_err(io::Error::other)?;
        linha.push('\n');
        let arquivo = self
            .arquivo
            .as_mut()
            .expect("o segmento aberto está sempre aberto fora de `fechar`");
        arquivo.write_all(linha.as_bytes())?;
        self.deslocamentos_abertos.push(self.bytes_abertos);
        self.bytes_abertos += linha.len() as u64;
        self.aberto.push(entrada.clone());
        self.ultima = Some(entrada.clone());
        if self.aberto.len() >= self.limite {
            self.sincronizar()?;
            self.fechar()?;
        }
        Ok(())
    }

    /// Uma sincronização para tudo o que foi acrescentado desde a última; nada pendente, nada a fazer.
    pub fn sincronizar(&mut self) -> io::Result<()> {
        if self.bytes_abertos > self.bytes_sincronizados {
            self.arquivo
                .as_ref()
                .expect("o segmento aberto está sempre aberto fora de `fechar`")
                .sync_data()?;
            self.sincronizacoes += 1;
            self.bytes_sincronizados = self.bytes_abertos;
        }
        Ok(())
    }

    /// Corta do segmento aberto o que foi escrito e não sincronizado. Depois disso o arquivo só tem o que é verdade, e
    /// a partição pode ser reaberta a partir dele.
    pub fn descartar_nao_sincronizado(&mut self) -> io::Result<()> {
        self.arquivo = None;
        let arquivo = OpenOptions::new()
            .write(true)
            .open(self.base.with_extension("jsonl"))?;
        arquivo.set_len(self.bytes_sincronizados)?;
        arquivo.sync_all()
    }

    /// Grava o índice, move o segmento para o diretório dos fechados e abre um novo.
    fn fechar(&mut self) -> io::Result<()> {
        let fechado = Fechado {
            primeira: self.primeira_aberta,
            quantidade: self.aberto.len() as u64,
            frio: false,
        };
        fs::create_dir_all(&self.base)?;
        let indice = Indice::de(fechado.primeira, &self.aberto, &self.deslocamentos_abertos);
        let caminho = self.caminho_do_fechado(fechado);
        gravar_atomicamente(
            &caminho.with_extension("indice.json"),
            &serde_json::to_vec(&indice).map_err(io::Error::other)?,
        )?;
        self.arquivo = None; // fecha o arquivo antes de movê-lo
        let caminho_aberto = self.base.with_extension("jsonl");
        fs::rename(&caminho_aberto, &caminho)?;
        self.arquivo = Some(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(&caminho_aberto)?,
        );
        self.cache
            .borrow_mut()
            .guardar(fechado.primeira, Rc::new(indice));
        self.fechados.push(fechado);
        self.primeira_aberta += fechado.quantidade;
        self.aberto.clear();
        self.deslocamentos_abertos.clear();
        self.bytes_abertos = 0;
        self.bytes_sincronizados = 0;
        Ok(())
    }

    /// A entrada numa posição (começando em 1). Num segmento fechado, lê só aquela linha, pelo índice.
    pub fn entrada(&self, posicao: u64) -> io::Result<Option<Entrada>> {
        if posicao >= self.primeira_aberta {
            return Ok(self
                .aberto
                .get((posicao - self.primeira_aberta) as usize)
                .cloned());
        }
        let Some(fechado) = self.fechado_com(posicao) else {
            return Ok(None);
        };
        let indice = self.ler_indice(fechado)?;
        let inicio = indice.deslocamentos[(posicao - fechado.primeira) as usize];
        self.contar_frio(fechado);
        let mut arquivo = File::open(self.caminho_do_fechado(fechado))?;
        self.segmentos_lidos.set(self.segmentos_lidos.get() + 1);
        arquivo.seek(SeekFrom::Start(inicio))?;
        let mut linha = String::new();
        BufReader::new(arquivo).read_line(&mut linha)?;
        serde_json::from_str(&linha)
            .map(Some)
            .map_err(io::Error::other)
    }

    /// Até `maximo` entradas depois de `posicao`, em ordem. Só os segmentos fechados que cobrem o trecho são lidos.
    pub fn trecho(&self, posicao: u64, maximo: usize) -> io::Result<Vec<Entrada>> {
        let mut entradas = Vec::new();
        let ate = posicao.saturating_add(maximo as u64);
        for fechado in self
            .fechados
            .iter()
            .filter(|f| f.ultima() > posicao && f.primeira <= ate)
        {
            self.segmentos_lidos.set(self.segmentos_lidos.get() + 1);
            self.contar_frio(*fechado);
            let (lidas, _, _) = ler_com_deslocamentos(&self.caminho_do_fechado(*fechado))?;
            let pular = posicao.saturating_sub(fechado.primeira - 1) as usize;
            let faltam = maximo - entradas.len();
            entradas.extend(lidas.into_iter().skip(pular).take(faltam));
        }
        let pular = posicao.saturating_sub(self.primeira_aberta - 1) as usize;
        let faltam = maximo - entradas.len();
        entradas.extend(self.aberto.iter().skip(pular).take(faltam).cloned());
        Ok(entradas)
    }

    /// O fluxo: todas as entradas depois de `posicao`, em ordem, atravessando fechados e aberto.
    pub fn desde(&self, posicao: u64) -> io::Result<Vec<Entrada>> {
        let mut entradas = Vec::new();
        for fechado in self.fechados.iter().filter(|f| f.ultima() > posicao) {
            self.segmentos_lidos.set(self.segmentos_lidos.get() + 1);
            self.contar_frio(*fechado);
            let (lidas, _, _) = ler_com_deslocamentos(&self.caminho_do_fechado(*fechado))?;
            let pular = posicao.saturating_sub(fechado.primeira - 1) as usize;
            entradas.extend(lidas.into_iter().skip(pular));
        }
        let pular = posicao.saturating_sub(self.primeira_aberta - 1) as usize;
        entradas.extend(self.aberto.iter().skip(pular).cloned());
        Ok(entradas)
    }

    /// O valor de (entidade, relação) vigente em `instante`: a última mudança até ele, procurando do mais novo ao
    /// mais velho. Nos fechados, só o índice é lido.
    pub fn valor_em(
        &self,
        entidade: &str,
        relacao: &str,
        instante: i64,
    ) -> io::Result<Option<Valor>> {
        for entrada in self.aberto.iter().rev().filter(|e| e.instante <= instante) {
            if let Some((_, _, valor)) = entrada
                .efeitos
                .iter()
                .find(|(e, r, _)| e == entidade && r == relacao)
            {
                return Ok(Some(valor.clone()));
            }
        }
        for fechado in self.fechados.iter().rev() {
            // Um segmento sem mudanças, ou cujas mudanças são todas depois do instante, não tem o que dar.
            let faixa = self.cache.borrow().faixas.get(&fechado.primeira).copied();
            if faixa.is_some_and(|f| f.is_none_or(|(menor, _)| menor > instante)) {
                continue;
            }
            let indice = self.ler_indice(*fechado)?;
            let Some(mudancas) = indice.pares.get(entidade).and_then(|r| r.get(relacao)) else {
                continue;
            };
            let ate = mudancas.partition_point(|(momento, _, _)| *momento <= instante);
            if ate > 0 {
                return Ok(Some(mudancas[ate - 1].2.clone()));
            }
        }
        Ok(None)
    }
}

/// `banco/p0/17` está na posição 17.
pub fn posicao_do_id(id: &str) -> u64 {
    id.rsplit('/')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}
