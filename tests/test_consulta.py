"""Spec 03-fluxo-e-profundidade, critérios C7 a C11."""

from __future__ import annotations

import pytest
from conftest import CARTAO, LOJA, MARIA

from ecossistema import Acontecimento, Permissao, TipoDeAcontecimento
from ecossistema.consulta import Orcamento, atravessar, por_que
from ecossistema.vizinhanca import Vizinhanca

CADASTRO = "sistema:cadastro_comunidade"
IGREJA = "comunidade:igreja-X"
JOAO = "pessoa:Joao"
PROPOSITOS = {"atendimento": {"comum"}, "pastoral": {"comum", "religiao"}}


@pytest.fixture
def mundo(cenario):
    cenario.eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="afiliacao_religiosa",
            fonte="comunidade",
            papeis=("pessoa", "comunidade"),
            ancora="pessoa",
            permissao=Permissao("Só o cadastro registra membros.", frozenset({CADASTRO}), "registrar_membro"),
            sensibilidade="religiao",
        )
    )
    for pessoa in (MARIA, JOAO):
        assert cenario.eco.escrever(
            Acontecimento("afiliacao_religiosa", {"pessoa": pessoa, "comunidade": IGREJA}, {},
                          CADASTRO, "registrar_membro")
        ).aceita
    cenario.comprar()
    vizinhanca = Vizinhanca(cenario.eco)
    vizinhanca.processar_pendentes()
    return cenario, vizinhanca


def test_c7_por_que_devolve_o_acontecimento_que_produziu_o_valor(mundo):
    cenario, _ = mundo
    origem = por_que(cenario.eco, CARTAO, "limite_disponivel")
    assert origem["tipo"] == "reserva"
    assert origem["papeis"]["cartao"] == CARTAO


def test_c8_orcamento_de_um_salto_nao_alcanca_o_segundo(mundo):
    _, vizinhanca = mundo
    um = atravessar(vizinhanca, MARIA, "atendimento", PROPOSITOS, Orcamento(saltos=1))
    assert LOJA in um.entidades
    assert CARTAO not in um.entidades
    dois = atravessar(vizinhanca, MARIA, "atendimento", PROPOSITOS, Orcamento(saltos=2))
    assert dois.entidades[CARTAO] == 2


def test_c9_orcamento_de_entidades_esgotado_e_informado(mundo):
    _, vizinhanca = mundo
    resultado = atravessar(vizinhanca, MARIA, "atendimento", PROPOSITOS, Orcamento(saltos=3, entidades=2))
    assert resultado.interrompida
    assert resultado.motivo == "orcamento_de_entidades"
    assert len(resultado.entidades) == 2


def test_c10_ligacao_fora_do_proposito_nao_aparece(mundo):
    _, vizinhanca = mundo
    atendimento = atravessar(vizinhanca, MARIA, "atendimento", PROPOSITOS, Orcamento(saltos=3))
    assert IGREJA not in atendimento.entidades
    pastoral = atravessar(vizinhanca, MARIA, "pastoral", PROPOSITOS, Orcamento(saltos=3))
    assert IGREJA in pastoral.entidades


def test_c11_entidade_alcancavel_so_por_ligacao_fora_do_proposito_nao_aparece(mundo):
    _, vizinhanca = mundo
    atendimento = atravessar(vizinhanca, MARIA, "atendimento", PROPOSITOS, Orcamento(saltos=3))
    assert JOAO not in atendimento.entidades
    pastoral = atravessar(vizinhanca, MARIA, "pastoral", PROPOSITOS, Orcamento(saltos=3))
    assert JOAO in pastoral.entidades
