"""As ferramentas do agente nas duas bases (spec 43): o ecossistema pela porta, e o SQLite.

Cada base expõe `definicoes` (o formato de ferramenta da API) e `executar(nome, entrada) -> (texto, erro)`. O resultado
passa de `LIMITE` caracteres? Chega cortado, com o aviso de quanto ficou de fora. Um erro da base volta como texto
de erro, e o laço continua.
"""

import json
import sqlite3
import urllib.parse
from datetime import datetime, timedelta, timezone
from pathlib import Path

LIMITE = 20_000
TOKEN = "t-agente-camara"
PROPOSITO = "consultar"

# Pares dado e valor, para `onde` e `exceto` da travessia (spec 49).
PARES = {"type": "array", "items": {"type": "object", "properties": {"dado": {"type": "string"}, "valor": {"type": "string"}}, "required": ["dado", "valor"], "additionalProperties": False}}

RESPONDER = {
    "name": "responder",
    "description": (
        "Dá a resposta final da pergunta e encerra. `entidades`: os identificadores pedidos, sempre com o prefixo "
        "(deputado:<id>, partido:<sigla>, proposicao:<id>, fornecedor:<...>), ou lista vazia se a pergunta pede um "
        "valor. `valor`: o valor pedido (número em reais com ponto decimal, contagem, data AAAA-MM-DD ou texto), ou "
        "vazio se a pergunta pede entidades. Se não conseguiu achar a resposta, chame com o que tiver e diga isso no "
        "valor."
    ),
    "input_schema": {
        "type": "object",
        "properties": {
            "entidades": {"type": "array", "items": {"type": "string"}},
            "valor": {"type": "string"},
        },
        "required": ["entidades", "valor"],
        "additionalProperties": False,
    },
    "strict": True,
}


def cortar(texto: str) -> str:
    if len(texto) <= LIMITE:
        return texto
    return texto[:LIMITE] + f"\n[cortado: {len(texto) - LIMITE} caracteres de {len(texto)} ficaram de fora]"


def hora_de_brasilia(ms: int) -> str:
    return (datetime.fromtimestamp(ms / 1000, timezone.utc) - timedelta(hours=3)).strftime("%Y-%m-%dT%H:%M:%S-03:00")


def legivel(valor):
    """Acrescenta a hora de Brasília a cada instante, para o agente não converter milissegundos à mão."""
    if isinstance(valor, dict):
        saida = {k: legivel(v) for k, v in valor.items()}
        if valor.get("t") == "instante" and isinstance(valor.get("v"), int):
            saida["hora_de_brasilia"] = hora_de_brasilia(valor["v"])
        return saida
    if isinstance(valor, list):
        return [legivel(v) for v in valor]
    return valor


# Sem manual (spec 52): o agente aprende os dados pelo domínio que o ecossistema descreve.
DOMINIO = {
    "name": "dominio",
    "description": (
        "Descreve o banco (GET /dominio): as relações, com o significado e o tipo do valor, e os tipos de "
        "acontecimento, com o significado de cada um, dos seus papéis e dos seus dados, os efeitos que produzem nas "
        "relações e a regra de quem pode registrá-los."
    ),
    "input_schema": {"type": "object", "properties": {}, "required": [], "additionalProperties": False},
    "strict": True,
}


SEMELHANTES = {
    "name": "semelhantes",
    "description": (
        "Acha as entidades pelo sentido de um texto, e não pelas palavras (GET /semelhantes): compara o texto com os "
        "valores de texto (nome, sigla, ementa, descrição) por vetores de um modelo de linguagem. Serve para quando "
        "você sabe do que a coisa trata, mas não as palavras que ela usa (ex.: semelhantes('armazenar gás carbônico no "
        "subsolo', especie='proposicao')). Devolve as entidades da mais à menos semelhante, cada uma uma vez, com o "
        "valor que casou, a `semelhanca` (de -1 a 1) e o `rotulo`. `especie` restringe a uma espécie (deputado, "
        "proposicao, votacao, fornecedor:pj); `maximo` (padrão 10, até 50). Semelhança alta não é prova: confira o "
        "valor antes de usar a entidade."
    ),
    "input_schema": {
        "type": "object",
        "properties": {
            "texto": {"type": "string"},
            "especie": {"type": "string"},
            "maximo": {"type": "integer"},
        },
        "required": ["texto"],
        "additionalProperties": False,
    },
    "strict": True,
}

# O RAG comum (spec 59): os documentos são as entidades que `/semelhantes` traz para a pergunta, cada uma com os
# acontecimentos que a citam.
DOCUMENTOS_DO_RAG = 10
ACONTECIMENTOS_POR_DOCUMENTO = 20
CARACTERES_POR_DOCUMENTO = 3_000


class Ecossistema:
    """A porta do ecossistema: `buscar`, `ler`, `por_que`, `atravessar`, `agregar`; sem manual, também `dominio`."""

    definicoes = [
        {
            "name": "buscar",
            "description": (
                "Acha as entidades cujo valor vigente de uma relação de texto tem todas as palavras pedidas, sem "
                "distinguir acento nem caixa (GET /buscar). Ex.: buscar('Acácio Favacho'), buscar('PLP 68/2024', "
                "relacao='sigla'). `relacao` restringe a uma relação; `com` restringe às entidades que aparecem num "
                "acontecimento junto dessa (as votações de uma proposição: com='proposicao:<id>'); `maximo` (padrão "
                "50) limita os achados. Valor igual ao texto vem primeiro. Se nenhum valor tem todas as palavras, vêm os que "
                "têm mais delas, com `parcial: true` e, em cada achado, `faltaram`: as palavras que ele não tem."
            ),
            "input_schema": {
                "type": "object",
                "properties": {
                    "texto": {"type": "string"},
                    "relacao": {"type": "string"},
                    "com": {"type": "string"},
                    "maximo": {"type": "integer"},
                },
                "required": ["texto"],
                "additionalProperties": False,
            },
            "strict": True,
        },
        {
            "name": "ler",
            "description": "Lê o valor vigente de uma relação de uma entidade (GET /ler). Ex.: ler(deputado:220633, partido).",
            "input_schema": {
                "type": "object",
                "properties": {"entidade": {"type": "string"}, "relacao": {"type": "string"}},
                "required": ["entidade", "relacao"],
                "additionalProperties": False,
            },
            "strict": True,
        },
        {
            "name": "por_que",
            "description": (
                "Devolve o acontecimento que produziu o valor vigente de uma relação (GET /por-que): tipo, papéis, "
                "dados (inclusive a data do mundo) e autor."
            ),
            "input_schema": {
                "type": "object",
                "properties": {"entidade": {"type": "string"}, "relacao": {"type": "string"}},
                "required": ["entidade", "relacao"],
                "additionalProperties": False,
            },
            "strict": True,
        },
        {
            "name": "atravessar",
            "description": (
                "Busca em largura a partir de uma entidade (`origem`) ou de várias de uma vez (`origens`), pelos "
                "acontecimentos que as citam, até `saltos` de distância (POST /atravessar). Com várias origens, cada "
                "acontecimento conta uma vez, e `agrupar_por` dá o resultado de todas numa chamada só. "
                "Devolve as entidades alcançadas (com o salto) e os acontecimentos atravessados; com "
                "`detalhe`, as entradas completas desses acontecimentos (tipo, papéis, dados). `tipos`: só "
                "acontecimentos desses tipos. `com`: só acontecimentos que também citam essa entidade (o voto de um "
                "deputado numa votação: origem a votação, com o deputado). `onde` (pares dado e valor): só acontecimentos "
                "em que o dado tem esse valor (os votos Sim: [{dado: 'voto', valor: 'Sim'}]); `exceto`: só os em que o dado tem outro "
                "valor. Com `agrupar_por`, a resposta traz os grupos e `atravessados` (quantos passaram pelos "
                "filtros) e não traz as listas de entidades e acontecimentos, a menos que `listar` seja true. `acontecimentos` é o tamanho da página e "
                "`pular` quantos atravessados pular; a resposta traz `proximo` quando há mais. `agrupar_por` "
                "('papel:<papel>' ou 'dado:<dado>') devolve `grupos` com a contagem de todos os atravessados por "
                "entidade no papel ou por valor do dado, e `somar` ('<dado quantia>') soma esse dado em cada grupo; "
                "os grupos vêm do maior para o menor, até `maximo_de_grupos` (padrão 100). `entidades` limita quantas "
                "entidades são alcançadas."
            ),
            "input_schema": {
                "type": "object",
                "properties": {
                    "origem": {"type": "string"},
                    "origens": {"type": "array", "items": {"type": "string"}},
                    "saltos": {"type": "integer"},
                    "detalhe": {"type": "boolean"},
                    "tipos": {"type": "array", "items": {"type": "string"}},
                    "com": {"type": "string"},
                    "onde": PARES,
                    "exceto": PARES,
                    "listar": {"type": "boolean"},
                    "acontecimentos": {"type": "integer"},
                    "pular": {"type": "integer"},
                    "agrupar_por": {"type": "string"},
                    "somar": {"type": "string"},
                    "maximo_de_grupos": {"type": "integer"},
                    "entidades": {"type": "integer"},
                },
                "required": ["saltos", "detalhe"],
                "additionalProperties": False,
            },
            "strict": True,
        },
    ]

    definicoes.append({
        "name": "agregar",
        "description": (
            "Agrega uma relação sobre todas as entidades que a têm (GET /agregar): para cada entidade, o último valor, "
            "quantas vezes ele foi afirmado (`contagem`: 2 ou mais quer dizer que mudou) e quando; e o `total` "
            "(quantas entidades e a soma dos últimos valores quantia). Só para as relações partido e "
            "total_de_despesas. `ordem`: 'valor' (maior quantia primeiro), 'contagem' (mais mudanças primeiro) ou "
            "'entidade'. `valor`: só entidades cujo último valor é esse (ex.: 'partido:NOVO'). `entidades`: só essas, "
            "separadas por vírgula. `maximo` (padrão 50) limita a lista, não o total."
        ),
        "input_schema": {
            "type": "object",
            "properties": {
                "relacao": {"type": "string"},
                "ordem": {"type": "string", "enum": ["entidade", "valor", "contagem"]},
                "valor": {"type": "string"},
                "entidades": {"type": "string"},
                "maximo": {"type": "integer"},
            },
            "required": ["relacao"],
            "additionalProperties": False,
        },
        "strict": True,
    })

    def __init__(self, endereco: str, sem_manual: bool = False, sentido: bool = False):
        import http.client

        host, porta = endereco.rsplit(":", 1)
        self._conexao = lambda: http.client.HTTPConnection(host, int(porta), timeout=60)
        if sem_manual:
            self.definicoes = [DOMINIO, *type(self).definicoes]
        if sentido:
            self.definicoes = [*self.definicoes, SEMELHANTES]

    def _pedir(self, metodo: str, caminho: str, corpo=None) -> tuple[int, object]:
        conexao = self._conexao()
        try:
            dados = None if corpo is None else json.dumps(corpo).encode()
            conexao.request(metodo, caminho, body=dados,
                            headers={"Authorization": f"Bearer {TOKEN}", "Content-Type": "application/json"})
            resposta = conexao.getresponse()
            return resposta.status, json.loads(resposta.read() or b"null")
        finally:
            conexao.close()

    def executar(self, nome: str, entrada: dict) -> tuple[str, bool]:
        try:
            return self._executar(nome, entrada)
        except (OSError, ValueError) as e:
            # Rede, prazo ou corpo que não é JSON: volta ao agente como erro, e o laço continua.
            return f"erro ao falar com a porta: {e}", True

    def _executar(self, nome: str, entrada: dict) -> tuple[str, bool]:
        if nome == "dominio":
            status, corpo = self._pedir("GET", "/dominio")
        elif nome == "buscar":
            parametros = {"texto": entrada["texto"], "proposito": PROPOSITO}
            for campo in ("relacao", "com", "maximo"):
                if entrada.get(campo):
                    parametros[campo] = entrada[campo]
            status, corpo = self._pedir("GET", f"/buscar?{urllib.parse.urlencode(parametros)}")
        elif nome == "semelhantes":
            parametros = {"texto": entrada["texto"], "proposito": PROPOSITO}
            for campo in ("especie", "maximo"):
                if entrada.get(campo):
                    parametros[campo] = entrada[campo]
            status, corpo = self._pedir("GET", f"/semelhantes?{urllib.parse.urlencode(parametros)}")
        elif nome == "agregar":
            parametros = {"relacao": entrada["relacao"], "proposito": PROPOSITO}
            for campo in ("ordem", "valor", "entidades", "maximo"):
                if entrada.get(campo):
                    parametros[campo] = entrada[campo]
            status, corpo = self._pedir("GET", f"/agregar?{urllib.parse.urlencode(parametros)}")
        elif nome in ("ler", "por_que"):
            consulta = urllib.parse.urlencode(
                {"entidade": entrada["entidade"], "relacao": entrada["relacao"], "proposito": PROPOSITO})
            caminho = "/ler" if nome == "ler" else "/por-que"
            status, corpo = self._pedir("GET", f"{caminho}?{consulta}")
        elif nome == "atravessar":
            pedido = {"proposito": PROPOSITO, "saltos": entrada["saltos"], "detalhe": entrada["detalhe"]}
            for campo in ("onde", "exceto"):
                if entrada.get(campo):
                    pedido[campo] = {p["dado"]: p["valor"] for p in entrada[campo]}
            for campo in ("origem", "origens", "tipos", "com", "listar", "acontecimentos", "pular", "agrupar_por", "somar", "maximo_de_grupos",
                          "entidades"):
                if entrada.get(campo):
                    pedido[campo] = entrada[campo]
            status, corpo = self._pedir("POST", "/atravessar", pedido)
        else:
            return f"ferramenta desconhecida: {nome}", True
        texto = json.dumps(legivel(corpo), ensure_ascii=False)
        return cortar(texto if status == 200 else f"status {status}: {texto}"), status != 200


class Rag:
    """O RAG comum (spec 59): busca pelo sentido da pergunta e entrega os documentos ao modelo, que responde sem
    ferramentas. As peças são as do ecossistema: os vetores de `/semelhantes` e as travessias da porta."""

    definicoes: list = []

    def __init__(self, endereco: str):
        self.porta = Ecossistema(endereco)
        self._relacoes: list[str] | None = None

    def relacoes(self) -> list[str]:
        """As relações do domínio, para montar a ficha de cada entidade."""
        if self._relacoes is None:
            _, dominio = self.porta._pedir("GET", "/dominio")
            self._relacoes = [r["nome"] for r in dominio["relacoes"]]
        return self._relacoes

    def ficha(self, entidade: str) -> dict:
        """Os valores vigentes da entidade: as relações que ela tem, lidas uma a uma."""
        valores = {}
        for relacao in self.relacoes():
            consulta = urllib.parse.urlencode({"entidade": entidade, "relacao": relacao, "proposito": PROPOSITO})
            status, corpo = self.porta._pedir("GET", f"/ler?{consulta}")
            if status == 200 and corpo.get("valor") is not None:
                valores[relacao] = corpo["valor"]
        return valores

    def documentos(self, texto: str) -> tuple[str, dict]:
        """O contexto da pergunta, e a chamada a `semelhantes` que o trouxe, para o registro da execução."""
        consulta = urllib.parse.urlencode({"texto": texto, "proposito": PROPOSITO, "maximo": DOCUMENTOS_DO_RAG})
        status, corpo = self.porta._pedir("GET", f"/semelhantes?{consulta}")
        chamada = {"ferramenta": "semelhantes", "entrada": {"texto": texto, "maximo": DOCUMENTOS_DO_RAG},
                   "erro": status != 200}
        if status != 200:
            return f"(a busca pelo sentido falhou: {status} {corpo})", chamada
        partes = []
        for achado in corpo["semelhantes"]:
            entidade = achado["entidade"]
            _, ligado = self.porta._pedir("POST", "/atravessar", {
                "origem": entidade, "saltos": 1, "detalhe": True, "proposito": PROPOSITO,
                "acontecimentos": ACONTECIMENTOS_POR_DOCUMENTO})
            cabecalho = (f"## {entidade} — {legivel(achado['rotulo'])}\n"
                         f"Achado por {achado['relacao']}: {achado['valor']}\n"
                         f"Ficha: {json.dumps(legivel(self.ficha(entidade)), ensure_ascii=False)}\n"
                         "Ligações: ")
            corpo_do_documento = json.dumps(legivel(ligado), ensure_ascii=False)
            partes.append((cabecalho + corpo_do_documento)[:CARACTERES_POR_DOCUMENTO])
        chamada["caracteres"] = sum(len(p) for p in partes)
        return "\n\n".join(partes), chamada


class Sqlite:
    """O SQLite, só de leitura: `esquema` e `consultar_sql`."""

    definicoes = [
        {
            "name": "esquema",
            "description": "Devolve as instruções CREATE das tabelas e índices do SQLite.",
            "input_schema": {"type": "object", "properties": {}, "required": [], "additionalProperties": False},
            "strict": True,
        },
        {
            "name": "consultar_sql",
            "description": "Executa uma consulta SQL (SQLite) e devolve as colunas e as linhas em JSON. Só leitura.",
            "input_schema": {
                "type": "object",
                "properties": {"sql": {"type": "string"}},
                "required": ["sql"],
                "additionalProperties": False,
            },
            "strict": True,
        },
    ]

    def __init__(self, caminho: Path):
        self.banco = sqlite3.connect(f"file:{caminho.as_posix()}?mode=ro", uri=True, check_same_thread=False)

    def executar(self, nome: str, entrada: dict) -> tuple[str, bool]:
        try:
            if nome == "esquema":
                linhas = self.banco.execute("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL").fetchall()
                return "\n".join(l[0] + ";" for l in linhas), False
            if nome == "consultar_sql":
                cursor = self.banco.execute(entrada["sql"])
                colunas = [c[0] for c in cursor.description or []]
                linhas = cursor.fetchmany(5_000)
                return cortar(json.dumps({"colunas": colunas, "linhas": linhas}, ensure_ascii=False)), False
        except sqlite3.Error as e:
            return f"erro do SQLite: {e}", True
        return f"ferramenta desconhecida: {nome}", True
