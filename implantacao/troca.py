"""Cenário da spec 29, rodado de fora dos containers: o nó b com uma réplica em outro container, e a troca de decisor.

    python implantacao/troca.py [--manter]

Sobe os três nós e a réplica do nó b do zero (volumes novos), para o nó b, confere cada critério pela rede publicada e
derruba tudo no fim; com --manter, deixa os containers no ar. Termina com código 0 só se todas as conferências passam.
"""

from __future__ import annotations

import json
import sys
import time

import cenario
from cenario import AQUI, brl, cartao_na, conferir, docker, emissao, esperar, falhas, ler, no_ar, pedir

cenario.COMPOSE = [*cenario.COMPOSE, "-f", str(AQUI / "docker-compose.replica.yml")]
cenario.NOS["r"] = "http://127.0.0.1:7004"


def total(no: str, fonte: str, indice: int) -> int:
    saude = pedir(no, "GET", "/saude", "t-leitor")[1]
    return next(p["entradas"] for p in saude["particoes"] if p["fonte"] == fonte and p["indice"] == indice)


def estado_do_container(servico: str) -> tuple[str, int]:
    ident = docker("ps", "-a", "-q", servico).strip()
    status, codigo = docker("inspect", "-f", "{{.State.Status}} {{.State.ExitCode}}", ident, compose=False).split()
    return status, int(codigo)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    manter = "--manter" in sys.argv
    docker("down", "-v", "--remove-orphans")
    docker("build", "--quiet")
    # C10: a réplica sobe primeiro e fica mais que um arrendamento (2 s) sem decisor; depois sobem os nós.
    docker("up", "-d", "no-b-replica")
    esperar("a réplica", lambda: no_ar("r"))
    time.sleep(5)
    # C11: sozinha, com os nomes dos outros nós sem resolver, a réplica responde rápido.
    duracoes = []
    for _ in range(3):
        inicio = time.monotonic()
        status, _ = pedir("r", "GET", "/saude", "t-leitor")
        duracoes.append(round(time.monotonic() - inicio, 2))
        time.sleep(1)
    conferir("C11 a réplica sozinha responde /saude em menos de 2 s", max(duracoes) < 2 and status == 200, duracoes)
    docker("up", "-d")
    conferir("os quatro containers sobem", all(esperar(f"nó {no}", lambda no=no: no_ar(no)) for no in cenario.NOS))
    decidindo = {no: pedir(no, "GET", "/saude", "t-leitor")[1].get("decidindo") for no in ("b", "r")}
    conferir("C10 com a réplica subindo antes, o nó b decide e a réplica não", decidindo == {"b": True, "r": False},
             decidindo)

    # Um cartão por escrita de antes da parada, para que cada uma tenha um valor próprio para ler depois (C4).
    cartoes = [c for c in (f"cartao:{n}" for n in range(200)) if cenario.particao(c) == 1][:3]
    cartao = cartoes[0]
    # C1: a réplica não decide enquanto o nó b tem o arrendamento.
    status, corpo = pedir("r", "POST", "/escrever", "t-emissor", emissao(cartao, 1))
    conferir("C1 escrita na réplica volta 421 com o endereço do decisor",
             status == 421 and corpo.get("decisor") == "no-b:7000", (status, corpo))

    # C2: escritas para banco/p1 mandadas ao nó a chegam ao nó b e à réplica.
    antes_da_parada = dict(zip(cartoes, (100, 7, 3)))
    for c, reais in antes_da_parada.items():
        status, corpo = pedir("a", "POST", "/escrever", "t-emissor", emissao(c, reais))
        conferir(f"C2 escrita de {reais} para banco/p1 pelo nó a aceita", status == 200, corpo.get("id"))
    antes = total("b", "banco", 1)
    conferir("C2 a réplica chega ao total do nó b", esperar("réplica no total", lambda: total("r", "banco", 1) == antes,
                                                           prazo=20), antes)

    inscricao = {"relacao": "limite_disponivel", "proposito": "atendimento"}
    status, corpo = pedir("a", "POST", "/inscrever", "t-leitor", inscricao)
    conferir("inscrição no nó a aceita", status == 200, (status, corpo))

    docker("stop", "no-b")

    # C7: o que não é do nó b segue aceito.
    for indice, dono in ((0, "a"), (2, "c")):
        status, corpo = pedir("a", "POST", "/escrever", "t-emissor", emissao(cartao_na(indice), 50))
        conferir(f"C7 escrita para banco/p{indice} (nó {dono}) com b parado aceita", status == 200,
                 (status, corpo.get("id")))

    # C3: a escrita para banco/p1 volta aceita quando a réplica assume.
    aceita: dict = {}

    def escrever_depois_da_troca() -> bool:
        status, corpo = pedir("a", "POST", "/escrever", "t-emissor", emissao(cartao, 8))
        if status == 200:
            aceita.update(corpo)
        return status == 200

    inicio = time.monotonic()
    conferir("C3 escrita para banco/p1 pelo nó a aceita depois da troca",
             esperar("a réplica assumir", escrever_depois_da_troca, prazo=30),
             f"({time.monotonic() - inicio:.1f} s)")

    # C4: o nó a lê cada escrita que confirmou antes da parada; a do primeiro cartão foi sobrescrita pela da troca.
    for c, reais in antes_da_parada.items():
        esperado = brl(8) if c == cartao else brl(reais)
        status, corpo = ler("a", c, "limite_disponivel")
        conferir(f"C4 o nó a lê {c} com o valor dele", status == 200 and corpo.get("valor") == esperado, corpo)

    # C5: a numeração continua.
    conferir("C5 a primeira escrita depois da troca tem a posição seguinte",
             aceita.get("id") == f"banco/p1/{antes + 1}", (aceita.get("id"), antes))

    # C6: a réplica diz que decide.
    conferir("C6 a réplica diz decidindo: true", pedir("r", "GET", "/saude", "t-leitor")[1].get("decidindo") is True)

    # C8: o inscrito no nó a recebe o aviso do que a réplica aceitou.
    def chegou_o_aviso() -> bool:
        avisos = pedir("a", "GET", "/avisos?desde=0&esperar=0", "t-leitor")[1]["avisos"]
        return any(a["entidade"] == cartao and a["valor"] == brl(8) for a in avisos)

    conferir("C8 o inscrito no nó a recebe o aviso do limite aceito pela réplica",
             esperar("o aviso", chegou_o_aviso, prazo=20))

    # C9: o nó b, iniciado de novo com a réplica decidindo, termina com erro.
    docker("start", "no-b")
    esperar("o nó b terminar", lambda: estado_do_container("no-b")[0] == "exited", prazo=30)
    status, codigo = estado_do_container("no-b")
    conferir("C9 o nó b iniciado de novo não sobe como decisor", status == "exited" and codigo != 0,
             (status, codigo, docker("logs", "--tail", "3", "no-b").strip()))

    if not manter:
        docker("down", "-v")
    print(f"\n{len(falhas)} falha(s)" if falhas else "\ntodas as conferências passaram")
    return 1 if falhas else 0


if __name__ == "__main__":
    sys.exit(main())
