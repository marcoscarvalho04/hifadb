"""Compromissos do cartão e a compra entre marketplace e banco (MODELO-DE-REPRESENTACAO.md, seção 12).

Tudo aqui usa o núcleo sem contorná-lo: reserva, captura, expiração e cancelamento são tipos de
acontecimento com regras declarativas. O banco e o marketplace só escrevem no próprio estado;
o marketplace *pede* ao banco, e o banco decide.
"""

from __future__ import annotations

from .ecossistema import Ecossistema
from .modelo import (
    Acontecimento,
    Decisao,
    Efeito,
    Invariante,
    Permissao,
    Relacao,
    TipoDeAcontecimento,
    TipoQuantia,
    BOOLEANO,
    Quantia,
)

EMISSOR = "sistema:emissor"
AUTORIZADOR = "sistema:autorizador"
CHECKOUT = "sistema:checkout"
BANCO = "fonte:banco"


def _nunca_negativo(relacao: str) -> tuple[Invariante, ...]:
    return (
        Invariante(
            nome=f"{relacao}_nunca_negativo",
            texto=f"{relacao} nunca fica negativo.",
            comparacao=">=",
            limite=Quantia(0, "BRL"),
        ),
    )


def registrar_dominio(eco: Ecossistema) -> None:
    for nome, significado in (
        ("limite_disponivel", "Crédito ainda disponível para compras no cartão"),
        ("limite_comprometido", "Crédito reservado para compras ainda não capturadas"),
        ("limite_utilizado", "Crédito usado por compras capturadas"),
        ("reserva_aberta", "Valor de uma reserva que ainda não teve desfecho"),
    ):
        eco.registrar_relacao(Relacao(nome, significado, TipoQuantia("BRL"), "banco", _nunca_negativo(nome)))
    eco.registrar_relacao(
        Relacao("pedido_vigente", "Se o pedido está vigente (não foi cancelado)", BOOLEANO, "marketplace")
    )

    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="emissao",
            fonte="banco",
            papeis=("cartao",),
            ancora="cartao",
            permissao=Permissao("Só o emissor emite cartões.", frozenset({EMISSOR}), "emitir_cartao"),
            efeitos=(Efeito("cartao", "limite_disponivel", "=", "limite"),),
        )
    )
    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="reserva",
            fonte="banco",
            papeis=("cartao", "reserva", "a_favor_de"),
            ancora="cartao",
            permissao=Permissao(
                "Só os autorizadores do banco reservam limite, e só para autorizar um pagamento.",
                frozenset({AUTORIZADOR}),
                "autorizar_pagamento",
            ),
            efeitos=(
                Efeito("cartao", "limite_disponivel", "-=", "valor"),
                Efeito("cartao", "limite_comprometido", "+=", "valor"),
                Efeito("reserva", "reserva_aberta", "=", "valor"),
            ),
            prazo_campo="prazo",
            ao_vencer="expiracao",
        )
    )
    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="captura",
            fonte="banco",
            papeis=("cartao", "reserva"),
            ancora="cartao",
            permissao=Permissao(
                "Só os autorizadores do banco capturam, e só para liquidar um pagamento.",
                frozenset({AUTORIZADOR}),
                "capturar_pagamento",
            ),
            efeitos=(
                Efeito("reserva", "reserva_aberta", "-=", "valor"),
                Efeito("cartao", "limite_comprometido", "-=", "valor"),
                Efeito("cartao", "limite_utilizado", "+=", "valor"),
            ),
        )
    )
    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="expiracao",
            fonte="banco",
            papeis=("cartao", "reserva", "a_favor_de"),
            ancora="cartao",
            permissao=Permissao(
                "Só o próprio banco expira uma reserva, ao vencer o prazo.",
                frozenset({BANCO}),
                "vencimento_de_prazo",
            ),
            efeitos=(
                Efeito("reserva", "reserva_aberta", "-=", "valor"),
                Efeito("cartao", "limite_comprometido", "-=", "valor"),
                Efeito("cartao", "limite_disponivel", "+=", "valor"),
            ),
        )
    )
    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="pedido_criado",
            fonte="marketplace",
            papeis=("pedido", "comprador", "loja", "reserva"),
            ancora="pedido",
            permissao=Permissao("Só o checkout cria pedidos.", frozenset({CHECKOUT}), "concluir_compra"),
            efeitos=(Efeito("pedido", "pedido_vigente", "=", "vigente"),),
        )
    )
    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="cancelamento",
            fonte="marketplace",
            papeis=("pedido",),
            ancora="pedido",
            permissao=Permissao("Só o checkout cancela pedidos.", frozenset({CHECKOUT}), "desfazer_compra"),
            efeitos=(Efeito("pedido", "pedido_vigente", "=", "vigente"),),
        )
    )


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
