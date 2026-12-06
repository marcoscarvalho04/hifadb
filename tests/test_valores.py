"""Spec 05-valores-compostos: um teste por critério."""

from __future__ import annotations

import json

import pytest
from conftest import SETE_DIAS, RelogioManual

from ecossistema import (
    BOOLEANO,
    INSTANTE,
    TEXTO,
    Acontecimento,
    Booleano,
    Ecossistema,
    Efeito,
    Instante,
    Invariante,
    Particao,
    Permissao,
    Quantia,
    Referencia,
    Registro,
    Relacao,
    Texto,
    TipoDeAcontecimento,
    TipoQuantia,
    TipoReferencia,
    TipoRegistro,
)
from ecossistema.avisos import Avisos
from ecossistema.cartorio import DESFEITO

CADASTRO = "sistema:cadastro"
MARIA = "pessoa:Maria"

ENDERECO = TipoRegistro.de({"rua": TEXTO, "numero": TipoQuantia("numero"), "cidade": TEXTO})
RELACOES = {
    "apelido": TEXTO,
    "nascimento": INSTANTE,
    "ativa": BOOLEANO,
    "mora_em": TipoReferencia("endereco"),
    "endereco_postal": ENDERECO,
}


def _definir(relacao: str) -> TipoDeAcontecimento:
    return TipoDeAcontecimento(
        nome=f"definir_{relacao}",
        fonte="cadastro",
        papeis=("pessoa",),
        ancora="pessoa",
        permissao=Permissao("Só o cadastro altera dados de pessoas.", frozenset({CADASTRO}), "manter_cadastro"),
        efeitos=(Efeito("pessoa", relacao, "=", "valor"),),
    )


def _endereco(**trocas) -> Registro:
    campos = {"rua": Texto("Rua das Flores"), "numero": Quantia(42, "numero"), "cidade": Texto("Recife")}
    campos.update(trocas)
    return Registro.de({k: v for k, v in campos.items() if v is not None})


@pytest.fixture
def eco(tmp_path) -> Ecossistema:
    eco = Ecossistema(tmp_path, RelogioManual(), {"cadastro": 1})
    for nome, tipo in RELACOES.items():
        eco.registrar_relacao(Relacao(nome, nome, tipo, "cadastro"))
        eco.registrar_tipo(_definir(nome))
    eco.registrar_tipo(
        TipoDeAcontecimento(
            nome="mudanca",
            fonte="cadastro",
            papeis=("pessoa",),
            ancora="pessoa",
            permissao=Permissao("Só o cadastro registra mudanças.", frozenset({CADASTRO}), "manter_cadastro"),
        )
    )
    return eco


def definir(eco: Ecossistema, relacao: str, valor):
    return eco.escrever(Acontecimento(f"definir_{relacao}", {"pessoa": MARIA}, {"valor": valor},
                                      CADASTRO, "manter_cadastro"))


def test_c1_texto_aceito_e_lido(eco):
    assert definir(eco, "apelido", Texto("Mari")).aceita
    assert eco.ler(MARIA, "apelido") == Texto("Mari")


def test_c2_quantia_em_relacao_de_texto_e_recusada(eco):
    decisao = definir(eco, "apelido", Quantia(1, "BRL"))
    assert not decisao.aceita
    assert decisao.recusa.regra == "tipo"
    assert decisao.recusa.detalhes["esperado"] == "texto"
    assert decisao.recusa.detalhes["recebido"] == "quantia(BRL)"


def test_c3_pedido_vigente_e_booleano(cenario):
    cenario.comprar()
    assert cenario.eco.ler("pedido:compra-987", "pedido_vigente") == Booleano(True)
    cenario.relogio.avancar(SETE_DIAS + 1)
    cenario.eco.processar_prazos()
    assert cenario.cartorio.situacao("compra-987") == DESFEITO
    cenario.marketplace.reagir()
    assert cenario.eco.ler("pedido:compra-987", "pedido_vigente") == Booleano(False)


def test_c4_instante_aceito_e_lido(eco):
    assert definir(eco, "nascimento", Instante(631152000000)).aceita
    assert eco.ler(MARIA, "nascimento") == Instante(631152000000)


def test_c5_referencia_de_especie_errada_e_recusada(eco):
    decisao = definir(eco, "mora_em", Referencia("pessoa:Joao"))
    assert not decisao.aceita and decisao.recusa.regra == "tipo"


def test_c6_referencia_nos_dados_vira_ligacao(eco):
    decisao = eco.escrever(Acontecimento("mudanca", {"pessoa": MARIA}, {"destino": Referencia("endereco:9")},
                                         CADASTRO, "manter_cadastro"))
    ligacoes = eco.particao_de("cadastro", MARIA).ligacoes_de(decisao.acontecimento_id)
    assert ligacoes["destino"] == "endereco:9"


def test_c7_registro_aceito_e_lido(eco):
    assert definir(eco, "endereco_postal", _endereco()).aceita
    lido = eco.ler(MARIA, "endereco_postal").como_dict()
    assert lido == {"rua": Texto("Rua das Flores"), "numero": Quantia(42, "numero"), "cidade": Texto("Recife")}


def test_c8_registro_sem_campo_e_recusado(eco):
    decisao = definir(eco, "endereco_postal", _endereco(cidade=None))
    assert not decisao.aceita and decisao.recusa.regra == "tipo"
    assert decisao.recusa.detalhes["campo"] == "cidade"


def test_c9_registro_com_campo_de_tipo_errado_e_recusado(eco):
    decisao = definir(eco, "endereco_postal", _endereco(numero=Texto("42")))
    assert not decisao.aceita and decisao.recusa.regra == "tipo"
    assert decisao.recusa.detalhes["campo"] == "numero"


def test_c10_soma_em_relacao_que_nao_e_quantia_falha_no_registro(eco):
    tipo = TipoDeAcontecimento(
        nome="somar_apelido",
        fonte="cadastro",
        papeis=("pessoa",),
        ancora="pessoa",
        permissao=Permissao("-", frozenset({CADASTRO}), "manter_cadastro"),
        efeitos=(Efeito("pessoa", "apelido", "+=", "valor"),),
    )
    with pytest.raises(ValueError):
        eco.registrar_tipo(tipo)
    assert "somar_apelido" not in eco.tipos


def test_c11_invariante_em_relacao_que_nao_e_quantia_falha(eco):
    with pytest.raises(ValueError):
        Relacao("apelido2", "-", TEXTO, "cadastro",
                (Invariante("x", "-", ">=", Quantia(0, "BRL")),))


def test_c12_particao_recuperada_le_valores_compostos(eco):
    valores = {
        "apelido": Texto("Mari"),
        "nascimento": Instante(631152000000),
        "ativa": Booleano(True),
        "mora_em": Referencia("endereco:9"),
        "endereco_postal": _endereco(),
    }
    for relacao, valor in valores.items():
        assert definir(eco, relacao, valor).aceita
    original = eco.particao_de("cadastro", MARIA)
    recuperada = Particao("cadastro", original.indice, original.caminho_registro, eco.relacoes, eco.tipos,
                          lambda: 0, lambda _: True)
    for relacao, valor in valores.items():
        assert recuperada.ler(MARIA, relacao) == valor


TIPOS_DO_FORMATO = {"quantia", "texto", "instante", "booleano", "referencia", "registro"}


def _valores_gravados(entrada: dict):
    yield from entrada["dados"].values()
    for _, _, valor in entrada["efeitos"]:
        yield valor


def _todos(valor: dict):
    yield valor
    if valor["t"] == "registro":
        for interno in valor["v"].values():
            yield from _todos(interno)


def test_c13_todo_valor_gravado_tem_o_campo_t(eco):
    definir(eco, "endereco_postal", _endereco())
    definir(eco, "mora_em", Referencia("endereco:9"))
    definir(eco, "ativa", Booleano(False))
    caminho = eco.particao_de("cadastro", MARIA).caminho_registro
    linhas = [json.loads(linha) for linha in caminho.read_text(encoding="utf-8").splitlines()]
    gravados = [v for entrada in linhas for topo in _valores_gravados(entrada) for v in _todos(topo)]
    assert gravados
    assert all(v["t"] in TIPOS_DO_FORMATO for v in gravados)
    assert {"t": "booleano", "v": False} in gravados


def test_c14_aviso_de_relacao_de_texto_traz_o_texto(eco):
    avisos = Avisos(eco)
    recebidos = []
    avisos.inscrever("apelido", recebidos.append)
    definir(eco, "apelido", Texto("Mari"))
    avisos.processar_pendentes()
    assert [a.valor for a in recebidos] == [Texto("Mari")]
