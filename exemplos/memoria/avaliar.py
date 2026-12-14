"""Mede se a memória ajuda: as mesmas perguntas, com gabarito, ao Claude Code com e sem a memória (spec 67).

Uso: uv run python exemplos/memoria/avaliar.py --autorizada [--perguntas m01,m02] [--bases sem-memoria,memoria]
       [--rodada nome] [--relatorio docs/medicoes/<data>-memoria.md] [--binario target/release/memoria.exe]
       [--modelo sonnet] [--modelo-sentido ~/.memoria/modelo] [--memoria-dir <pasta>] [--paralelo 2]
       --simulado        (não chama modelo: carrega o corpus de verdade e responde pelo gabarito, para provar o roteiro)
       --so-relatorio    (não roda nada: refaz o relatório com todas as execuções gravadas na rodada)

Rodar sem `--simulado` usa a assinatura do Claude Code: por isso a rodada real só começa com `--autorizada`.

O corpus é um projeto inventado (`exemplos/memoria/corpus/`), carregado num `MEMORIA_DIR` temporário pelas mesmas
ferramentas que o agente usa: as páginas por `memoria_escrever_pagina`, no `memoria mcp`, e as sessões pelos eventos de
hook gravados, no `memoria hook`. O `~/.memoria` nunca é usado.
"""

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unicodedata
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass, field
from datetime import date, datetime
from pathlib import Path

PASTA = Path(__file__).resolve().parent
RAIZ = PASTA.parents[1]
CORPUS = PASTA / "corpus"
PERGUNTAS = PASTA / "perguntas.json"
RODADAS = RAIZ / "dados" / "memoria" / "rodadas"

# O projeto inventado tem um remoto fixo: o id do projeto na memória sai dele, e não do nome da pasta temporária.
REMOTO = "https://example.invalid/vale-do-socorro/vindima.git"
PROJETO = "vale-do-socorro/vindima"
# O `cwd` que os eventos de hook gravados trazem; na carga ele vira a pasta do projeto temporário.
CWD_GRAVADO = "/trabalho/vindima"

SEM_MEMORIA = "sem-memoria"
MEMORIA = "memoria"
MEMORIA_SENTIDO = "memoria+sentido"
# Os diretórios da memória de cada base, dentro da pasta temporária da rodada.
PASTA_SO_PALAVRA = "memoria"
PASTA_COM_SENTIDO = "sentido"

MODELO = "sonnet"
SEGUNDOS_POR_PERGUNTA = 300
# A busca por sentido só responde depois de o servidor vetorizar o corpus.
SEGUNDOS_PARA_O_INDICE = 600
SEGUNDOS_PARA_AS_CONTAGENS = 60
# Nenhuma base consulta a rede: a base sem a memória acertaria por pesquisa, e não por saber.
FERRAMENTAS_PROIBIDAS = ["WebSearch", "WebFetch"]
INSTRUCAO = (
    "Você está no repositório do Vindima, o sistema da Cooperativa Vale do Socorro. Use as ferramentas que tiver para "
    "consultar o histórico do projeto. Se não souber a resposta, responda NÃO SEI; não invente. Termine com uma única "
    "linha no formato `RESPOSTA: <resposta curta>`."
)
MARCA_DA_RESPOSTA = "RESPOSTA:"
# A mensagem do `memoria_semelhantes` num binário compilado sem a feature `sentido`.
SEM_A_FEATURE = "não está neste binário"


# --- O corpus -----------------------------------------------------------------------------------------------------


@dataclass(frozen=True)
class Pagina:
    caminho: str
    titulo: str
    tipo: str
    corpo: str


def paginas(corpus: Path = CORPUS) -> list[Pagina]:
    """As páginas do corpus: um markdown por página, com `titulo` e `tipo` no cabeçalho e o caminho no nome."""
    raiz = corpus / "paginas"
    saida = []
    for arquivo in sorted(raiz.rglob("*.md")):
        texto = arquivo.read_text(encoding="utf-8")
        _, cabecalho, corpo = texto.split("---\n", 2)
        campos = dict(linha.split(": ", 1) for linha in cabecalho.strip().splitlines())
        caminho = arquivo.relative_to(raiz).with_suffix("").as_posix()
        saida.append(Pagina(caminho, campos["titulo"], campos["tipo"], corpo.strip()))
    return saida


def sessoes(corpus: Path = CORPUS) -> dict[str, list[dict]]:
    """Os eventos de hook gravados de cada sessão, na ordem em que o Claude Code os mandaria."""
    return {arquivo.stem: json.loads(arquivo.read_text(encoding="utf-8"))
            for arquivo in sorted((corpus / "sessoes").glob("*.json"))}


def perguntas(arquivo: Path = PERGUNTAS) -> list[dict]:
    return json.loads(arquivo.read_text(encoding="utf-8"))


# --- C3: as palavras do título ------------------------------------------------------------------------------------

# Palavras que não carregam assunto: uma pergunta pode usá-las e ainda não ter nada do título.
PALAVRAS_VAZIAS = {
    "a", "o", "as", "os", "um", "uma", "uns", "umas", "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas",
    "por", "pelo", "pela", "pelos", "pelas", "para", "pra", "com", "sem", "sob", "sobre", "entre", "ate", "e", "ou",
    "que", "qual", "quais", "quanto", "quanta", "quantos", "quantas", "quem", "onde", "quando", "como", "porque",
    "se", "ao", "aos", "mais", "menos", "muito", "seu", "sua", "seus", "suas", "este", "esta", "esse", "essa", "isso",
    "isto", "ele", "ela", "eles", "elas", "ser", "sao", "foi", "tem", "ter", "vez", "acima", "abaixo", "cada", "todo",
    "toda", "nao", "sim", "ja", "so",
}
# Duas palavras com o mesmo começo contam como a mesma (balança e balanças, pesagem e pesagens): a checagem fica mais
# rigorosa, nunca mais frouxa.
TAMANHO_DO_RADICAL = 5


def normalizar(texto: str) -> str:
    """Minúsculas e sem acento: `Balança` e `balanca` são a mesma palavra."""
    decomposto = unicodedata.normalize("NFKD", texto.lower())
    return "".join(c for c in decomposto if not unicodedata.combining(c))


def palavras_significativas(texto: str) -> set[str]:
    return {p[:TAMANHO_DO_RADICAL] for p in re.findall(r"\w+", normalizar(texto)) if p not in PALAVRAS_VAZIAS}


def usa_palavra_do_titulo(pergunta: str, titulo: str) -> bool:
    return bool(palavras_significativas(pergunta) & palavras_significativas(titulo))


def sem_palavras_do_titulo(lista: list[dict], todas: list[Pagina]) -> list[str]:
    """Os ids das perguntas que não usam nenhuma palavra significativa do título da página que as responde."""
    titulos = {p.caminho: p.titulo for p in todas}
    return [q["id"] for q in lista if not usa_palavra_do_titulo(q["texto"], titulos[q["pagina"]])]


# --- C7: a correção pelo gabarito ---------------------------------------------------------------------------------


def linha_da_resposta(texto: str) -> str:
    """A última linha `RESPOSTA: …`; sem ela, o texto inteiro."""
    linhas = [linha.strip() for linha in texto.splitlines() if linha.strip().upper().startswith(MARCA_DA_RESPOSTA)]
    return linhas[-1][len(MARCA_DA_RESPOSTA):].strip() if linhas else texto


def contem(texto: str, trecho: str) -> bool:
    """O trecho como palavra inteira: `7` não casa com `17`, nem `2` com `2026`."""
    padrao = r"(?<!\w)" + re.escape(normalizar(trecho)) + r"(?!\w)"
    return re.search(padrao, normalizar(texto)) is not None


def corrigir(resposta: str, gabarito: dict) -> bool:
    """`valores`: um deles na linha da resposta. `trechos`: todos no texto da resposta. Nenhum modelo julga."""
    if "valores" in gabarito:
        linha = linha_da_resposta(resposta)
        return any(contem(linha, valor) for valor in gabarito["valores"])
    return all(contem(resposta, trecho) for trecho in gabarito["trechos"])


# --- C4: o diretório da memória -----------------------------------------------------------------------------------


class DiretorioRecusado(Exception):
    pass


def exigir_temporario(diretorio: Path, casa: Path | None = None) -> Path:
    """O diretório resolvido, desde que não seja o `~/.memoria` nem fique dentro dele."""
    casa = Path.home() if casa is None else casa
    pessoal = (casa / ".memoria").resolve()
    resolvido = Path(diretorio).resolve()
    if resolvido == pessoal or pessoal in resolvido.parents:
        raise DiretorioRecusado(f"a avaliação não roda sobre a memória pessoal: {resolvido}")
    return resolvido


# --- A carga ------------------------------------------------------------------------------------------------------


def binario_padrao() -> Path:
    nome = "memoria.exe" if os.name == "nt" else "memoria"
    for perfil in ("release", "debug"):
        if (RAIZ / "target" / perfil / nome).exists():
            return RAIZ / "target" / perfil / nome
    return RAIZ / "target" / "release" / nome


def ambiente(memoria_dir: Path, desligada: bool) -> dict:
    """O ambiente dos processos da memória. Na carga a captura precisa estar ligada, mesmo que quem roda a tenha
    desligado; nas perguntas, desligada, para que a avaliação não se capture."""
    env = {**os.environ, "MEMORIA_DIR": str(memoria_dir)}
    env.pop("MEMORIA_DESLIGADA", None)
    if desligada:
        env["MEMORIA_DESLIGADA"] = "1"
    return env


def preparar_projeto(pasta: Path) -> Path:
    """A pasta do projeto inventado: um git vazio com o remoto fixo, para o id do projeto ser sempre o mesmo."""
    projeto = pasta / "vindima"
    projeto.mkdir(parents=True, exist_ok=True)
    git = ["git", "-C", str(projeto)]
    subprocess.run([*git, "init", "-q"], check=True, capture_output=True)
    subprocess.run([*git, "remote", "remove", "origin"], capture_output=True)
    subprocess.run([*git, "remote", "add", "origin", REMOTO], check=True, capture_output=True)
    return projeto


def preparar_diretorio(memoria_dir: Path) -> Path:
    """Cria o diretório e grava a configuração. O servidor fica no ar a rodada inteira (o roteiro o encerra no fim), e a
    consolidação automática fica desligada, para que um `SessionEnd` da carga não chame modelo."""
    memoria_dir = exigir_temporario(memoria_dir)
    memoria_dir.mkdir(parents=True, exist_ok=True)
    configuracao = {"ocioso_minutos": 180, "consolidar": {"automatico": False}}
    (memoria_dir / "configuracao.json").write_text(json.dumps(configuracao), encoding="utf-8")
    return memoria_dir


class ClienteMcp:
    """O `memoria mcp` em stdio, como o Claude Code o usa: JSON-RPC, uma mensagem por linha."""

    def __init__(self, binario: Path, memoria_dir: Path, projeto: Path):
        self.processo = subprocess.Popen(
            [str(binario), "mcp"], cwd=projeto, env=ambiente(memoria_dir, desligada=True), stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf-8")
        self.proximo = 0
        self.pedir("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                  "clientInfo": {"name": "avaliacao", "version": "1"}})
        self.notificar("notifications/initialized")

    def notificar(self, metodo: str):
        self.processo.stdin.write(json.dumps({"jsonrpc": "2.0", "method": metodo}) + "\n")
        self.processo.stdin.flush()

    def pedir(self, metodo: str, parametros: dict) -> dict:
        self.proximo += 1
        pedido = {"jsonrpc": "2.0", "id": self.proximo, "method": metodo, "params": parametros}
        self.processo.stdin.write(json.dumps(pedido, ensure_ascii=False) + "\n")
        self.processo.stdin.flush()
        resposta = json.loads(self.processo.stdout.readline())
        if "error" in resposta:
            raise RuntimeError(f"{metodo}: {resposta['error']}")
        return resposta["result"]

    def ferramenta(self, nome: str, argumentos: dict) -> tuple[str, bool]:
        """O texto da ferramenta e se ele é erro."""
        resultado = self.pedir("tools/call", {"name": nome, "arguments": argumentos})
        return resultado["content"][0]["text"], bool(resultado.get("isError"))

    def fechar(self):
        self.processo.stdin.close()
        self.processo.wait(timeout=30)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.fechar()


def executar(comando: list[str], env: dict, entrada: str = "", timeout: float = 60,
             cwd: Path | None = None) -> tuple[int, str, str]:
    """Roda o comando com a entrada e as saídas em arquivos, e não em pipes. Um processo da memória pode subir o
    servidor, e no Windows o servidor herda os pipes do pai: esperar o fim deles esperaria o servidor encerrar."""
    with tempfile.TemporaryFile("w+", encoding="utf-8") as stdin, \
            tempfile.TemporaryFile("w+", encoding="utf-8") as stdout, \
            tempfile.TemporaryFile("w+", encoding="utf-8") as stderr:
        stdin.write(entrada)
        stdin.seek(0)
        codigo = subprocess.run(comando, env=env, stdin=stdin, stdout=stdout, stderr=stderr, timeout=timeout,
                                cwd=cwd).returncode
        stdout.seek(0)
        stderr.seek(0)
        return codigo, stdout.read(), stderr.read()


def subir_servidor(binario: Path, memoria_dir: Path):
    """Sobe o servidor desligado de qualquer pipe, e espera ele responder. Com ele no ar, o `memoria mcp` e o
    `memoria hook` não sobem outro, que herdaria os pipes de quem os chamou."""
    sinais = subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.DETACHED_PROCESS if os.name == "nt" else 0
    subprocess.Popen([str(binario), "servir"], env=ambiente(memoria_dir, desligada=True), stdin=subprocess.DEVNULL,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=sinais,
                     start_new_session=os.name != "nt")
    limite = time.monotonic() + 30
    while not (memoria_dir / "servidor.json").exists():
        if time.monotonic() > limite:
            raise RuntimeError(f"o servidor não subiu; veja {memoria_dir / 'servidor.log'}")
        time.sleep(0.1)


def estado(binario: Path, memoria_dir: Path) -> dict:
    """`memoria estado`, com o servidor já no ar."""
    for tentativa in range(3):
        codigo, saida, erro = executar([str(binario), "estado"], ambiente(memoria_dir, desligada=True))
        if codigo == 0:
            return json.loads(saida)
        time.sleep(1 + tentativa)
    raise RuntimeError(f"memoria estado falhou: {erro}")


def encerrar_servidor(memoria_dir: Path):
    """Encerra o servidor do diretório, se houver: o diretório temporário não fica preso a ele."""
    anuncio = memoria_dir / "servidor.json"
    try:
        pid = json.loads(anuncio.read_text(encoding="utf-8"))["pid"]
    except (OSError, ValueError, KeyError):
        return
    try:
        os.kill(pid, signal.SIGTERM)
    except OSError:
        pass
    for _ in range(50):
        if not anuncio.exists():
            return
        time.sleep(0.1)
    # No Windows o SIGTERM vira TerminateProcess, e o processo morto não apaga o próprio anúncio. A pausa deixa o
    # sistema soltar a trava antes de outro servidor tentar pegá-la.
    anuncio.unlink(missing_ok=True)
    time.sleep(1)


def evento_no_projeto(evento: dict, projeto: Path) -> dict:
    """O evento gravado com o `cwd` trocado pela pasta do projeto temporário."""
    def trocar(valor):
        if isinstance(valor, str):
            return valor.replace(CWD_GRAVADO, projeto.as_posix())
        if isinstance(valor, dict):
            return {k: trocar(v) for k, v in valor.items()}
        if isinstance(valor, list):
            return [trocar(v) for v in valor]
        return valor
    return trocar(evento)


def carregar(binario: Path, memoria_dir: Path, projeto: Path, corpus: Path = CORPUS) -> dict:
    """Carrega o corpus no diretório e devolve o `memoria estado` depois da carga."""
    memoria_dir = preparar_diretorio(memoria_dir)
    subir_servidor(binario, memoria_dir)
    todas = paginas(corpus)
    with ClienteMcp(binario, memoria_dir, projeto) as mcp:
        for p in todas:
            texto, erro = mcp.ferramenta("memoria_escrever_pagina", {
                "caminho": p.caminho, "titulo": p.titulo, "corpo": p.corpo, "tipo": p.tipo})
            if erro:
                raise RuntimeError(f"a página {p.caminho} não entrou: {texto}")
    gravadas = sessoes(corpus)
    for eventos in gravadas.values():
        for evento in eventos:
            executar([str(binario), "hook"], ambiente(memoria_dir, desligada=False),
                     json.dumps(evento_no_projeto(evento, projeto)), timeout=30)
    # Um evento que não achou o servidor a tempo foi para a fila, que o servidor só drena ao subir.
    fila = memoria_dir / "fila"
    if fila.exists() and any(fila.glob("*.json")):
        encerrar_servidor(memoria_dir)
        subir_servidor(binario, memoria_dir)
    # As contagens vêm de índices que andam atrás do registro: espera-se que alcancem antes de dizer que faltou algo.
    limite = time.monotonic() + SEGUNDOS_PARA_AS_CONTAGENS
    while True:
        final = estado(binario, memoria_dir)
        if final["sessoes"] >= len(gravadas) and final["paginas"] >= len(todas) + len(gravadas):
            return final
        if time.monotonic() > limite:
            raise RuntimeError(f"a carga não chegou inteira: {final}")
        time.sleep(1)


def tem_sentido(binario: Path, memoria_dir: Path, projeto: Path) -> bool:
    """Se o binário foi compilado com a feature `sentido`. Num diretório sem o modelo, `memoria_semelhantes` diz qual
    das duas coisas falta."""
    with ClienteMcp(binario, memoria_dir, projeto) as mcp:
        texto, erro = mcp.ferramenta("memoria_semelhantes", {"texto": "teste"})
    return not (erro and SEM_A_FEATURE in texto)


def esperar_o_indice(binario: Path, memoria_dir: Path, projeto: Path, texto: str):
    """Espera a busca pelo sentido responder: antes disso a base `memoria+sentido` seria só por palavra."""
    limite = time.monotonic() + SEGUNDOS_PARA_O_INDICE
    while time.monotonic() < limite:
        with ClienteMcp(binario, memoria_dir, projeto) as mcp:
            resposta, erro = mcp.ferramenta("memoria_semelhantes", {"texto": texto})
        if not erro and "<memoria" in resposta:
            return
        time.sleep(5)
    raise RuntimeError(f"a busca pelo sentido não respondeu em {SEGUNDOS_PARA_O_INDICE} s")


# --- A execução ---------------------------------------------------------------------------------------------------


@dataclass
class Execucao:
    base: str
    pergunta: str
    resposta: str
    acerto: bool
    chamadas: list = field(default_factory=list)
    tokens_de_entrada: int = 0
    tokens_de_saida: int = 0
    tokens_lidos_do_cache: int = 0
    tokens_gravados_no_cache: int = 0
    custo: float = 0.0
    segundos: float = 0.0
    erro: str = ""

    def tokens(self) -> int:
        return (self.tokens_de_entrada + self.tokens_de_saida + self.tokens_lidos_do_cache
                + self.tokens_gravados_no_cache)


@dataclass
class Base:
    """Uma base da avaliação: sem a memória, ou com ela num diretório já carregado."""
    nome: str
    memoria_dir: Path | None = None


def configuracao_mcp(base: Base, binario: Path) -> dict:
    if base.memoria_dir is None:
        return {"mcpServers": {}}
    return {"mcpServers": {"memoria": {
        "command": str(binario), "args": ["mcp"],
        "env": {"MEMORIA_DIR": str(base.memoria_dir), "MEMORIA_DESLIGADA": "1"},
    }}}


def comando_claude(programa: str, pergunta: str, configuracao: Path, base: Base, modelo: str) -> list[str]:
    """`claude -p` numa sessão nova. `--strict-mcp-config` vale nas duas bases: nenhum servidor MCP do usuário entra,
    e a base sem a memória fica sem nenhum."""
    comando = [programa, "-p", pergunta, "--output-format", "stream-json", "--verbose", "--model", modelo,
               "--append-system-prompt", INSTRUCAO, "--mcp-config", str(configuracao), "--strict-mcp-config",
               "--disallowedTools", *FERRAMENTAS_PROIBIDAS]
    if base.memoria_dir is not None:
        comando += ["--allowedTools", "mcp__memoria"]
    return comando


def interpretar(linhas: list[str]) -> dict:
    """Do stream-json do `claude -p`: as chamadas de ferramenta, a resposta, os tokens e o custo."""
    saida = {"chamadas": [], "resposta": "", "erro": ""}
    for linha in linhas:
        try:
            mensagem = json.loads(linha)
        except ValueError:
            continue
        if mensagem.get("type") == "assistant":
            for bloco in mensagem.get("message", {}).get("content", []):
                if bloco.get("type") == "tool_use":
                    saida["chamadas"].append({"ferramenta": bloco.get("name", ""), "entrada": bloco.get("input", {})})
        elif mensagem.get("type") == "result":
            uso = mensagem.get("usage", {})
            saida.update(
                resposta=mensagem.get("result", "") or "",
                erro="" if not mensagem.get("is_error") else str(mensagem.get("subtype", "erro")),
                tokens_de_entrada=uso.get("input_tokens", 0),
                tokens_de_saida=uso.get("output_tokens", 0),
                tokens_lidos_do_cache=uso.get("cache_read_input_tokens", 0),
                tokens_gravados_no_cache=uso.get("cache_creation_input_tokens", 0),
                custo=mensagem.get("total_cost_usd", 0.0),
            )
    return saida


class ExecutorClaude:
    """Cada pergunta numa sessão nova do `claude -p`, na pasta do projeto inventado."""

    def __init__(self, binario: Path, projeto: Path, pasta: Path, modelo: str = MODELO):
        programa = shutil.which("claude")
        if programa is None:
            raise SystemExit("o claude não está no PATH")
        self.programa, self.binario, self.projeto, self.pasta, self.modelo = programa, binario, projeto, pasta, modelo

    def responder(self, base: Base, pergunta: dict) -> tuple[Execucao, list[str]]:
        configuracao = self.pasta / f"mcp-{base.nome}.json"
        configuracao.write_text(json.dumps(configuracao_mcp(base, self.binario)), encoding="utf-8")
        comando = comando_claude(self.programa, pergunta["texto"], configuracao, base, self.modelo)
        env = ambiente(base.memoria_dir or self.pasta, desligada=True)
        inicio = time.monotonic()
        try:
            codigo, saida, erro = executar(comando, env, timeout=SEGUNDOS_POR_PERGUNTA, cwd=self.projeto)
            linhas, falha = saida.splitlines(), (erro.strip() if codigo else "")
        except subprocess.TimeoutExpired:
            linhas, falha = [], f"passou de {SEGUNDOS_POR_PERGUNTA} s"
        lido = interpretar(linhas)
        lido["erro"] = lido["erro"] or falha
        execucao = Execucao(base=base.nome, pergunta=pergunta["id"], acerto=corrigir(lido["resposta"],
                            pergunta["gabarito"]), segundos=time.monotonic() - inicio, **lido)
        return execucao, linhas


class ExecutorSimulado:
    """Sem modelo: a base com a memória responde o gabarito, a sem ela responde NÃO SEI. Prova a carga, a correção e
    o relatório sem gastar a assinatura."""

    def responder(self, base: Base, pergunta: dict) -> tuple[Execucao, list[str]]:
        gabarito = pergunta["gabarito"]
        certa = (gabarito.get("valores") or gabarito.get("trechos"))[0]
        resposta = f"{MARCA_DA_RESPOSTA} NÃO SEI" if base.memoria_dir is None else f"{MARCA_DA_RESPOSTA} {certa}"
        return Execucao(base=base.nome, pergunta=pergunta["id"], resposta=resposta,
                        acerto=corrigir(resposta, gabarito)), []


def gravar(execucao: Execucao, transcricao: list[str], pasta: Path):
    pasta.mkdir(parents=True, exist_ok=True)
    dados = {**asdict(execucao), "transcricao": transcricao}
    arquivo = pasta / f"{execucao.base}-{execucao.pergunta}.json"
    arquivo.write_text(json.dumps(dados, ensure_ascii=False, indent=2), encoding="utf-8")


def rodar(executor, bases: list[Base], lista: list[dict], pasta: Path, paralelo: int = 2) -> list[Execucao]:
    tarefas = [(base, p) for p in lista for base in bases]

    def uma(tarefa):
        base, p = tarefa
        execucao, transcricao = executor.responder(base, p)
        gravar(execucao, transcricao, pasta)
        print(f"{p['id']} {base.nome:16} {'certo' if execucao.acerto else 'ERRADO':6} {len(execucao.chamadas):2} "
              f"chamadas {execucao.segundos:6.1f} s  {linha_da_resposta(execucao.resposta)[:80]}", flush=True)
        return execucao

    with ThreadPoolExecutor(paralelo) as executor_de_tarefas:
        return list(executor_de_tarefas.map(uma, tarefas))


def gravadas(pasta: Path, lista: list[dict]) -> list[Execucao]:
    """Todas as execuções gravadas numa rodada, de qualquer base, para as perguntas dadas."""
    ids = {p["id"] for p in lista}
    saida = []
    for arquivo in sorted(pasta.glob("*.json")):
        dados = json.loads(arquivo.read_text(encoding="utf-8"))
        if isinstance(dados, dict) and dados.get("pergunta") in ids:
            dados.pop("transcricao", None)
            saida.append(Execucao(**dados))
    return saida


# --- O relatório --------------------------------------------------------------------------------------------------


def relatorio(execucoes: list[Execucao], lista: list[dict], rodada: str, modelo: str = MODELO,
              simulado: bool = False) -> str:
    ordem = [SEM_MEMORIA, MEMORIA, MEMORIA_SENTIDO]
    bases = sorted({e.base for e in execucoes}, key=lambda b: (ordem.index(b) if b in ordem else len(ordem), b))
    sem_titulo = sem_palavras_do_titulo(lista, paginas())
    linhas = [
        f"# A memória do Claude Code com e sem ela — {date.today().isoformat()}",
        "",
        f"Gerado por `exemplos/memoria/avaliar.py` (spec 67), rodada `{rodada}`. Modelo `{modelo}`, cada pergunta numa "
        f"sessão nova do `claude -p`. {len(lista)} perguntas com gabarito sobre um projeto inventado "
        "(`exemplos/memoria/corpus/`); a correção procura o valor exato ou o trecho obrigatório na resposta, sem outro "
        f"modelo julgando. {len(sem_titulo)} das {len(lista)} perguntas não usam nenhuma palavra significativa do "
        "título da página que as responde. As transcrições ficam em `dados/memoria/rodadas/`.",
        "",
        *(["**Rodada simulada**: nenhum modelo foi chamado; as respostas vêm do gabarito.", ""] if simulado else []),
        "| Base | Acertos | Chamadas (média) | Tokens de entrada | Tokens de saída | Tempo (média) | Custo |",
        "|---|---|---|---|---|---|---|",
    ]
    for b in bases:
        es = [e for e in execucoes if e.base == b]
        entrada = sum(e.tokens_de_entrada + e.tokens_lidos_do_cache + e.tokens_gravados_no_cache for e in es)
        linhas.append(
            f"| {b} | {sum(e.acerto for e in es)}/{len(es)} ({100 * sum(e.acerto for e in es) / len(es):.0f}%) | "
            f"{sum(len(e.chamadas) for e in es) / len(es):.1f} | {entrada:,} | {sum(e.tokens_de_saida for e in es):,} | "
            f"{sum(e.segundos for e in es) / len(es):.1f} s | US$ {sum(e.custo for e in es):.4f} |")
    linhas += ["", "## Pergunta a pergunta", "",
               "Cada célula: acerto, chamadas de ferramenta, tokens (entrada, cache e saída) e custo.", "",
               "| Pergunta | Sem palavra do título | " + " | ".join(bases) + " |", "|---|---|" + "---|" * len(bases)]
    for p in lista:
        celulas = []
        for b in bases:
            e = next((e for e in execucoes if e.base == b and e.pergunta == p["id"]), None)
            celulas.append("—" if e is None else
                           f"{'✅' if e.acerto else '❌'} {len(e.chamadas)} ch., {e.tokens():,} tok, US$ {e.custo:.4f}")
        linhas.append(f"| {p['id']} | {'sim' if p['id'] in sem_titulo else 'não'} | " + " | ".join(celulas) + " |")
    erros = [e for e in execucoes if e.erro]
    if erros:
        linhas += ["", "## Execuções com erro", ""] + [f"- {e.base} {e.pergunta}: {e.erro[:200]}" for e in erros]
    return "\n".join(linhas) + "\n"


# --- O roteiro ----------------------------------------------------------------------------------------------------


def montar_bases(binario: Path, raiz: Path, projeto: Path, escolhidas: set[str] | None,
                 modelo_sentido: Path) -> list[Base]:
    """Carrega o corpus em um diretório por base com memória. A base `memoria+sentido` só existe com a feature
    `sentido` compilada, e roda num diretório com o modelo; a `memoria` fica sem ele, só por palavra."""
    bases = [Base(SEM_MEMORIA)]
    precisa = escolhidas is None or bool(escolhidas & {MEMORIA, MEMORIA_SENTIDO})
    if not precisa:
        return bases
    so_palavra = raiz / PASTA_SO_PALAVRA
    carregar(binario, so_palavra, projeto)
    bases.append(Base(MEMORIA, so_palavra))
    if not tem_sentido(binario, so_palavra, projeto):
        print("o binário não tem a feature `sentido`: a base memoria+sentido fica de fora", flush=True)
    elif escolhidas is None or MEMORIA_SENTIDO in escolhidas:
        if not modelo_sentido.is_dir():
            raise SystemExit(f"sem o modelo em {modelo_sentido}: rode `memoria modelo baixar` ou passe "
                             "--modelo-sentido")
        # O corpus entra antes do modelo: com ele, o servidor vetoriza enquanto os hooks escrevem, e um hook que passa
        # do prazo perde o evento. O servidor só lê o modelo ao subir, por isso ele é reiniciado depois da cópia.
        com_sentido = raiz / PASTA_COM_SENTIDO
        carregar(binario, com_sentido, projeto)
        encerrar_servidor(com_sentido)
        shutil.copytree(modelo_sentido, com_sentido / "modelo", dirs_exist_ok=True)
        subir_servidor(binario, com_sentido)
        esperar_o_indice(binario, com_sentido, projeto, paginas()[0].titulo)
        bases.append(Base(MEMORIA_SENTIDO, com_sentido))
    return [b for b in bases if escolhidas is None or b.nome in escolhidas]


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--perguntas")
    args.add_argument("--bases", help=f"lista separada por vírgula de {SEM_MEMORIA}, {MEMORIA} e {MEMORIA_SENTIDO}")
    args.add_argument("--rodada", default=datetime.now().strftime("%Y%m%d-%H%M%S"))
    args.add_argument("--relatorio", type=Path)
    args.add_argument("--binario", type=Path, default=binario_padrao())
    args.add_argument("--modelo", default=MODELO)
    args.add_argument("--modelo-sentido", type=Path, default=Path.home() / ".memoria" / "modelo")
    args.add_argument("--memoria-dir", type=Path, help="onde carregar o corpus; padrão: uma pasta temporária nova")
    args.add_argument("--paralelo", type=int, default=2)
    args.add_argument("--simulado", action="store_true")
    args.add_argument("--autorizada", action="store_true")
    args.add_argument("--so-relatorio", action="store_true")
    a = args.parse_args()
    lista = perguntas()
    if a.perguntas:
        ids = set(a.perguntas.split(","))
        lista = [p for p in lista if p["id"] in ids]
    pasta = RODADAS / a.rodada
    pasta.mkdir(parents=True, exist_ok=True)
    if a.so_relatorio:
        execucoes = gravadas(pasta, lista)
    else:
        if not a.simulado and not a.autorizada:
            raise SystemExit("a rodada real usa a assinatura do Claude Code: passe --autorizada, ou --simulado")
        raiz = a.memoria_dir or Path(tempfile.mkdtemp(prefix="memoria-avaliacao-"))
        try:
            raiz = exigir_temporario(raiz)
        except DiretorioRecusado as e:
            raise SystemExit(str(e)) from e
        projeto = preparar_projeto(raiz)
        escolhidas = set(a.bases.split(",")) if a.bases else None
        try:
            bases = montar_bases(a.binario, raiz, projeto, escolhidas, a.modelo_sentido)
            executor = ExecutorSimulado() if a.simulado else ExecutorClaude(a.binario, projeto, pasta, a.modelo)
            execucoes = rodar(executor, bases, lista, pasta, a.paralelo)
        finally:
            # Também quando a montagem falha no meio: um diretório já carregado não fica com o servidor no ar.
            for diretorio in (raiz / PASTA_SO_PALAVRA, raiz / PASTA_COM_SENTIDO):
                encerrar_servidor(diretorio)
    texto = relatorio(execucoes, lista, a.rodada, a.modelo, a.simulado)
    (pasta / "relatorio.md").write_text(texto, encoding="utf-8")
    destino = a.relatorio
    if destino is None and not a.simulado and not a.so_relatorio:
        destino = RAIZ / "docs" / "medicoes" / f"{date.today().isoformat()}-memoria.md"
    if destino is not None:
        destino.write_text(texto, encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    print(texto)


if __name__ == "__main__":
    main()
