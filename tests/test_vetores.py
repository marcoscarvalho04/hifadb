"""Spec 58-achar-pelo-sentido, C14: o servidor de vetores, com o modelo de verdade lido do cache local.

Roda com o grupo `vetores` (`uv run --group agente --group vetores pytest`). O modelo precisa estar no cache do
Hugging Face: o servidor não baixa nada.
"""

import http.client
import json
import math
import sys
import threading
from http.server import ThreadingHTTPServer
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "vetores"))
import servir  # noqa: E402


@pytest.fixture(scope="module")
def servidor():
    modelo = servir.Modelo(servir.MODELO_PADRAO)
    http_servidor = ThreadingHTTPServer(("127.0.0.1", 0), servir.atendente(modelo))
    threading.Thread(target=http_servidor.serve_forever, daemon=True).start()
    yield http_servidor.server_address
    http_servidor.shutdown()


def pedir(endereco, metodo, caminho, corpo=None):
    conexao = http.client.HTTPConnection(*endereco, timeout=120)
    dados = None if corpo is None else json.dumps(corpo).encode()
    conexao.request(metodo, caminho, body=dados, headers={"Content-Type": "application/json"})
    resposta = conexao.getresponse()
    return resposta.status, json.loads(resposta.read())


def test_spec58_c14_um_vetor_de_norma_1_por_texto(servidor):
    textos = ["reforma tributária", "Institui o Imposto sobre Bens e Serviços - IBS", "pesca artesanal", ""]
    status, corpo = pedir(servidor, "POST", "/vetores", {"textos": textos})
    assert status == 200, corpo
    vetores = corpo["vetores"]
    assert len(vetores) == len(textos)
    assert {len(v) for v in vetores} == {corpo["dimensao"]}
    for v in vetores:
        assert math.isclose(math.sqrt(sum(x * x for x in v)), 1.0, abs_tol=1e-4)


def test_spec58_c14_o_mesmo_texto_da_o_mesmo_vetor(servidor):
    _, um = pedir(servidor, "POST", "/vetores", {"textos": ["emendas parlamentares"]})
    _, outro = pedir(servidor, "POST", "/vetores", {"textos": ["pesca", "emendas parlamentares"]})
    assert all(math.isclose(a, b, abs_tol=1e-4) for a, b in zip(um["vetores"][0], outro["vetores"][1]))


def test_spec58_c14_o_sentido_aproxima(servidor):
    _, corpo = pedir(servidor, "POST", "/vetores", {"textos": [
        "reforma tributária",
        "Institui o Imposto sobre Bens e Serviços - IBS, a Contribuição Social sobre Bens e Serviços - CBS",
        "Dispõe sobre a pesca artesanal",
    ]})
    consulta, ibs, pesca = corpo["vetores"]
    produto = lambda a, b: sum(x * y for x, y in zip(a, b))  # noqa: E731
    assert produto(consulta, ibs) > produto(consulta, pesca)


def test_spec58_c14_pedido_malformado_e_recusado(servidor):
    status, corpo = pedir(servidor, "POST", "/vetores", {"texto": "sem a lista"})
    assert status == 400, corpo
    status, _ = pedir(servidor, "POST", "/vetores", {"textos": ["x"] * (servir.TEXTOS_POR_PEDIDO + 1)})
    assert status == 413


def test_spec58_c14_so_le_o_modelo_do_disco():
    # O servidor desliga a rede do Hugging Face antes de carregar o modelo.
    import os
    assert os.environ.get("HF_HUB_OFFLINE") == "1"
    assert os.environ.get("TRANSFORMERS_OFFLINE") == "1"
