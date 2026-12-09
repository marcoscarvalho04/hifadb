"""Roda as perguntas da avaliação nas duas bases e escreve o relatório (spec 43).

Uso: uv run --group agente python exemplos/camara/avaliar.py [--base ecossistema|sqlite|ambas] [--perguntas p01,p02]
       [--rodada nome] [--relatorio docs/medicoes/<data>-agente.md] [--endereco 127.0.0.1:7400]
       [--anterior <rodada>]   (põe as execuções do ecossistema daquela rodada ao lado, para comparar; spec 47)
       [--sem-manual]          (os agentes sem o texto escrito à mão sobre os dados; spec 52)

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
from ferramentas import Ecossistema, Sqlite  # noqa: E402

RAIZ = Path(__file__).resolve().parents[2]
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


def relatorio(execucoes: list[agente.Execucao], perguntas: list[dict], rodada: str, sem_manual: bool = False) -> str:
    por_id = {p["id"]: p for p in perguntas}
    bases = sorted({e.base for e in execucoes})
    linhas = [
        f"# O agente nos dados da Câmara — {date.today().isoformat()}",
        "",
        f"Gerado por `exemplos/camara/avaliar.py` (spec 43), rodada `{rodada}`. Modelo `{agente.MODELO}`, esforço "
        f"`{agente.ESFORCO}`, até {agente.MAXIMO_DE_CHAMADAS} chamadas de ferramenta por pergunta, resultados cortados "
        f"em {20_000} caracteres. {len(perguntas)} perguntas com gabarito calculado no SQLite "
        "(`exemplos/camara/perguntas.json`); a correção compara entidades e valor, sem outro modelo julgando. As "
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
    return "\n".join(linhas) + "\n"


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--base", default="ambas", choices=["ambas", "ecossistema", "sqlite"])
    args.add_argument("--perguntas")
    args.add_argument("--rodada", default=datetime.now().strftime("%Y%m%d-%H%M%S"))
    args.add_argument("--relatorio", type=Path)
    args.add_argument("--endereco", default="127.0.0.1:7400")
    args.add_argument("--anterior")
    args.add_argument("--sem-manual", action="store_true")
    a = args.parse_args()
    perguntas = json.loads((Path(__file__).resolve().parent / "perguntas.json").read_text(encoding="utf-8"))
    if a.perguntas:
        escolhidas = set(a.perguntas.split(","))
        perguntas = [p for p in perguntas if p["id"] in escolhidas]
    bases = {}
    if a.base in ("ambas", "ecossistema"):
        bases["ecossistema"] = Ecossistema(a.endereco, a.sem_manual)
    if a.base in ("ambas", "sqlite"):
        bases["sqlite"] = Sqlite(RAIZ / "dados" / "camara" / "camara.sqlite")
    pasta = RAIZ / "dados" / "camara" / "rodadas" / a.rodada
    execucoes = rodar(agente.cliente(), bases, perguntas, pasta, sem_manual=a.sem_manual)
    if a.anterior:
        execucoes += anteriores(a.anterior, perguntas)
    texto = relatorio(execucoes, perguntas, a.rodada, a.sem_manual)
    (pasta / "relatorio.md").write_text(texto, encoding="utf-8")
    if a.relatorio:
        a.relatorio.write_text(texto, encoding="utf-8")
    print(texto)


if __name__ == "__main__":
    main()
