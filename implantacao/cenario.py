"""Cenário da spec 27, rodado de fora dos containers: três nós, cada um num container com volume próprio.

    python implantacao/cenario.py [--manter]
    python implantacao/cenario.py --so-rede --nos a=http://no-a:7000,b=http://no-b:7000,c=http://no-c:7000

Sobe os nós do zero (volumes novos), confere cada critério pela rede publicada e derruba tudo no fim; com --manter,
deixa os containers no ar. Com --so-rede, roda só C6 a C8 contra nós que já estão no ar (spec 31). Termina com código
0 só se todas as conferências passam.
"""

from __future__ import annotations

import json
import subprocess
import sys
import time
import urllib.error
import urllib.request
import zlib
from pathlib import Path

AQUI = Path(__file__).resolve().parent
COMPOSE = ["docker", "compose", "-f", str(AQUI / "docker-compose.yml")]
IMAGEM = "novo-db/porta:local"
NOS = {"a": "http://127.0.0.1:7001", "b": "http://127.0.0.1:7002", "c": "http://127.0.0.1:7003"}
PARTICOES_DO_BANCO = 3
DONO_DO_BANCO = {0: "a", 1: "b", 2: "c"}

falhas: list[str] = []


def conferir(criterio: str, ok: bool, detalhe: object = "") -> None:
    print(f"{'ok   ' if ok else 'FALHA'} {criterio} {detalhe}")
    if not ok:
        falhas.append(criterio)


def docker(*args: str, compose: bool = True) -> str:
    comando = [*COMPOSE, *args] if compose else ["docker", *args]
    return subprocess.run(comando, check=True, capture_output=True, text=True).stdout


def pedir(no: str, metodo: str, alvo: str, token: str, corpo: object = None) -> tuple[int, dict]:
    dados = None if corpo is None else json.dumps(corpo).encode()
    pedido = urllib.request.Request(
        NOS[no] + alvo, data=dados, method=metodo, headers={"Authorization": f"Bearer {token}"}
    )
    try:
        with urllib.request.urlopen(pedido, timeout=30) as resposta:
            return resposta.status, json.loads(resposta.read() or b"null")
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read() or b"null")


def esperar(o_que: str, condicao, prazo: float = 60) -> bool:
    fim = time.monotonic() + prazo
    while time.monotonic() < fim:
        try:
            if condicao():
                return True
        except (urllib.error.URLError, ConnectionError, OSError):
            pass
        time.sleep(0.2)
    print(f"      esperou {prazo:.0f} s por: {o_que}")
    return False


def no_ar(no: str) -> bool:
    return pedir(no, "GET", "/saude", "t-leitor")[0] == 200


def particao(entidade: str) -> int:
    """A mesma conta do núcleo: CRC-32 da chave de agrupamento, módulo o total de partições."""
    chave = entidade.rsplit("@", 1)[-1]
    return zlib.crc32(chave.encode()) % PARTICOES_DO_BANCO


def cartao_na(indice: int) -> str:
    n = 0
    while particao(f"cartao:{n}") != indice:
        n += 1
    return f"cartao:{n}"


def brl(reais: int) -> dict:
    return {"t": "quantia", "q": reais * 100, "u": "BRL"}


def emissao(cartao: str, reais: int) -> dict:
    return {"tipo": "emissao", "papeis": {"cartao": cartao}, "dados": {"limite": brl(reais)},
            "autor": "sistema:emissor", "proposito": "emitir_cartao"}


def ler(no: str, entidade: str, relacao: str) -> tuple[int, dict]:
    return pedir(no, "GET", f"/ler?entidade={entidade}&relacao={relacao}&proposito=atendimento", "t-leitor")


def rede() -> dict[int, str]:
    """C6 a C8: só pela rede, sem parar nenhum nó. Devolve o cartão usado em cada partição do banco."""
    # C6, C7: escrita por um nó que não é o dono; leitura por todos.
    cartoes = {i: cartao_na(i) for i in range(PARTICOES_DO_BANCO)}
    for i, cartao in cartoes.items():
        entrada = "abc"[(i + 1) % 3]
        status, corpo = pedir(entrada, "POST", "/escrever", "t-emissor", emissao(cartao, 100 + i))
        conferir(f"C6 escrita em {entrada} para banco/p{i} volta com id de lá",
                 status == 200 and str(corpo.get("id", "")).startswith(f"banco/p{i}/"), corpo.get("id"))
    for i, cartao in cartoes.items():
        for no in NOS:
            status, corpo = ler(no, cartao, "limite_disponivel")
            conferir(f"C7 o nó {no} lê o cartão de banco/p{i}",
                     status == 200 and corpo["valor"] == brl(100 + i), corpo)

    # C8: o acordo da compra, com passos em banco/p0 (nó a) e em marketplace/p0 (nó c), testemunhado pelo nó a.
    cartao = cartoes[0]
    reserva = f"reserva:1@{cartao}"
    pedir("b", "POST", "/escrever", "t-emissor", emissao(cartao, 5000))
    passos = [
        ("c", "t-autorizador", {"tipo": "reserva", "papeis": {"cartao": cartao, "reserva": reserva,
                                                              "a_favor_de": "fonte:marketplace"},
                                "dados": {"valor": brl(1800), "prazo": {"t": "quantia", "q": 600000, "u": "ms"}},
                                "autor": "sistema:autorizador", "proposito": "autorizar_pagamento",
                                "chave": "compra:1/reserva"}),
        ("a", "t-checkout", {"tipo": "pedido_criado",
                             "papeis": {"pedido": "pedido:1", "comprador": "pessoa:Maria", "loja": "loja:1",
                                        "reserva": reserva},
                             "dados": {"vigente": {"t": "booleano", "v": True}},
                             "autor": "sistema:checkout", "proposito": "concluir_compra", "chave": "compra:1/pedido"}),
        ("b", "t-autorizador", {"tipo": "captura", "papeis": {"cartao": cartao, "reserva": reserva},
                                "dados": {"valor": brl(1800)}, "autor": "sistema:autorizador",
                                "proposito": "capturar_pagamento", "chave": "compra:1/captura"}),
    ]
    for no, token, passo in passos:
        status, corpo = pedir(no, "POST", "/escrever", token, passo)
        conferir(f"C8 passo {passo['tipo']} aceito", status == 200, corpo.get("id"))
    confirmado = {"t": "texto", "v": "confirmado"}
    conferir("C8 o acordo entre nós chega a confirmado",
             esperar("acordo confirmado", lambda: ler("b", "acordo:compra:1", "situacao_do_acordo")[1].get("valor")
                     == confirmado, prazo=20))
    return cartoes


def so_rede() -> int:
    """Contra nós que já estão no ar, nos endereços de --nos (a=URL,b=URL,c=URL): só C6 a C8 (spec 31)."""
    lista = sys.argv[sys.argv.index("--nos") + 1]
    NOS.clear()
    NOS.update(dict(par.split("=", 1) for par in lista.split(",")))
    conferir("os três nós respondem", all(esperar(f"nó {no}", lambda no=no: no_ar(no), prazo=300) for no in NOS))
    rede()
    print(f"\n{len(falhas)} falha(s)" if falhas else "\ntodas as conferências passaram")
    return 1 if falhas else 0


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    if "--so-rede" in sys.argv:
        return so_rede()
    manter = "--manter" in sys.argv
    docker("down", "-v", "--remove-orphans")
    docker("build", "--quiet")

    # C1–C3: a imagem.
    tamanho = int(docker("image", "inspect", "-f", "{{.Size}}", IMAGEM, compose=False))
    conferir("C1 a imagem é construída na raiz do repositório", tamanho > 0)
    conferir("C2 o processo roda sem ser root",
             docker("run", "--rm", "--entrypoint", "id", IMAGEM, "-u", compose=False).strip() != "0")
    conferir("C3 a imagem tem menos de 150 MB", tamanho < 150 * 1024 * 1024, f"({tamanho / 2**20:.0f} MB)")

    docker("up", "-d")
    servicos = json.loads(docker("config", "--format", "json"))["services"]
    imagens = {s["image"] for s in servicos.values()}
    volumes = [v["source"] for s in servicos.values() for v in s["volumes"] if v["target"] == "/dados"]
    conferir("C4 os três nós usam a mesma imagem, cada um com volume próprio",
             len(servicos) == 3 and imagens == {IMAGEM} and len(set(volumes)) == 3, (imagens, volumes))
    conferir("C4 os três nós sobem", all(esperar(f"nó {no}", lambda no=no: no_ar(no)) for no in NOS))

    # C5: cada nó lista só as suas partições.
    for no in NOS:
        saude = pedir(no, "GET", "/saude", "t-leitor")[1]
        listadas = sorted(f"{p['fonte']}/p{p['indice']}" for p in saude["particoes"])
        mapa = json.loads((AQUI / "config" / f"no-{no}.json").read_text(encoding="utf-8"))["nos"]["mapa"]
        conferir(f"C5 o nó {no} lista só as suas partições", listadas == sorted(mapa[no]["particoes"]), listadas)

    cartoes = rede()

    # C9, C10, C12: o nó b para; os outros continuam.
    inicio = time.monotonic()
    docker("stop", "no-b")
    parada = time.monotonic() - inicio
    conferir("C12 o nó b para em menos de 5 s", parada < 5, f"({parada:.1f} s)")
    status, corpo = pedir("a", "POST", "/escrever", "t-emissor", emissao(cartoes[1], 7))
    conferir("C9 escrita para banco/p1 com b parado volta 503 nomeando b",
             status == 503 and corpo.get("no") == "b", (status, corpo))
    status, corpo = pedir("c", "POST", "/escrever", "t-emissor", emissao(cartoes[0], 8))
    conferir("C10 escrita para banco/p0 com b parado volta aceita", status == 200, (status, corpo.get("id")))

    # C11: o container de b é recriado; o volume guarda o que ele tinha.
    docker("rm", "-f", "no-b")
    docker("up", "-d", "no-b")
    conferir("C11 o nó b recriado sobe", esperar("nó b", lambda: no_ar("b")))
    status, corpo = ler("a", cartoes[1], "limite_disponivel")
    conferir("C11 o nó b recriado devolve o que tinha", status == 200 and corpo["valor"] == brl(101), corpo)

    if not manter:
        docker("down", "-v")
    print(f"\n{len(falhas)} falha(s)" if falhas else "\ntodas as conferências passaram")
    return 1 if falhas else 0


if __name__ == "__main__":
    sys.exit(main())
