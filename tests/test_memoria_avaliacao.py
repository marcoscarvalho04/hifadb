"""Spec 67: o corpus, as perguntas, a carga e a correção da avaliação da memória, sem chamar modelo."""

import importlib.util
import json
import re
import subprocess
from pathlib import Path

import pytest

RAIZ = Path(__file__).resolve().parents[1]
# Carregado pelo caminho: `exemplos/camara/avaliar.py` também se chama `avaliar`, e os dois não podem se confundir.
_espec = importlib.util.spec_from_file_location("avaliar_memoria", RAIZ / "exemplos" / "memoria" / "avaliar.py")
avaliar = importlib.util.module_from_spec(_espec)
_espec.loader.exec_module(avaliar)


def texto_do_corpus() -> str:
    return "\n".join(arquivo.read_text(encoding="utf-8")
                     for arquivo in sorted(avaliar.CORPUS.rglob("*")) if arquivo.is_file())


def test_c1_corpus_com_40_paginas_e_10_sessoes():
    paginas = avaliar.paginas()
    assert len(paginas) >= 40
    assert len({p.caminho for p in paginas}) == len(paginas)
    assert all(p.titulo and p.corpo and p.tipo in {"nota", "decisao", "regra", "armadilha", "procedimento"}
               for p in paginas)
    sessoes = avaliar.sessoes()
    assert len(sessoes) >= 10
    ids = set()
    for eventos in sessoes.values():
        assert eventos[0]["hook_event_name"] == "SessionStart"
        assert eventos[-1]["hook_event_name"] == "SessionEnd"
        assert len({e["session_id"] for e in eventos}) == 1
        assert all(e["cwd"] == avaliar.CWD_GRAVADO for e in eventos)
        ids.add(eventos[0]["session_id"])
    assert len(ids) == len(sessoes)


def test_c1_corpus_sem_dado_de_trabalho_real():
    texto = texto_do_corpus()
    proibidos = ["novo-db-ideia", "ecossistema", "hifadb", "micelio", "C:\\", "C:/", "/home/", "/Users/", "\\Users\\"]
    nome_do_git = subprocess.run(["git", "config", "user.name"], cwd=RAIZ, capture_output=True, text=True).stdout
    proibidos += [parte for parte in re.split(r"[\s.]+", nome_do_git) if len(parte) >= 4]
    for proibido in proibidos:
        assert proibido.lower() not in texto.lower(), proibido
    assert not re.search(r"[\w.+-]+@[\w-]+\.[\w.]+", texto), "e-mail no corpus"
    assert not re.search(r"https?://", texto), "endereço de internet no corpus"


def test_c2_vinte_perguntas_com_gabarito_respondiveis_pelo_corpus():
    perguntas = avaliar.perguntas()
    assert len(perguntas) >= 20
    assert len({p["id"] for p in perguntas}) == len(perguntas)
    paginas = {p.caminho: p for p in avaliar.paginas()}
    for p in perguntas:
        assert p["texto"].strip(), p["id"]
        assert p["pagina"] in paginas, p["id"]
        gabarito = p["gabarito"]
        assert set(gabarito) in ({"valores"}, {"trechos"}), p["id"]
        corpo = paginas[p["pagina"]].corpo
        if "valores" in gabarito:
            assert any(avaliar.contem(corpo, v) for v in gabarito["valores"]), p["id"]
        else:
            assert all(avaliar.contem(corpo, t) for t in gabarito["trechos"]), p["id"]


def test_c2_gabarito_nao_aparece_na_pergunta():
    """Uma pergunta que traz a resposta não depende do corpus."""
    for p in avaliar.perguntas():
        valores = p["gabarito"].get("valores") or p["gabarito"]["trechos"]
        assert not any(avaliar.contem(p["texto"], v) for v in valores), p["id"]


def test_c3_metade_das_perguntas_sem_palavra_do_titulo():
    perguntas = avaliar.perguntas()
    sem_titulo = avaliar.sem_palavras_do_titulo(perguntas, avaliar.paginas())
    assert 2 * len(sem_titulo) >= len(perguntas), sem_titulo


def test_c3_palavras_significativas():
    assert avaliar.palavras_significativas("Qual é a porta do banco?") == {"porta", "banco"}
    assert avaliar.usa_palavra_do_titulo("Em que balança?", "Balanças da cantina")
    assert not avaliar.usa_palavra_do_titulo("Quem é a enóloga-chefe?", "Contatos da cooperativa")


def test_c4_recusa_a_memoria_pessoal(tmp_path):
    casa = tmp_path / "casa"
    for recusado in (casa / ".memoria", casa / ".memoria" / "sub"):
        with pytest.raises(avaliar.DiretorioRecusado):
            avaliar.exigir_temporario(recusado, casa)
    aceito = tmp_path / "memoria-avaliacao"
    assert avaliar.exigir_temporario(aceito, casa) == aceito.resolve()


def test_c4_recusa_a_memoria_pessoal_do_usuario():
    with pytest.raises(avaliar.DiretorioRecusado):
        avaliar.preparar_diretorio(Path.home() / ".memoria")


def test_c4_ambiente_da_carga_e_das_perguntas(tmp_path, monkeypatch):
    monkeypatch.setenv("MEMORIA_DESLIGADA", "1")
    carga = avaliar.ambiente(tmp_path, desligada=False)
    assert carga["MEMORIA_DIR"] == str(tmp_path) and "MEMORIA_DESLIGADA" not in carga
    assert avaliar.ambiente(tmp_path, desligada=True)["MEMORIA_DESLIGADA"] == "1"


@pytest.mark.skipif(not avaliar.binario_padrao().exists(), reason="sem o binário da memória compilado")
def test_c4_carga_num_diretorio_temporario(tmp_path):
    binario = avaliar.binario_padrao()
    projeto = avaliar.preparar_projeto(tmp_path)
    memoria_dir = tmp_path / "memoria"
    try:
        estado = avaliar.carregar(binario, memoria_dir, projeto)
        assert Path(estado["diretorio"]).resolve() == memoria_dir.resolve()
        assert estado["sessoes"] == len(avaliar.sessoes())
        assert estado["paginas"] == len(avaliar.paginas()) + len(avaliar.sessoes())
        pergunta = avaliar.perguntas()[0]
        with avaliar.ClienteMcp(binario, memoria_dir, projeto) as mcp:
            texto, erro = mcp.ferramenta("memoria_ler_pagina", {"caminho": pergunta["pagina"]})
            assert not erro and avaliar.PROJETO in texto, texto
            sessao = next(iter(avaliar.sessoes().values()))[0]["session_id"]
            texto, erro = mcp.ferramenta("memoria_ler_pagina", {"caminho": f"sessoes/{sessao}"})
            assert not erro and "Primeiro prompt" in texto, texto
    finally:
        avaliar.encerrar_servidor(memoria_dir)


def test_c5_c6_comando_de_cada_base(tmp_path):
    binario = Path("memoria")
    sem = avaliar.Base(avaliar.SEM_MEMORIA)
    com = avaliar.Base(avaliar.MEMORIA, tmp_path)
    assert avaliar.configuracao_mcp(sem, binario) == {"mcpServers": {}}
    servidor = avaliar.configuracao_mcp(com, binario)["mcpServers"]["memoria"]
    assert servidor["args"] == ["mcp"] and servidor["env"] == {"MEMORIA_DIR": str(tmp_path), "MEMORIA_DESLIGADA": "1"}
    for base in (sem, com):
        comando = avaliar.comando_claude("claude", "Qual?", tmp_path / "mcp.json", base, "sonnet")
        assert comando[:3] == ["claude", "-p", "Qual?"]
        assert "--strict-mcp-config" in comando
        assert ("mcp__memoria" in comando) == (base.memoria_dir is not None)


def test_c5_interpreta_o_stream_do_claude():
    linhas = [
        json.dumps({"type": "system", "subtype": "init"}),
        json.dumps({"type": "assistant", "message": {"content": [
            {"type": "text", "text": "vou buscar"},
            {"type": "tool_use", "name": "mcp__memoria__memoria_buscar", "input": {"texto": "porta"}}]}}),
        "linha que não é JSON",
        json.dumps({"type": "result", "result": "RESPOSTA: 6543", "is_error": False, "total_cost_usd": 0.0123,
                    "usage": {"input_tokens": 10, "output_tokens": 20, "cache_read_input_tokens": 30,
                              "cache_creation_input_tokens": 40}}),
    ]
    lido = avaliar.interpretar(linhas)
    assert lido["chamadas"] == [{"ferramenta": "mcp__memoria__memoria_buscar", "entrada": {"texto": "porta"}}]
    assert lido["resposta"] == "RESPOSTA: 6543" and lido["erro"] == ""
    assert (lido["tokens_de_entrada"], lido["tokens_de_saida"], lido["tokens_lidos_do_cache"],
            lido["tokens_gravados_no_cache"], lido["custo"]) == (10, 20, 30, 40, 0.0123)


def test_c7_correcao_pelo_valor_exato():
    gabarito = {"valores": ["14.500", "14500"]}
    assert avaliar.corrigir("A carga é dividida.\nRESPOSTA: 14.500 kg", gabarito)
    assert avaliar.corrigir("RESPOSTA: 14500", gabarito)
    assert not avaliar.corrigir("RESPOSTA: 114.500", gabarito)
    assert not avaliar.corrigir("Talvez 14.500.\nRESPOSTA: NÃO SEI", gabarito)
    assert avaliar.corrigir("RESPOSTA: Segunda-feira", {"valores": ["segunda"]})
    assert avaliar.corrigir("RESPOSTA: 18 de marco", {"valores": ["18 de março"]})
    assert not avaliar.corrigir("RESPOSTA: 17", {"valores": ["7"]})
    assert avaliar.corrigir("resposta: --congelar-precos", {"valores": ["--congelar-precos"]})


def test_c7_correcao_pelo_trecho_obrigatorio():
    gabarito = {"trechos": ["Ivone Tasca"]}
    assert avaliar.corrigir("A enóloga é a Ivone Tasca.\nRESPOSTA: Ivone", gabarito)
    assert not avaliar.corrigir("RESPOSTA: Ivone", gabarito)


def test_c7_simulado_acerta_com_a_memoria_e_erra_sem():
    executor = avaliar.ExecutorSimulado()
    for p in avaliar.perguntas():
        com, _ = executor.responder(avaliar.Base(avaliar.MEMORIA, Path(".")), p)
        sem, _ = executor.responder(avaliar.Base(avaliar.SEM_MEMORIA), p)
        assert com.acerto and not sem.acerto, p["id"]


def test_c8_relatorio_por_base_e_por_pergunta(tmp_path):
    perguntas = avaliar.perguntas()[:2]
    execucoes = [
        avaliar.Execucao(base=avaliar.MEMORIA, pergunta=perguntas[0]["id"], resposta="RESPOSTA: 6543", acerto=True,
                         chamadas=[{"ferramenta": "x", "entrada": {}}], tokens_de_entrada=100, tokens_de_saida=50,
                         custo=0.01, segundos=3),
        avaliar.Execucao(base=avaliar.SEM_MEMORIA, pergunta=perguntas[0]["id"], resposta="RESPOSTA: NÃO SEI",
                         acerto=False, tokens_de_entrada=80, tokens_de_saida=10, custo=0.002, segundos=1),
    ]
    for e in execucoes:
        avaliar.gravar(e, ["{}"], tmp_path)
    assert sorted(e.base for e in avaliar.gravadas(tmp_path, perguntas)) == [avaliar.MEMORIA, avaliar.SEM_MEMORIA]
    texto = avaliar.relatorio(execucoes, perguntas, "teste")
    assert f"| {avaliar.SEM_MEMORIA} | 0/1 (0%) |" in texto
    assert f"| {avaliar.MEMORIA} | 1/1 (100%) | 1.0 |" in texto
    assert f"| {perguntas[0]['id']} |" in texto and "✅ 1 ch., 150 tok, US$ 0.0100" in texto
    assert texto.index(avaliar.SEM_MEMORIA) < texto.index(f"| {avaliar.MEMORIA} |")
