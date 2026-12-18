"""O cartório e o checkout do marketplace (MODELO-DE-REPRESENTACAO.md, seção 12.4).

O cartório registra acordos e testemunha passos. Ele lê registros, mas nunca escreve no estado
de nenhuma fonte. A situação de um acordo é derivada do que foi testemunhado e do que está nos
registros das partes.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from .compromisso import CHECKOUT, Banco, entidade_reserva
from .ecossistema import Ecossistema
from .modelo import Acontecimento, Booleano, Decisao, Quantia

EM_ANDAMENTO = "em_andamento"
CONFIRMADO = "confirmado"
DESFEITO = "desfeito"

PASSOS_DA_COMPRA = ("reserva", "pedido", "captura")


@dataclass
class Acordo:
    id: str
    partes: tuple[str, ...]
    cartao: str
    pedido: str
    passos: dict[str, Decisao] = field(default_factory=dict)


class Cartorio:
    def __init__(self, eco: Ecossistema) -> None:
        self._eco = eco
        self._acordos: dict[str, Acordo] = {}

    def abrir(self, acordo: Acordo) -> None:
        self._acordos.setdefault(acordo.id, acordo)

    def acordo(self, acordo_id: str) -> Acordo:
        return self._acordos[acordo_id]

    def acordos(self) -> list[Acordo]:
        return list(self._acordos.values())

    def testemunhar(self, acordo_id: str, passo: str, decisao: Decisao) -> None:
        self._acordos[acordo_id].passos[passo] = decisao

    def situacao(self, acordo_id: str) -> str:
        acordo = self._acordos[acordo_id]
        if any(not decisao.aceita for decisao in acordo.passos.values()):
            return DESFEITO
        if self._reserva_expirou(acordo):
            return DESFEITO
        if all(passo in acordo.passos for passo in PASSOS_DA_COMPRA):
            return CONFIRMADO
        return EM_ANDAMENTO

    def _reserva_expirou(self, acordo: Acordo) -> bool:
        reserva = entidade_reserva(acordo.id, acordo.cartao)
        return any(
            entrada["tipo"] == "expiracao" and entrada["papeis"]["reserva"] == reserva
            for entrada in self._eco.registro_de("banco", acordo.cartao)
        )


class Marketplace:
    """O checkout: conduz a compra pedindo ao banco e escrevendo só o próprio estado."""

    def __init__(self, eco: Ecossistema, banco: Banco, cartorio: Cartorio) -> None:
        self._eco = eco
        self._banco = banco
        self._cartorio = cartorio

    def comprar(self, acordo_id: str, comprador: str, loja: str, cartao: str,
                valor: Quantia, prazo_ms: int) -> str:
        pedido = f"pedido:{acordo_id}"
        self._cartorio.abrir(Acordo(acordo_id, ("marketplace", "banco"), cartao, pedido))

        reserva = self._banco.reservar(acordo_id, cartao, valor, prazo_ms, "fonte:marketplace")
        self._cartorio.testemunhar(acordo_id, "reserva", reserva)
        if not reserva.aceita:
            return self._cartorio.situacao(acordo_id)

        criado = self._eco.escrever(
            Acontecimento(
                "pedido_criado",
                {"pedido": pedido, "comprador": comprador, "loja": loja,
                 "reserva": entidade_reserva(acordo_id, cartao)},
                {"vigente": Booleano(True)},
                CHECKOUT,
                "concluir_compra",
                chave=f"{acordo_id}/pedido",
            )
        )
        self._cartorio.testemunhar(acordo_id, "pedido", criado)
        return self._cartorio.situacao(acordo_id)

    def capturar(self, acordo_id: str, valor: Quantia) -> str:
        acordo = self._cartorio.acordo(acordo_id)
        captura = self._banco.capturar(acordo_id, acordo.cartao, valor)
        self._cartorio.testemunhar(acordo_id, "captura", captura)
        return self._cartorio.situacao(acordo_id)

    def reagir(self) -> list[Decisao]:
        """Compensa pedidos vigentes de acordos desfeitos (P1: correção por novo acontecimento)."""
        decisoes = []
        for acordo in self._cartorio.acordos():
            vigente = self._eco.ler(acordo.pedido, "pedido_vigente")
            if self._cartorio.situacao(acordo.id) == DESFEITO and vigente == Booleano(True):
                decisoes.append(
                    self._eco.escrever(
                        Acontecimento(
                            "cancelamento",
                            {"pedido": acordo.pedido},
                            {"vigente": Booleano(False)},
                            CHECKOUT,
                            "desfazer_compra",
                            chave=f"{acordo.id}/cancelamento",
                        )
                    )
                )
        return decisoes
