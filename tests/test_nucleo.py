"""Spec 01-nucleo-de-particao: um teste por critério."""

from __future__ import annotations

import pytest

from ecossistema import (
    Acontecimento,
    Ecossistema,
    Efeito,
    Invariante,
    Particao,
    Permissao,
    Relacao,
    Quantia,
    TipoDeAcontecimento,
    TipoQuantia,
    indice_da_particao,
)

CARTAO = "cartao:4411"
EMISSOR = "sistema:emissor"
AUTORIZADOR = "sistema:autorizador"


def brl(reais: int) -> Quantia:
    return Quantia(reais * 100, "BRL")


class Relogio:
    def __init__(self) -> None:
        self.agora = 0

    def __call__(self) -> int:
        self.agora += 10
        return self.agora


def montar(diretorio, particoes_banco: int = 1) -> tuple[Ecossistema, Relogio]:
    relogio = Relogio()
    eco = Ecossistema(diretorio, relogio, {"banco": particoes_banco, "marketplace": 1})
    eco.registrar_relacao(
        Relacao(
            nome="limite_disponivel",
            significado="Crédito ainda disponível para compras no cartão",
            tipo=TipoQuantia("BRL"),
            dona="banco",
            invariantes=(
                Invariante(
                    nome="nunca_negativo",
                    texto="O limite disponível de um cartão nunca fica negativo.",
                    comparacao=">=",
                    limite=Quantia(0, "BRL"),
                    versao=3,
                ),
            ),
        )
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
            papeis=("cartao", "a_favor_de"),
            ancora="cartao",
            permissao=Permissao(
                "Só os autorizadores do banco reservam limite, e só para autorizar um pagamento.",
                frozenset({AUTORIZADOR}),
                "autorizar_pagamento",
            ),
            efeitos=(Efeito("cartao", "limite_disponivel", "-=", "valor"),),
        )
    )
    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="desconto_direto",
            fonte="marketplace",
            papeis=("cartao",),
            ancora="cartao",
            permissao=Permissao("Checkout do marketplace.", frozenset({"sistema:checkout"}), "concluir_compra"),
            efeitos=(Efeito("cartao", "limite_disponivel", "-=", "valor"),),
        )
    )
    return eco, relogio


def emitir(eco: Ecossistema, cartao: str = CARTAO, reais: int = 5000) -> None:
    decisao = eco.escrever(
        Acontecimento("emissao", {"cartao": cartao}, {"limite": brl(reais)}, EMISSOR, "emitir_cartao")
    )
    assert decisao.aceita


def reserva(cartao: str = CARTAO, reais: int = 1800, autor: str = AUTORIZADOR,
            proposito: str = "autorizar_pagamento", chave: str | None = None,
            valor: Quantia | None = None) -> Acontecimento:
    return Acontecimento(
        "reserva",
        {"cartao": cartao, "a_favor_de": "fonte:marketplace"},
        {"valor": valor or brl(reais)},
        autor,
        proposito,
        chave,
    )


def registro_do_cartao(eco: Ecossistema, cartao: str = CARTAO) -> list[dict]:
    return eco.particao_de("banco", cartao).registro()


@pytest.fixture
def eco(tmp_path):
    eco, _ = montar(tmp_path)
    emitir(eco)
    return eco


def test_c1_reserva_aceita_reduz_limite(eco):
    assert eco.escrever(reserva()).aceita
    assert eco.ler(CARTAO, "limite_disponivel") == brl(3200)


def test_c2_reserva_que_negativaria_e_recusada_sem_mudar_estado(eco):
    decisao = eco.escrever(reserva(reais=6000))
    assert not decisao.aceita
    assert eco.ler(CARTAO, "limite_disponivel") == brl(5000)


def test_c3_recusa_por_invariante_e_explicada(eco):
    recusa = eco.escrever(reserva(reais=5200)).recusa
    assert recusa.regra == "nunca_negativo"
    assert recusa.versao == 3
    assert recusa.detalhes["valor_resultante"] == -20000


def test_c4_autor_fora_da_permissao_e_recusado(eco):
    antes = len(registro_do_cartao(eco))
    decisao = eco.escrever(reserva(autor="agente:qualquer"))
    assert not decisao.aceita and decisao.recusa.regra == "permissao"
    assert len(registro_do_cartao(eco)) == antes


def test_c5_proposito_diferente_e_recusado(eco):
    antes = len(registro_do_cartao(eco))
    decisao = eco.escrever(reserva(proposito="marketing"))
    assert not decisao.aceita and decisao.recusa.regra == "permissao"
    assert len(registro_do_cartao(eco)) == antes


def test_c6_escrita_aceita_acrescenta_uma_entrada_completa(eco):
    antes = len(registro_do_cartao(eco))
    eco.escrever(reserva())
    registro = registro_do_cartao(eco)
    assert len(registro) == antes + 1
    entrada = registro[-1]
    for campo in ("tipo", "papeis", "dados", "autor", "fonte", "proposito", "instante"):
        assert entrada[campo] not in (None, "", {})
    assert entrada["tipo"] == "reserva" and entrada["fonte"] == "banco"


def test_c7_estado_anterior_continua_legivel_no_tempo(eco):
    eco.escrever(reserva())
    instante = registro_do_cartao(eco)[-1]["instante"]
    assert eco.ler_em(CARTAO, "limite_disponivel", instante - 1) == brl(5000)
    assert eco.ler_em(CARTAO, "limite_disponivel", instante) == brl(3200)


def test_c8_repeticao_com_mesma_chave_devolve_mesma_decisao(eco):
    primeira = eco.escrever(reserva(chave="acordo:compra-987/pagamento"))
    tamanho = len(registro_do_cartao(eco))
    segunda = eco.escrever(reserva(chave="acordo:compra-987/pagamento"))
    assert segunda == primeira
    assert len(registro_do_cartao(eco)) == tamanho
    assert eco.ler(CARTAO, "limite_disponivel") == brl(3200)


def test_c9_simular_nao_grava_nada(eco):
    registro_antes = registro_do_cartao(eco)
    estado_antes = eco.ler(CARTAO, "limite_disponivel")
    decisao = eco.simular(reserva())
    assert decisao.aceita
    assert registro_do_cartao(eco) == registro_antes
    assert eco.ler(CARTAO, "limite_disponivel") == estado_antes


def test_c10_particao_recuperada_do_registro_le_os_mesmos_valores(eco, tmp_path):
    eco.escrever(reserva())
    original = eco.particao_de("banco", CARTAO)
    recuperada = Particao(
        fonte="banco",
        indice=original.indice,
        caminho_registro=original.caminho_registro,
        relacoes=eco.relacoes,
        tipos=eco.tipos,
        relogio=lambda: 0,
        pertence=lambda _: True,
    )
    assert recuperada.ler(CARTAO, "limite_disponivel") == original.ler(CARTAO, "limite_disponivel")
    assert recuperada.registro() == original.registro()


def test_c11_ligacoes_declaradas_dos_papeis(eco):
    decisao = eco.escrever(reserva())
    ligacoes = eco.particao_de("banco", CARTAO).ligacoes_de(decisao.acontecimento_id)
    assert ligacoes == {"cartao": CARTAO, "a_favor_de": "fonte:marketplace"}


def test_c12_acontecimento_de_outra_fonte_nao_altera_estado_do_banco(eco):
    decisao = eco.escrever(
        Acontecimento("desconto_direto", {"cartao": CARTAO}, {"valor": brl(100)},
                      "sistema:checkout", "concluir_compra")
    )
    assert not decisao.aceita and decisao.recusa.regra == "dono_unico"
    assert eco.ler(CARTAO, "limite_disponivel") == brl(5000)


def test_c13_escrita_numa_particao_nao_toca_a_outra(tmp_path):
    eco, _ = montar(tmp_path, particoes_banco=2)
    cartoes = [f"cartao:{n}" for n in range(100)]
    a = next(c for c in cartoes if indice_da_particao(c, 2) == 0)
    b = next(c for c in cartoes if indice_da_particao(c, 2) == 1)
    emitir(eco, b)
    tamanho_b = len(eco.particao("banco", 1).registro())

    emitir(eco, a)
    assert eco.escrever(reserva(cartao=a)).aceita

    assert len(eco.particao("banco", 0).registro()) == 2
    assert len(eco.particao("banco", 1).registro()) == tamanho_b


def test_c14_unidade_incompativel_e_recusada(eco):
    decisao = eco.escrever(reserva(valor=Quantia(1, "quantidade")))
    assert not decisao.aceita and decisao.recusa.regra == "unidade"
    assert eco.ler(CARTAO, "limite_disponivel") == brl(5000)
