from __future__ import annotations

import pytest

from ecossistema import Ecossistema
from ecossistema.cartorio import Cartorio, Marketplace
from ecossistema.compromisso import Banco, brl, registrar_dominio

CARTAO = "cartao:4411"
MARIA = "pessoa:Maria"
LOJA = "loja:Lumen"
SETE_DIAS = 7 * 24 * 60 * 60 * 1000


class RelogioManual:
    """Relógio controlado pelo teste; cada leitura avança 1 ms para manter os instantes distintos."""

    def __init__(self) -> None:
        self.agora = 0

    def __call__(self) -> int:
        self.agora += 1
        return self.agora

    def avancar(self, ms: int) -> None:
        self.agora += ms


class Cenario:
    def __init__(self, diretorio) -> None:
        self.relogio = RelogioManual()
        self.eco = Ecossistema(diretorio, self.relogio, {"banco": 2, "marketplace": 1, "comunidade": 1})
        registrar_dominio(self.eco)
        self.banco = Banco(self.eco)
        self.cartorio = Cartorio(self.eco)
        self.marketplace = Marketplace(self.eco, self.banco, self.cartorio)
        assert self.banco.emitir(CARTAO, brl(5000)).aceita

    def comprar(self, acordo: str = "compra-987", reais: int = 1800) -> str:
        return self.marketplace.comprar(acordo, MARIA, LOJA, CARTAO, brl(reais), SETE_DIAS)

    def ler(self, relacao: str, entidade: str = CARTAO):
        return self.eco.ler(entidade, relacao)

    def registro_do_banco(self) -> list[dict]:
        return self.eco.registro_de("banco", CARTAO)


@pytest.fixture
def cenario(tmp_path) -> Cenario:
    return Cenario(tmp_path)
