"""Avisos: quem se inscreve numa relação recebe as mudanças dela (P14)."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from .ecossistema import Ecossistema
from .fluxo import Leitor
from .modelo import Valor, valor_de_json


@dataclass(frozen=True)
class Aviso:
    entidade: str
    relacao: str
    valor: Valor
    acontecimento: str


class Avisos:
    def __init__(self, eco: Ecossistema) -> None:
        # Inscrições valem dali em diante: o leitor começa no fim do registro atual.
        self.leitor = Leitor(eco, desde_o_fim=True)
        self._inscricoes: dict[str, list[Callable[[Aviso], None]]] = {}

    def inscrever(self, relacao: str, receber: Callable[[Aviso], None]) -> None:
        self._inscricoes.setdefault(relacao, []).append(receber)

    def processar_pendentes(self) -> int:
        return self.leitor.processar_pendentes(self._tratar)

    def _tratar(self, entrada: dict) -> None:
        for entidade, relacao, valor in entrada["efeitos"]:
            for receber in self._inscricoes.get(relacao, []):
                receber(Aviso(entidade, relacao, valor_de_json(valor), entrada["id"]))
