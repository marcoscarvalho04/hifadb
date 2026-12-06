"""Spec 06-suite-de-conformidade: os cenários contra o núcleo de referência, e o próprio executor."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from conformidade import RAIZ, Divergencia, executar

CENARIOS = sorted((RAIZ / "cenarios").glob("*.json"))
FIXTURES = Path(__file__).parent / "fixtures"


@pytest.mark.parametrize("cenario", CENARIOS, ids=[c.name for c in CENARIOS])
def test_cenario(cenario, tmp_path):
    executar(cenario, tmp_path)


def test_c3_divergencia_nomeia_cenario_passo_esperado_e_obtido(tmp_path):
    with pytest.raises(Divergencia) as erro:
        executar(FIXTURES / "cenario-divergente.json", tmp_path)
    mensagem = str(erro.value)
    assert "cenario-divergente.json" in mensagem
    assert "passo 1" in mensagem
    assert "esperado {'t': 'quantia', 'q': 1, 'u': 'BRL'}" in mensagem
    assert "obtido {'t': 'quantia', 'q': 500000, 'u': 'BRL'}" in mensagem


def _cobertos() -> set[str]:
    return {
        criterio
        for cenario in CENARIOS
        for passo in json.loads(cenario.read_text(encoding="utf-8"))["passos"]
        for criterio in passo.get("cobre", [])
    }


def _exigidos() -> list[str]:
    return json.loads((RAIZ / "cobertura.json").read_text(encoding="utf-8"))["exigidos"]


def test_c4_todo_criterio_exigido_e_coberto():
    assert set(_exigidos()) - _cobertos() == set()


def test_c5_cobertura_lista_os_criterios_de_nucleo():
    esperados = (
        [f"01.C{i}" for i in range(1, 15)]
        + [f"02.C{i}" for i in range(1, 7)]
        + ["02.C10"]
        + [f"05.C{i}" for i in range(1, 14)]
        + ["07.C5", "07.C6"]
    )
    assert sorted(_exigidos()) == sorted(esperados)


def _registros(diretorio: Path) -> dict[str, list[dict]]:
    return {
        str(arquivo.relative_to(diretorio)): [json.loads(linha) for linha in arquivo.read_text(encoding="utf-8").splitlines()]
        for arquivo in sorted(diretorio.rglob("*.jsonl"))
    }


def test_c6_reiniciar_usa_so_os_arquivos_do_diretorio(tmp_path):
    executor = executar(RAIZ / "cenarios" / "01-nucleo.json", tmp_path)
    anterior = executor.eco
    executor._reiniciar({}, {})
    assert executor.eco is not anterior
    assert executor.eco.particoes() == []  # nada carregado em memória antes de ler o disco
    assert executor.eco.ler("cartao:4411", "limite_disponivel") == anterior.ler("cartao:4411", "limite_disponivel")


@pytest.mark.parametrize("cenario", CENARIOS, ids=[c.name for c in CENARIOS])
def test_c7_mesmo_cenario_produz_os_mesmos_registros(cenario, tmp_path):
    executar(cenario, tmp_path / "a")
    executar(cenario, tmp_path / "b")
    assert _registros(tmp_path / "a") == _registros(tmp_path / "b")
    assert _registros(tmp_path / "a")


REGISTROS = sorted(p for p in (RAIZ / "registros").iterdir() if p.is_dir())


@pytest.mark.parametrize("registro", REGISTROS, ids=[r.name for r in REGISTROS])
def test_registro_de_referencia_e_lido_pela_referencia(registro, tmp_path):
    """Os registros versionados continuam legíveis e com as leituras esperadas (spec 07, C4)."""
    import shutil

    from conformidade import RelogioDeCenario
    from ecossistema import Ecossistema, valor_para_json
    from ecossistema.dominio import carregar_dominio

    esperado = json.loads((registro / "esperado.json").read_text(encoding="utf-8"))
    shutil.copytree(registro / "dados", tmp_path / "dados")
    eco = Ecossistema(tmp_path / "dados", RelogioDeCenario(), esperado["particoes"])
    carregar_dominio(eco, RAIZ / "dominios" / esperado["dominio"])
    for leitura in esperado["leituras"]:
        assert valor_para_json(eco.ler(leitura["entidade"], leitura["relacao"])) == leitura["valor"], leitura


def test_referencia_le_segmentos_fechados(tmp_path):
    """Spec 04: um registro dividido em segmentos pelo núcleo em Rust é lido inteiro pela referência."""
    from conformidade import RelogioDeCenario
    from ecossistema import Ecossistema, valor_para_json
    from ecossistema.dominio import carregar_dominio

    origem = RAIZ / "registros" / "05-valores" / "dados" / "cadastro" / "p0.jsonl"
    linhas = origem.read_text(encoding="utf-8").splitlines(keepends=True)
    destino = tmp_path / "cadastro"
    (destino / "p0").mkdir(parents=True)
    (destino / "p0" / f"{1:020}.jsonl").write_text("".join(linhas[:3]), encoding="utf-8", newline="\n")
    (destino / "p0" / f"{4:020}.jsonl").write_text("".join(linhas[3:6]), encoding="utf-8", newline="\n")
    (destino / "p0.jsonl").write_text("".join(linhas[6:]), encoding="utf-8", newline="\n")

    esperado = json.loads((RAIZ / "registros" / "05-valores" / "esperado.json").read_text(encoding="utf-8"))
    eco = Ecossistema(tmp_path, RelogioDeCenario(), esperado["particoes"])
    carregar_dominio(eco, RAIZ / "dominios" / esperado["dominio"])
    assert len(eco.particao("cadastro", 0).registro()) == len(linhas)
    for leitura in esperado["leituras"]:
        assert valor_para_json(eco.ler(leitura["entidade"], leitura["relacao"])) == leitura["valor"]
