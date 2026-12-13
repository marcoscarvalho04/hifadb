"""Roda as perguntas da avaliação nas duas bases e escreve o relatório (spec 43).

Uso: uv run --group agente python exemplos/camara/avaliar.py [--base ecossistema|sqlite|ambas] [--perguntas p01,p02]
       [--rodada nome] [--relatorio docs/medicoes/<data>-agente.md] [--endereco 127.0.0.1:7400]
       [--anterior <rodada>]   (põe as execuções do ecossistema daquela rodada ao lado, para comparar; spec 47)
       [--sem-manual]          (os agentes sem o texto escrito à mão sobre os dados; spec 52)
       [--conjunto sentido]    (as perguntas por sentido, exemplos/camara/perguntas_por_sentido.json; spec 59)
       [--sentido]             (a base ecossistema com a ferramenta semelhantes; spec 59)
       [--base rag]            (o RAG comum: os documentos de /semelhantes e uma chamada só ao modelo; spec 59)
       [--so-relatorio]        (não roda nada: refaz o relatório com todas as execuções gravadas na rodada)

A porta precisa estar no ar com a carga da spec 42, e `dados/camara/camara.sqlite` montado.
"""

import argparse
import json
import sys
from concurrent.futures import ThreadPoolExecutor
from datetime import date, datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import agente  # noqa: E402
from ferramentas import Ecossistema, Rag, Sqlite  # noqa: E402

RAIZ = Path(__file__).resolve().parents[2]
# Os conjuntos de perguntas: as da spec 47, com nomes, e as por sentido, da spec 59.
CONJUNTOS = {"nomes": "perguntas.json", "sentido": "perguntas_por_sentido.json"}
# Claude Sonnet 5.5, dólares por milhão de tokens.
PRECO = {"entrada": 2.00, "saida": 10.00, "cache_lido": 0.10, "cache_gravado": 2.50}


def custo(e: agente.Execucao) -> float:
    return (e.tokens_de_entrada * PRECO["entrada"] + e.tokens_de_saida * PRECO["saida"]
            + e.tokens_lidos_do_cache * PRECO["cache_lido"] + e.tokens_gravados_no_cache * PRECO["cache_gravado"]) / 1e6


def rodar(cliente, bases: dict, perguntas: list[dict], pasta: Path, paralelo: int = 4,
          sem_manual: bool = False) -> list[agente.Execucao]:
    tarefas = [(nome, p) for p in perguntas for nome in bases]

    def uma(tarefa):
        nome, p = tarefa
        e = agente.responder(cliente, nome, bases[nome], p, sem_manual)
        agente.gravar(e, pasta)
        print(f"{p['id']} {nome:11} {'certo' if e.acerto else 'ERRADO':6} {len(e.chamadas):2} chamadas "
              f"{e.segundos:6.1f} s  {e.resposta}", flush=True)
        return e

    with ThreadPoolExecutor(paralelo) as executor:
        return list(executor.map(uma, tarefas))


def gravadas(pasta: Path, perguntas: list[dict]) -> list[agente.Execucao]:
    """Todas as execuções gravadas numa rodada, de qualquer base, para as perguntas dadas."""
    ids = {p["id"] for p in perguntas}
    saida = []
    for arquivo in sorted(pasta.glob("*.json")):
        dados = json.loads(arquivo.read_text(encoding="utf-8"))
        if dados.get("pergunta") in ids:
            dados.pop("transcricao", None)
            saida.append(agente.Execucao(**dados))
    return saida


def anteriores(rodada: str, perguntas: list[dict]) -> list[agente.Execucao]:
    """As execuções do ecossistema de uma rodada anterior, como a base `ecossistema (<rodada>)`."""
    pasta = RAIZ / "dados" / "camara" / "rodadas" / rodada
    saida = []
    for p in perguntas:
        arquivo = pasta / f"ecossistema-{p['id']}.json"
        if arquivo.exists():
            dados = json.loads(arquivo.read_text(encoding="utf-8"))
            dados.pop("transcricao", None)
            dados["base"] = f"ecossistema ({rodada})"
            saida.append(agente.Execucao(**dados))
    return saida


def relatorio(execucoes: list[agente.Execucao], perguntas: list[dict], rodada: str, sem_manual: bool = False,
              arquivo: str = CONJUNTOS["nomes"]) -> str:
    por_id = {p["id"]: p for p in perguntas}
    bases = sorted({e.base for e in execucoes})
    linhas = [
        f"# O agente nos dados da Câmara — {date.today().isoformat()}",
        "",
        f"Gerado por `exemplos/camara/avaliar.py` (spec 43), rodada `{rodada}`. Modelo `{agente.MODELO}`, esforço "
        f"`{agente.ESFORCO}`, até {agente.MAXIMO_DE_CHAMADAS} chamadas de ferramenta por pergunta, resultados cortados "
        f"em {20_000} caracteres. {len(perguntas)} perguntas com gabarito calculado no SQLite "
        f"(`exemplos/camara/{arquivo}`); a correção compara entidades e valor, sem outro modelo julgando. As "
        "transcrições ficam em `dados/camara/rodadas/`.",
        "",
        *(["**Sem manual** (spec 52): os agentes não recebem o texto escrito à mão sobre os dados. O do ecossistema "
           "aprende pela ferramenta `dominio`; o do SQLite, pelo `esquema`.", ""] if sem_manual else []),
        "| Base | Acertos | Chamadas (média) | Tokens de entrada | Tokens de saída | Tempo (média) | Custo estimado |",
        "|---|---|---|---|---|---|---|",
    ]
    for b in bases:
        es = [e for e in execucoes if e.base == b]
        if not es:
            continue
        entrada = sum(e.tokens_de_entrada + e.tokens_lidos_do_cache + e.tokens_gravados_no_cache for e in es)
        linhas.append(
            f"| {b} | {sum(e.acerto for e in es)}/{len(es)} | {sum(len(e.chamadas) for e in es) / len(es):.1f} | "
            f"{entrada:,} | {sum(e.tokens_de_saida for e in es):,} | {sum(e.segundos for e in es) / len(es):.1f} s | "
            f"US$ {sum(custo(e) for e in es):.2f} |")
    linhas += ["", "## Por categoria e por identificador", "",
               "| Recorte | " + " | ".join(bases) + " |", "|---|" + "---|" * len(bases)]
    recortes = sorted({p["categoria"] for p in perguntas})
    for r in recortes:
        celulas = []
        for b in bases:
            es = [e for e in execucoes if e.base == b and por_id[e.pergunta]["categoria"] == r]
            celulas.append(f"{sum(e.acerto for e in es)}/{len(es)}")
        linhas.append(f"| {r} | " + " | ".join(celulas) + " |")
    for com_id, rotulo in ((True, "com identificador"), (False, "só com nomes")):
        celulas = []
        for b in bases:
            es = [e for e in execucoes if e.base == b and por_id[e.pergunta]["com_identificador"] == com_id]
            celulas.append(f"{sum(e.acerto for e in es)}/{len(es)}")
        linhas.append(f"| **{rotulo}** | " + " | ".join(celulas) + " |")
    linhas += ["", "## Pergunta a pergunta", "",
               "| Pergunta | Categoria | Id. | " + " | ".join(bases) + " |", "|---|---|---|" + "---|" * len(bases)]
    for p in perguntas:
        celulas = []
        for b in bases:
            e = next((e for e in execucoes if e.base == b and e.pergunta == p["id"]), None)
            celulas.append("—" if e is None else
                           f"{'✅' if e.acerto else '❌'} {len(e.chamadas)} ch., {e.segundos:.0f} s")
        linhas.append(f"| {p['id']} | {p['categoria']} | {'sim' if p['com_identificador'] else 'não'} | "
                      + " | ".join(celulas) + " |")
    linhas += textos_dos_semelhantes(execucoes, perguntas)
    return "\n".join(linhas) + "\n"


def textos_dos_semelhantes(execucoes: list[agente.Execucao], perguntas: list[dict]) -> list[str]:
    """Pergunta a pergunta, com que textos cada base chamou `semelhantes` (spec 59, C10)."""
    bases = sorted({e.base for e in execucoes if any(c["ferramenta"] == "semelhantes" for c in e.chamadas)}
                   | {e.base for e in execucoes if e.base == "rag" or e.base.endswith("+semelhantes")})
    if not bases:
        return []
    linhas = ["", "## Os textos dados a `semelhantes`", "",
              "| Pergunta | " + " | ".join(bases) + " |", "|---|" + "---|" * len(bases)]
    for p in perguntas:
        celulas = []
        for b in bases:
            e = next((e for e in execucoes if e.base == b and e.pergunta == p["id"]), None)
            textos = [] if e is None else [c["entrada"].get("texto", "") for c in e.chamadas
                                            if c["ferramenta"] == "semelhantes"]
            celulas.append("—" if e is None else ("não chamou" if not textos else
                           "; ".join(f"“{t.replace('|', '/')}”" for t in textos)))
        linhas.append(f"| {p['id']} | " + " | ".join(celulas) + " |")
    return linhas


def montar_bases(escolha: str, endereco: str, sem_manual: bool = False, sentido: bool = False) -> dict:
    nomes = ["ecossistema", "sqlite"] if escolha == "ambas" else escolha.split(",")
    desconhecidas = set(nomes) - {"ecossistema", "sqlite", "rag"}
    if desconhecidas:
        raise SystemExit(f"base desconhecida: {', '.join(sorted(desconhecidas))}")
    bases = {}
    for nome in nomes:
        if nome == "ecossistema":
            bases["ecossistema+semelhantes" if sentido else "ecossistema"] = Ecossistema(endereco, sem_manual, sentido)
        elif nome == "sqlite":
            bases["sqlite"] = Sqlite(RAIZ / "dados" / "camara" / "camara.sqlite")
        else:
            bases["rag"] = Rag(endereco)
    return bases


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--base", default="ambas",
                      help="ambas, ou uma lista separada por vírgula de ecossistema, sqlite e rag")
    args.add_argument("--perguntas")
    args.add_argument("--rodada", default=datetime.now().strftime("%Y%m%d-%H%M%S"))
    args.add_argument("--relatorio", type=Path)
    args.add_argument("--endereco", default="127.0.0.1:7400")
    args.add_argument("--anterior")
    args.add_argument("--sem-manual", action="store_true")
    args.add_argument("--conjunto", default="nomes", choices=sorted(CONJUNTOS))
    args.add_argument("--sentido", action="store_true")
    args.add_argument("--so-relatorio", action="store_true")
    a = args.parse_args()
    perguntas = json.loads((Path(__file__).resolve().parent / CONJUNTOS[a.conjunto]).read_text(encoding="utf-8"))
    if a.perguntas:
        escolhidas = set(a.perguntas.split(","))
        perguntas = [p for p in perguntas if p["id"] in escolhidas]
    pasta = RAIZ / "dados" / "camara" / "rodadas" / a.rodada
    if a.so_relatorio:
        execucoes = gravadas(pasta, perguntas)
    else:
        bases = montar_bases(a.base, a.endereco, a.sem_manual, a.sentido)
        execucoes = rodar(agente.cliente(), bases, perguntas, pasta, sem_manual=a.sem_manual)
    if a.anterior:
        execucoes += anteriores(a.anterior, perguntas)
    texto = relatorio(execucoes, perguntas, a.rodada, a.sem_manual, CONJUNTOS[a.conjunto])
    (pasta / "relatorio.md").write_text(texto, encoding="utf-8")
    if a.relatorio:
        a.relatorio.write_text(texto, encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    print(texto)


if __name__ == "__main__":
    main()
