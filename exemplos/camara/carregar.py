"""Carrega os dados abertos da Câmara no ecossistema, pela porta (spec 42).

Uso: python exemplos/camara/carregar.py [--endereco 127.0.0.1:7400] [--ano 2024] [--medir docs/medicoes/<arquivo>.md]

A porta precisa estar no ar (`cargo run --release -p porta -- exemplos/camara/no.json`). Cada acontecimento leva uma
chave de idempotência derivada da sua origem: rodar de novo sobre o mesmo ecossistema não duplica nada.
"""

import argparse
import copy
import http.client
import json
import sys
import time
import urllib.parse
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import fontes  # noqa: E402

TOKEN = "t-carga-camara"
# A finalidade do nome de um fornecedor pessoa física no cofre, e o propósito com que a carga o guarda (spec 55).
FINALIDADE = "prestacao_de_contas"
# O corpo de um pedido à porta vai até 1 MiB (porta/src/http.rs); o lote fica bem abaixo.
BYTES_POR_LOTE = 700_000


class Porta:
    def __init__(self, endereco: str, token: str):
        host, porta = endereco.rsplit(":", 1)
        self.conexao = http.client.HTTPConnection(host, int(porta), timeout=120)
        self.token = token

    def pedir(self, metodo: str, caminho: str, corpo=None):
        dados = None if corpo is None else json.dumps(corpo, ensure_ascii=False).encode()
        cabecalhos = {"Authorization": f"Bearer {self.token}", "Content-Type": "application/json"}
        self.conexao.request(metodo, caminho, body=dados, headers=cabecalhos)
        resposta = self.conexao.getresponse()
        conteudo = json.loads(resposta.read() or b"null")
        return resposta.status, conteudo


def lotes(acontecimentos: list[dict]):
    lote, tamanho = [], 0
    for a in acontecimentos:
        n = len(json.dumps(a, ensure_ascii=False).encode())
        if lote and tamanho + n > BYTES_POR_LOTE:
            yield lote
            lote, tamanho = [], 0
        lote.append(a)
        tamanho += n
    if lote:
        yield lote


def _pedir(porta: Porta, metodo: str, caminho: str, corpo=None):
    status, resposta = porta.pedir(metodo, caminho, corpo)
    if status != 200:
        raise SystemExit(f"a porta recusou {metodo} {caminho}: {status} {resposta}")
    return resposta


def _referencia_guardada(porta: Porta, entidade: str) -> str | None:
    """A referência ao cofre que uma carga anterior já gravou para o nome desta pessoa, se gravou."""
    consulta = urllib.parse.urlencode(
        {"entidade": entidade, "relacao": "nome_da_pessoa_fornecedora", "proposito": "consultar"})
    status, resposta = porta.pedir("GET", f"/ler?{consulta}")
    valor = resposta.get("valor") if status == 200 and resposta else None
    return valor["v"] if valor else None


def resolver(porta: Porta, carga: fontes.Carga, guardar: bool = True) -> list[dict]:
    """Os acontecimentos da carga com cada marcador de titular trocado pelo identificador que o cofre emite (spec 55).

    Com `guardar`, o nome da pessoa vai para o cofre e o acontecimento leva só a referência; uma carga repetida reusa a
    referência já gravada. Sem `guardar` (a base SQLite), o nome sai do acontecimento.
    """
    identificadores: dict[str, str] = {}

    def identificar(texto: str) -> str:
        titular = fontes.de_marcador(texto)
        if titular is None:
            return texto
        if texto not in identificadores:
            tipo, chave = titular
            identificadores[texto] = _pedir(porta, "POST", "/titular",
                                            {"tipo": tipo, "chave": chave, "proposito": FINALIDADE})["entidade"]
        return identificadores[texto]

    resolvidos = []
    for a in carga.acontecimentos:
        marcadores = [v for v in a["papeis"].values() if fontes.de_marcador(v)]
        if not marcadores:
            resolvidos.append(a)
            continue
        r = copy.deepcopy(a)
        r["papeis"] = {papel: identificar(v) for papel, v in a["papeis"].items()}
        for m in marcadores:
            r["chave"] = r["chave"].replace(m, identificar(m))
        if r["tipo"] == "pessoa_fornecedora_registrada":
            pessoa = r["papeis"]["fornecedor"]
            if not guardar:
                del r["dados"]["nome"]
            else:
                referencia = _referencia_guardada(porta, pessoa) or _pedir(
                    porta, "POST", "/cofre",
                    {"titular": pessoa, "finalidade": FINALIDADE, "texto": a["dados"]["nome"]["v"],
                     "proposito": FINALIDADE})["referencia"]
                r["dados"]["nome"] = fontes.texto(referencia)
        resolvidos.append(r)
    return resolvidos


def carregar(endereco: str, carga: fontes.Carga) -> dict:
    porta = Porta(endereco, TOKEN)
    aceitas, recusas = 0, []
    inicio = time.monotonic()
    acontecimentos = resolver(porta, carga)
    for lote in lotes(acontecimentos):
        status, decisoes = porta.pedir("POST", "/lote", lote)
        if status != 200:
            raise SystemExit(f"a porta recusou o lote: {status} {decisoes}")
        for a, d in zip(lote, decisoes):
            if d.get("aceita"):
                aceitas += 1
            else:
                recusas.append((a["chave"], d))
    segundos = time.monotonic() - inicio
    # A vizinhança e os outros leitores andam atrás da escrita: a carga só termina quando eles alcançam, para que a
    # travessia veja tudo o que foi escrito.
    while True:
        status, saude = porta.pedir("GET", "/saude")
        if status == 200 and not any(saude.get("atraso", {}).values()):
            break
        time.sleep(0.2)
    alcance = time.monotonic() - inicio - segundos
    return {"aceitas": aceitas, "recusas": recusas, "segundos": segundos, "alcance": alcance,
            "acontecimentos": acontecimentos}


def relatorio(carga: fontes.Carga, resultado: dict, ano: int) -> str:
    linhas = [
        f"# Carga dos dados abertos da Câmara ({ano}) — {date.today().isoformat()}",
        "",
        "Gerado por `python exemplos/camara/carregar.py --medir` (spec 42), contra um nó local "
        "(`exemplos/camara/no.json`, release), com o ecossistema vazio no início.",
        "",
        "| Tipo | Acontecimentos |",
        "|---|---|",
    ]
    linhas += [f"| `{t}` | {n} |" for t, n in carga.contagem().items()]
    total = len(carga.acontecimentos)
    linhas += [
        f"| **Total** | **{total}** |",
        "",
        f"Aceitas: {resultado['aceitas']}; recusadas: {len(resultado['recusas'])}. "
        f"Tempo de escrita: {resultado['segundos']:.1f} s, **{total / resultado['segundos']:.0f} escritas/s**, "
        f"em lotes de até {BYTES_POR_LOTE // 1000} kB por uma conexão. Os leitores do fluxo (vizinhança, avisos, "
        f"encaminhador) alcançaram a escrita {resultado['alcance']:.1f} s depois do último lote.",
        "",
        "Despesas de parlamentares sem deputado correspondente, fora da carga:",
        "",
    ]
    linhas += [f"- {nome}: {n}" for nome, n in sorted(carga.despesas_sem_deputado.items())]
    return "\n".join(linhas) + "\n"


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--endereco", default="127.0.0.1:7400")
    args.add_argument("--ano", type=int, default=2024)
    args.add_argument("--medir", type=Path)
    a = args.parse_args()
    pasta = Path(__file__).resolve().parents[2] / "dados" / "camara" / str(a.ano)
    carga = fontes.montar(pasta, a.ano)
    resultado = carregar(a.endereco, carga)
    print(f"{resultado['aceitas']} aceitas, {len(resultado['recusas'])} recusadas em {resultado['segundos']:.1f} s; "
          f"leitores em dia {resultado['alcance']:.1f} s depois")
    for chave, decisao in resultado["recusas"][:10]:
        print(f"  recusada {chave}: {decisao}")
    sem = sum(carga.despesas_sem_deputado.values())
    print(f"{sem} despesas sem deputado correspondente: {', '.join(sorted(carga.despesas_sem_deputado))}")
    if a.medir:
        a.medir.write_text(relatorio(carga, resultado, a.ano), encoding="utf-8")


if __name__ == "__main__":
    main()
