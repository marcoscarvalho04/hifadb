"""Spec 02-compromisso-e-acordo, critérios C1 a C6."""

from __future__ import annotations

from conftest import SETE_DIAS

from ecossistema.compromisso import brl


def test_c1_reserva_compromete_o_valor(cenario):
    cenario.comprar()
    assert cenario.ler("limite_comprometido") == brl(1800)


def test_c2_captura_move_comprometido_para_utilizado(cenario):
    cenario.comprar()
    cenario.marketplace.capturar("compra-987", brl(1800))
    assert cenario.ler("limite_comprometido") == brl(0)
    assert cenario.ler("limite_utilizado") == brl(1800)


def test_c3_captura_nao_altera_disponivel(cenario):
    cenario.comprar()
    antes = cenario.ler("limite_disponivel")
    cenario.marketplace.capturar("compra-987", brl(1800))
    assert cenario.ler("limite_disponivel") == antes


def test_c4_reserva_sem_desfecho_expira_e_devolve_o_limite(cenario):
    cenario.comprar()
    assert cenario.ler("limite_disponivel") == brl(3200)
    cenario.relogio.avancar(SETE_DIAS + 1)
    cenario.eco.processar_prazos()
    assert cenario.ler("limite_disponivel") == brl(5000)


def test_c5_expiracao_e_acontecimento_da_propria_fonte(cenario):
    cenario.comprar()
    cenario.relogio.avancar(SETE_DIAS + 1)
    cenario.eco.processar_prazos()
    expiracoes = [e for e in cenario.registro_do_banco() if e["tipo"] == "expiracao"]
    assert len(expiracoes) == 1
    assert expiracoes[0]["autor"] == "fonte:banco"


def test_c5_prazo_nao_vencido_nao_expira(cenario):
    cenario.comprar()
    cenario.relogio.avancar(SETE_DIAS - 1000)
    cenario.eco.processar_prazos()
    assert not [e for e in cenario.registro_do_banco() if e["tipo"] == "expiracao"]


def test_c6_captura_de_reserva_expirada_e_recusada(cenario):
    cenario.comprar()
    cenario.relogio.avancar(SETE_DIAS + 1)
    cenario.eco.processar_prazos()
    decisao = cenario.banco.capturar("compra-987", "cartao:4411", brl(1800))
    assert not decisao.aceita
    assert decisao.recusa.regra == "reserva_aberta_nunca_negativo"


def test_reserva_capturada_nao_expira_depois(cenario):
    cenario.comprar()
    cenario.marketplace.capturar("compra-987", brl(1800))
    cenario.relogio.avancar(SETE_DIAS + 1)
    cenario.eco.processar_prazos()
    assert not [e for e in cenario.registro_do_banco() if e["tipo"] == "expiracao"]
    assert cenario.ler("limite_utilizado") == brl(1800)
