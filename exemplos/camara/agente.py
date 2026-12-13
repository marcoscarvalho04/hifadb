"""O agente da avaliação (spec 43): um laço manual sobre a API de mensagens, com as ferramentas de uma base.

O laço é manual, e não o tool runner, porque a avaliação mede cada chamada: ferramentas, tokens e tempo.
"""

import json
import re
import time
import unicodedata
from dataclasses import asdict, dataclass, field
from pathlib import Path

import anthropic

from ferramentas import RESPONDER

MODELO = "claude-sonnet-5-5"
ESFORCO = "medium"
MAXIMO_DE_CHAMADAS = 25

DOMINIO = """\
Você responde perguntas sobre os dados abertos da Câmara dos Deputados de 2024. Os dados são estes, e só estes:

- Deputados que votaram em votações nominais de 2024, ou que tiveram despesas da cota parlamentar: nome, UF, partido
  atual, e as filiações vistas nos votos (cada troca de partido, com a data do primeiro voto no partido novo).
- Votações nominais de 2024: descrição, data e órgão (PLEN é o plenário). Cada votação tem os seus objetos (as
  proposições votadas), os votos de cada deputado (Sim, Não, Abstenção, Obstrução, Artigo 17), com o partido do
  deputado no dia, e as orientações das bancadas.
- Proposições que foram objeto de alguma dessas votações: sigla (por exemplo "PLP 68/2024" ou "EMP 747 => PLP
  68/2024") e ementa; os deputados autores, para as proposições de 2024.
- Despesas da planilha da cota parlamentar de 2024: deputado, fornecedor, valor líquido, tipo e data do documento
  (alguns documentos são de 2023, reembolsados em 2024).

Identificadores das entidades: deputado:<id da API da Câmara>, partido:<sigla>, votacao:<id>, proposicao:<id>,
bancada:<sigla>, fornecedor:pj:<CNPJ só com dígitos>; para pessoa física e sem documento, fornecedor:pf:<32
hexadecimais> e fornecedor:sem_documento:<32 hexadecimais>, identificadores opacos que não dizem quem é a pessoa.

Responda sempre chamando a ferramenta `responder`, uma vez, no fim. Valores em reais vão como número com ponto
decimal (por exemplo 1234.56); datas como AAAA-MM-DD, na hora de Brasília.
"""

BASES = {
    "ecossistema": """\
Os dados estão num banco de acontecimentos que você consulta por estas ferramentas: `buscar` (as entidades cujo
valor de texto, como nome, sigla ou descrição, tem as palavras pedidas), `ler` (o valor vigente de uma relação de uma
entidade), `por_que` (o acontecimento que produziu esse valor) e `atravessar` (as entidades e os acontecimentos
ligados a uma entidade, a até N saltos) e `agregar` (o último valor de partido ou total_de_despesas de cada
entidade, ordenado, filtrado e somado). Para achar uma entidade de que você só sabe o nome, use `buscar`; depois,
parta do identificador e navegue pelas ligações. Uma entidade pode ter milhares de acontecimentos (uma votação tem
centenas de votos): em vez de trazer tudo, filtre a travessia por `tipos` e por `com`, conte e some com `agrupar_por` e
`somar`, e só traga o `detalhe` do que precisa ler, página por página. Para rankings e totais sobre muitas entidades
(quem gastou mais, quem trocou de partido, quanto somam os deputados de um partido), use `agregar`. Quando a pergunta
é sobre várias entidades de uma vez (os deputados de um partido, as proposições de um autor), atravesse a partir de
todas com `origens` e agrupe, em vez de uma chamada por entidade; para achar, entre as coisas ligadas a uma entidade,
a que tem certas palavras (a votação em primeiro turno de uma proposição), use `buscar` com `com`. Para só os
acontecimentos com certo valor de um dado (os votos Sim, os votos diferentes da orientação), filtre com `onde` ou
`exceto`. Agrupando, as listas de entidades e acontecimentos só vêm com `listar`. Uma busca `parcial` diz em `faltaram` as
palavras que o valor não tem: tire-as da busca ou procure-as noutra relação, em vez de tentar palavras às cegas.

Relações que `ler` e `por_que` conhecem: nome, uf, partido (de deputado); total_de_despesas (de deputado, em centavos
de BRL); sigla, ementa (de proposição); descricao_da_votacao, data_da_votacao, orgao_da_votacao (de votação);
nome_do_fornecedor (de fornecedor pessoa jurídica). O nome de fornecedor pessoa física fica no cofre e não é
legível com o propósito consultar.

Tipos de acontecimento que `atravessar` encontra, com os seus papéis: deputado_registrado (deputado; dados nome, uf),
filiacao (deputado, partido; dados partido, data), proposicao_apresentada (proposicao), autoria (proposicao, autor),
votacao_realizada (votacao), objeto_votado (votacao, proposicao), voto_registrado (votacao, deputado, partido; dados
voto, data), orientacao_registrada (votacao, bancada; dados orientacao), fornecedor_registrado (fornecedor),
pessoa_fornecedora_registrada (fornecedor),
despesa_declarada (deputado, fornecedor; dados valor em centavos de BRL, tipo, data).
""",
    "sqlite": """\
Os dados estão num SQLite que você consulta por duas ferramentas: `esquema` (as tabelas) e `consultar_sql`. Nas
tabelas, os identificadores ficam sem o prefixo (220633 é deputado:220633; pj:49914912000168 é
fornecedor:pj:49914912000168); na resposta, use sempre o prefixo. Valores de despesa estão em centavos.
""",
}

# Sem manual (spec 52): os dois agentes perdem o que se escreveu à mão sobre os dados. Fica só como responder, que é a
# regra da correção, e como usar as ferramentas de cada base, sem nenhum fato dos dados.
COMO_RESPONDER = """\
Você responde perguntas sobre os dados de um banco. Responda sempre chamando a ferramenta `responder`, uma vez, no
fim. Valores em reais vão como número com ponto decimal (por exemplo 1234.56); datas como AAAA-MM-DD, na hora de
Brasília.
"""

SEM_MANUAL = {
    "ecossistema": """\
Os dados estão num banco de acontecimentos que descreve a si mesmo: a ferramenta `dominio` diz as relações, os tipos
de acontecimento, os papéis de cada tipo e o que cada relação, papel e dado significa. Comece por ela. Depois, `buscar`
acha as entidades cujo valor de texto tem as palavras pedidas; `ler` dá o valor vigente de uma relação de uma entidade;
`por_que`, o acontecimento que produziu esse valor; `atravessar`, as entidades e os acontecimentos ligados a uma
entidade, a até N saltos; e `agregar`, o último valor de uma relação de cada entidade, ordenado, filtrado e somado.
Uma entidade pode ter milhares de acontecimentos: filtre a travessia por `tipos` e por `com`, conte e some com
`agrupar_por` e `somar`, e só traga o `detalhe` do que precisa ler. Sobre várias entidades de uma vez, atravesse a
partir de todas com `origens`. Para só os acontecimentos com certo valor de um dado, filtre com `onde` ou `exceto`.
Agrupando, as listas de entidades e acontecimentos só vêm com `listar`. Uma busca `parcial` diz em `faltaram` as
palavras que o valor não tem.
""",
    "sqlite": """\
Os dados estão num SQLite que você consulta por duas ferramentas: `esquema` (as tabelas) e `consultar_sql`. Nas
tabelas, os identificadores ficam sem o prefixo (220633 é deputado:220633; pj:49914912000168 é
fornecedor:pj:49914912000168); na resposta, use sempre o prefixo.
""",
}


# O RAG comum (spec 59): o modelo recebe os documentos achados pelo sentido da pergunta e responde numa chamada só.
RAG = """\
Abaixo da pergunta vêm os documentos que uma busca pelo sentido achou para ela: cada um é uma entidade, com o valor que
casou e os acontecimentos ligados a ela. Você não tem outras ferramentas além de `responder`: responda com o que está
nos documentos.
"""


def texto_de_sistema(base_nome: str, sem_manual: bool) -> str:
    if base_nome == "rag":
        return DOMINIO + "\n" + RAG
    base_nome = base_nome.removesuffix("+semelhantes")
    if sem_manual:
        return COMO_RESPONDER + "\n" + SEM_MANUAL[base_nome]
    return DOMINIO + "\n" + BASES[base_nome]


@dataclass
class Execucao:
    pergunta: str
    base: str
    resposta: dict | None = None
    acerto: bool = False
    chamadas: list[dict] = field(default_factory=list)
    tokens_de_entrada: int = 0
    tokens_de_saida: int = 0
    tokens_lidos_do_cache: int = 0
    tokens_gravados_no_cache: int = 0
    segundos: float = 0.0
    parada: str = ""
    transcricao: list = field(default_factory=list)


def normalizar(texto: str) -> str:
    sem_acento = unicodedata.normalize("NFKD", texto).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", " ", sem_acento.lower()).strip()


def numero(texto: str) -> float | None:
    achado = re.search(r"-?\d[\d.,]*", texto.replace(" ", ""))
    if not achado:
        return None
    bruto = achado.group(0)
    if "," in bruto and "." in bruto:
        bruto = bruto.replace(".", "").replace(",", ".") if bruto.rfind(",") > bruto.rfind(".") else bruto.replace(",", "")
    elif "," in bruto:
        bruto = bruto.replace(",", ".")
    try:
        return float(bruto)
    except ValueError:
        return None


def corrigir(gabarito: dict, resposta: dict | None) -> bool:
    """Compara a resposta com o gabarito, sem julgamento: entidades como conjunto, e o valor pela sua forma."""
    if resposta is None:
        return False
    if "entidades" in gabarito and set(resposta.get("entidades", [])) != set(gabarito["entidades"]):
        return False
    if "valor" in gabarito:
        (forma, esperado), = gabarito["valor"].items()
        dado = resposta.get("valor", "")
        if forma == "numero":
            n = numero(dado)
            return n is not None and abs(n - esperado) < 0.005
        if forma == "data":
            return esperado in dado
        return normalizar(dado) == normalizar(str(esperado))
    return True


def conteudo_serializavel(blocos) -> list:
    return [b.to_dict() if hasattr(b, "to_dict") else b for b in blocos]


def responder(cliente, base_nome: str, base, pergunta: dict, sem_manual: bool = False) -> Execucao:
    execucao = Execucao(pergunta=pergunta["id"], base=base_nome)
    ferramentas = base.definicoes + [RESPONDER]
    sistema = [{"type": "text", "text": texto_de_sistema(base_nome, sem_manual)}]
    mensagens = [{"role": "user", "content": pergunta["texto"]}]
    inicio = time.monotonic()
    if base_nome == "rag":
        # Uma chamada só: os documentos vão junto da pergunta, e a única ferramenta é `responder`.
        comeco = time.monotonic()
        contexto, chamada = base.documentos(pergunta["texto"])
        chamada["segundos"] = round(time.monotonic() - comeco, 3)
        execucao.chamadas.append(chamada)
        mensagens = [{"role": "user", "content": f"{pergunta['texto']}\n\n# Documentos\n\n{contexto}"}]
    while True:
        resposta = cliente.beta.messages.create(
            model=MODELO,
            max_tokens=16_000,
            betas=["server-side-fallback-2026-07-01"],
            fallbacks="default",
            output_config={"effort": ESFORCO},
            cache_control={"type": "ephemeral"},
            system=sistema,
            tools=ferramentas,
            messages=mensagens,
        )
        uso = resposta.usage
        execucao.tokens_de_entrada += uso.input_tokens
        execucao.tokens_de_saida += uso.output_tokens
        execucao.tokens_lidos_do_cache += uso.cache_read_input_tokens or 0
        execucao.tokens_gravados_no_cache += uso.cache_creation_input_tokens or 0
        mensagens.append({"role": "assistant", "content": resposta.content})
        execucao.parada = resposta.stop_reason
        if base_nome == "rag":
            for bloco in resposta.content:
                if bloco.type == "tool_use" and bloco.name == "responder":
                    execucao.resposta = {"entidades": list(bloco.input.get("entidades", [])),
                                         "valor": bloco.input.get("valor", "")}
            break
        if resposta.stop_reason == "pause_turn":
            continue
        usos = [b for b in resposta.content if b.type == "tool_use"]
        if resposta.stop_reason != "tool_use" or not usos:
            break
        resultados = []
        for uso_da_ferramenta in usos:
            entrada = uso_da_ferramenta.input
            if uso_da_ferramenta.name != "responder" and len(execucao.chamadas) >= MAXIMO_DE_CHAMADAS:
                # O limite vale chamada a chamada, inclusive dentro de um lote de chamadas paralelas.
                resultados.append({"type": "tool_result", "tool_use_id": uso_da_ferramenta.id, "is_error": True,
                                   "content": f"limite de {MAXIMO_DE_CHAMADAS} chamadas atingido"})
                continue
            if uso_da_ferramenta.name == "responder":
                execucao.resposta = {"entidades": list(entrada.get("entidades", [])), "valor": entrada.get("valor", "")}
                resultados.append({"type": "tool_result", "tool_use_id": uso_da_ferramenta.id, "content": "recebida"})
                continue
            comeco = time.monotonic()
            texto, erro = base.executar(uso_da_ferramenta.name, entrada)
            execucao.chamadas.append({"ferramenta": uso_da_ferramenta.name, "entrada": entrada, "caracteres": len(texto),
                                      "erro": erro, "segundos": round(time.monotonic() - comeco, 3)})
            resultados.append({"type": "tool_result", "tool_use_id": uso_da_ferramenta.id, "content": texto,
                               "is_error": erro})
        mensagens.append({"role": "user", "content": resultados})
        if execucao.resposta is not None or len(execucao.chamadas) >= MAXIMO_DE_CHAMADAS:
            break
    execucao.segundos = round(time.monotonic() - inicio, 2)
    execucao.acerto = corrigir(pergunta["gabarito"], execucao.resposta)
    execucao.transcricao = [{"role": m["role"], "content": conteudo_serializavel(m["content"])
                             if isinstance(m["content"], list) else m["content"]} for m in mensagens]
    return execucao


def gravar(execucao: Execucao, pasta: Path) -> None:
    pasta.mkdir(parents=True, exist_ok=True)
    destino = pasta / f"{execucao.base}-{execucao.pergunta}.json"
    destino.write_text(json.dumps(asdict(execucao), ensure_ascii=False, indent=1, default=str), encoding="utf-8")


def cliente() -> "anthropic.Anthropic":
    return anthropic.Anthropic()
