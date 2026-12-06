"""Spec 03-fluxo-e-profundidade, critérios C1 a C6."""

from __future__ import annotations

from conftest import CARTAO, MARIA

from ecossistema.avisos import Avisos
from ecossistema.compromisso import brl
from ecossistema.fluxo import Leitor
from ecossistema.vizinhanca import Vizinhanca


def _chave_do_cartao(cenario):
    particao = cenario.eco.particao_de("banco", CARTAO)
    return (particao.fonte, particao.indice)


def test_c1_leitor_recebe_na_ordem_do_registro(cenario):
    cenario.comprar("compra-1", reais=100)
    cenario.comprar("compra-2", reais=200)
    chave = _chave_do_cartao(cenario)
    recebidos = []
    Leitor(cenario.eco).processar_pendentes(
        lambda e: recebidos.append(e["id"]) if e["id"].startswith(f"{chave[0]}/p{chave[1]}/") else None
    )
    assert recebidos == [e["id"] for e in cenario.registro_do_banco()]


def test_c2_leitor_retoma_da_posicao_guardada(cenario):
    cenario.comprar("compra-1", reais=100)
    leitor = Leitor(cenario.eco)
    ja_lidos = []
    leitor.processar_pendentes(lambda e: ja_lidos.append(e["id"]))
    posicoes = dict(leitor.posicoes)

    cenario.comprar("compra-2", reais=200)
    todos = [e["id"] for p in cenario.eco.particoes() for e in p.registro()]
    recebidos = []
    Leitor(cenario.eco, posicoes).processar_pendentes(lambda e: recebidos.append(e["id"]))

    assert recebidos
    assert set(recebidos) == set(todos) - set(ja_lidos)


def test_c3_sentido_de_volta_depois_de_processar(cenario):
    cenario.comprar()
    vizinhanca = Vizinhanca(cenario.eco)
    vizinhanca.processar_pendentes()
    tipos = {ligacao.tipo for ligacao in vizinhanca.ligacoes_de(MARIA)}
    assert "pedido_criado" in tipos


def test_c4_escrita_legivel_antes_de_a_vizinhanca_processar(cenario):
    vizinhanca = Vizinhanca(cenario.eco)
    vizinhanca.processar_pendentes()
    cenario.comprar()
    assert vizinhanca.ligacoes_de(MARIA) == []
    assert cenario.ler("limite_disponivel") == brl(3200)


def test_c5_marca_de_frescor(cenario):
    cenario.comprar()
    vizinhanca = Vizinhanca(cenario.eco)
    vizinhanca.processar_pendentes()
    chave = _chave_do_cartao(cenario)
    ultimo = cenario.registro_do_banco()[-1]
    assert vizinhanca.frescor()[chave] == {
        "posicao": len(cenario.registro_do_banco()),
        "instante": ultimo["instante"],
    }


def test_c6_inscrito_recebe_aviso_com_novo_valor(cenario):
    avisos = Avisos(cenario.eco)
    recebidos = []
    avisos.inscrever("limite_disponivel", recebidos.append)
    cenario.comprar()
    avisos.processar_pendentes()
    assert [(a.entidade, a.valor) for a in recebidos] == [(CARTAO, brl(3200))]
