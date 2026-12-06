"""Gera conformidade/registros/: registros gravados pelo núcleo de referência e o que se espera ler deles.

Uso: uv run python tests/gerar_registros.py
Outra implementação abre o ecossistema sobre o diretório `dados/` e confere `esperado.json`.
"""

from __future__ import annotations

import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from conformidade import RAIZ, executar  # noqa: E402

from ecossistema import valor_para_json  # noqa: E402

CENARIOS = ("02-compromisso.json", "05-valores.json")


def leituras(executor) -> list[dict]:
    """Todo par (entidade, relação) com estado, em todas as partições."""
    resultado = []
    for particao in executor.eco.particoes():
        for (entidade, relacao) in sorted(particao._estado):
            resultado.append(
                {"entidade": entidade, "relacao": relacao, "valor": valor_para_json(particao.ler(entidade, relacao))}
            )
    return resultado


def gerar(nome: str) -> None:
    destino = RAIZ / "registros" / Path(nome).stem
    shutil.rmtree(destino, ignore_errors=True)
    executor = executar(RAIZ / "cenarios" / nome, destino / "dados")
    esperado = {
        "dominio": executor.cenario["dominio"],
        "particoes": executor.cenario["particoes"],
        "leituras": leituras(executor),
    }
    (destino / "esperado.json").write_text(
        json.dumps(esperado, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n"
    )


if __name__ == "__main__":
    for cenario in CENARIOS:
        gerar(cenario)
