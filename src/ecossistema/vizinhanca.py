"""Vizinhança: as ligações nos dois sentidos, mantidas a partir do fluxo (ARQUITETURA.md, seção 6).

O acontecimento é um hiperarco: liga todas as entidades dos seus papéis. A partir de qualquer
uma delas, chega-se ao acontecimento e às outras.
"""

from __future__ import annotations

from dataclasses import dataclass

from .ecossistema import Ecossistema
from .fluxo import Leitor


@dataclass(frozen=True)
class Ligacao:
    acontecimento: str
    tipo: str
    papel: str
    sensibilidade: str


class Vizinhanca:
    def __init__(self, eco: Ecossistema) -> None:
        self.leitor = Leitor(eco)
        self._por_entidade: dict[str, list[Ligacao]] = {}
        self._papeis: dict[str, dict[str, str]] = {}

    def processar_pendentes(self) -> int:
        return self.leitor.processar_pendentes(self._tratar)

    def frescor(self) -> dict:
        return self.leitor.frescor()

    def ligacoes_de(self, entidade: str) -> list[Ligacao]:
        return list(self._por_entidade.get(entidade, []))

    def participantes(self, acontecimento: str) -> dict[str, str]:
        return dict(self._papeis.get(acontecimento, {}))

    def _tratar(self, entrada: dict) -> None:
        self._papeis[entrada["id"]] = dict(entrada["papeis"])
        sensibilidade = entrada.get("sensibilidade", "comum")
        for papel, entidade in entrada["papeis"].items():
            self._por_entidade.setdefault(entidade, []).append(
                Ligacao(entrada["id"], entrada["tipo"], papel, sensibilidade)
            )
