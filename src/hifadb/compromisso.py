"""Compromissos do cartão e a compra entre marketplace e banco (MODELO-DE-REPRESENTACAO.md, seção 12).

Tudo aqui usa o núcleo sem contorná-lo: reserva, captura, expiração e cancelamento são tipos de
acontecimento com regras declarativas, em conformidade/dominios/compra.json. O banco e o marketplace só escrevem no próprio estado;
o marketplace *pede* ao banco, e o banco decide.
"""

from __future__ import annotations

from pathlib import Path

from .dominio import carregar_dominio
from .ecossistema import Ecossistema
from .modelo import Acontecimento, Decisao, Quantia

EMISSOR = "sistema:emissor"
AUTORIZADOR = "sistema:autorizador"
CHECKOUT = "sistema:checkout"
BANCO = "fonte:banco"

# A definição do domínio é dado, não código: a mesma que a suíte de conformidade usa.
DOMINIO_DA_COMPRA = Path(__file__).resolve().parents[2] / "conformidade" / "dominios" / "compra.json"


def registrar_dominio(eco: Ecossistema) -> None:
    carregar_dominio(eco, DOMINIO_DA_COMPRA)


def brl(reais: int) -> Quantia:
    return Quantia(reais * 100, "BRL")


def entidade_reserva(acordo: str, cartao: str) -> str:
    """A reserva fica agrupada com o cartão: mesma partição, decisão local."""
    return f"reserva:{acordo}@{cartao}"


class Banco:
    """O autorizador do banco: recebe pedidos e decide sozinho sobre o próprio estado."""

    def __init__(self, eco: Ecossistema) -> None:
        self._eco = eco

    def emitir(self, cartao: str, limite: Quantia) -> Decisao:
        return self._eco.escrever(
            Acontecimento("emissao", {"cartao": cartao}, {"limite": limite}, EMISSOR, "emitir_cartao")
        )

    def reservar(self, acordo: str, cartao: str, valor: Quantia, prazo_ms: int, a_favor_de: str) -> Decisao:
        return self._eco.escrever(
            Acontecimento(
                "reserva",
                {"cartao": cartao, "reserva": entidade_reserva(acordo, cartao), "a_favor_de": a_favor_de},
                {"valor": valor, "prazo": Quantia(prazo_ms, "ms")},
                AUTORIZADOR,
                "autorizar_pagamento",
                chave=f"{acordo}/reserva",
            )
        )

    def capturar(self, acordo: str, cartao: str, valor: Quantia) -> Decisao:
        return self._eco.escrever(
            Acontecimento(
                "captura",
                {"cartao": cartao, "reserva": entidade_reserva(acordo, cartao)},
                {"valor": valor},
                AUTORIZADOR,
                "capturar_pagamento",
                chave=f"{acordo}/captura",
            )
        )
