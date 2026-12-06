"""Spec 02-compromisso-e-acordo, critérios C7 a C12."""

from __future__ import annotations

from conftest import CARTAO, SETE_DIAS

from ecossistema import Booleano
from ecossistema.cartorio import CONFIRMADO, DESFEITO, EM_ANDAMENTO
from ecossistema.compromisso import AUTORIZADOR, BANCO, EMISSOR, brl


def test_c7_acordo_com_todos_os_passos_fica_confirmado(cenario):
    cenario.comprar()
    assert cenario.marketplace.capturar("compra-987", brl(1800)) == CONFIRMADO


def test_c8_reserva_recusada_desfaz_o_acordo_sem_pedido(cenario):
    situacao = cenario.comprar(reais=9000)
    assert situacao == DESFEITO
    assert cenario.eco.ler("pedido:compra-987", "pedido_vigente") is None


def test_c9_reserva_sem_captura_fica_em_andamento(cenario):
    assert cenario.comprar() == EM_ANDAMENTO


def test_c10_pedido_de_reserva_repetido_produz_uma_reserva(cenario):
    cenario.banco.reservar("compra-1", CARTAO, brl(100), SETE_DIAS, "fonte:marketplace")
    cenario.banco.reservar("compra-1", CARTAO, brl(100), SETE_DIAS, "fonte:marketplace")
    reservas = [e for e in cenario.registro_do_banco() if e["tipo"] == "reserva"]
    assert len(reservas) == 1
    assert cenario.ler("limite_comprometido") == brl(100)


def test_c11_registro_do_banco_so_tem_autores_do_banco(cenario):
    cenario.comprar("compra-1")
    cenario.marketplace.capturar("compra-1", brl(1800))
    cenario.comprar("compra-2", reais=100)
    cenario.relogio.avancar(SETE_DIAS + 1)
    cenario.eco.processar_prazos()
    autores = {
        entrada["autor"]
        for particao in cenario.eco.particoes()
        if particao.fonte == "banco"
        for entrada in particao.registro()
    }
    assert autores <= {EMISSOR, AUTORIZADOR, BANCO}


def test_c12_expiracao_desfaz_o_acordo_e_compensa_o_pedido(cenario):
    cenario.comprar()
    assert cenario.eco.ler("pedido:compra-987", "pedido_vigente") == Booleano(True)
    cenario.relogio.avancar(SETE_DIAS + 1)
    cenario.eco.processar_prazos()
    assert cenario.cartorio.situacao("compra-987") == DESFEITO

    cancelamentos = cenario.marketplace.reagir()
    assert len(cancelamentos) == 1 and cancelamentos[0].aceita
    assert cenario.eco.ler("pedido:compra-987", "pedido_vigente") == Booleano(False)
    assert any(
        e["tipo"] == "cancelamento"
        for e in cenario.eco.registro_de("marketplace", "pedido:compra-987")
    )
