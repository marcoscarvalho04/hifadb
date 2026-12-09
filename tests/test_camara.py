"""Spec 42: a carga dos dados abertos da Câmara, num recorte real de 2024 (`tests/dados/camara/`).

O recorte tem quatro votações em que Ricardo Salles votou, duas pelo PL e duas depois da troca para o NOVO, as
despesas de três deputados (uma delas a um fornecedor pessoa física), de uma liderança e de um nome que não casa.
"""

import json
import os
import re
import shutil
import socket
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

import pytest

RAIZ = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(RAIZ / "exemplos" / "camara"))
import carregar  # noqa: E402
import fontes  # noqa: E402
import sqlite as base  # noqa: E402

RECORTE = RAIZ / "tests" / "dados" / "camara"
CARGO = shutil.which("cargo") or str(Path.home() / ".cargo" / "bin" / "cargo")
SALLES = "deputado:220633"
VOTACAO = "votacao:2432975-44"


@pytest.fixture(scope="module")
def carga():
    return fontes.montar(RECORTE)


@pytest.fixture(scope="module")
def porta(tmp_path_factory, carga):
    """Um nó com o domínio da Câmara, carregado com o recorte. Devolve o endereço."""
    subprocess.run([CARGO, "build", "-q", "--offline", "-p", "porta"], cwd=RAIZ, check=True)
    binario = RAIZ / "target" / "debug" / ("porta.exe" if os.name == "nt" else "porta")
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        endereco = f"127.0.0.1:{s.getsockname()[1]}"
    pasta = tmp_path_factory.mktemp("camara")
    configuracao = json.loads((RAIZ / "exemplos" / "camara" / "no.json").read_text(encoding="utf-8"))
    configuracao.update(endereco=endereco, diretorio=str(pasta / "eco"),
                        dominio=str(RAIZ / "exemplos" / "camara" / "dominio.json"))
    (pasta / "no.json").write_text(json.dumps(configuracao), encoding="utf-8")
    processo = subprocess.Popen([binario, pasta / "no.json"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    try:
        assert b"escutando" in processo.stdout.readline()
        resultado = carregar.carregar(endereco, carga)
        assert resultado["recusas"] == []
        yield endereco
    finally:
        processo.kill()
        processo.wait()
        shutil.rmtree(pasta, ignore_errors=True)


def ler(endereco, entidade, relacao):
    status, corpo = carregar.Porta(endereco, "t-agente-camara").pedir(
        "GET", f"/ler?entidade={entidade}&relacao={relacao}&proposito=consultar")
    assert status == 200, corpo
    return corpo["valor"]


def test_c1_dominio_abre_e_declara_as_tres_fontes():
    saida = subprocess.run([CARGO, "test", "-q", "--offline", "-p", "nucleo", "--test", "exemplo_camara"],
                           cwd=RAIZ, capture_output=True, text=True)
    assert saida.returncode == 0, saida.stdout + saida.stderr


def test_c2_baixar_conhece_os_sete_arquivos_e_dados_fica_fora_do_git():
    import baixar

    assert len(baixar.enderecos(2024)) == 7
    assert "dados/" in (RAIZ / ".gitignore").read_text(encoding="utf-8").splitlines()


def test_c3_deputado_que_votou_tem_nome_uf_e_partido(porta):
    assert ler(porta, SALLES, "nome") == {"t": "texto", "v": "Ricardo Salles"}
    assert ler(porta, SALLES, "uf") == {"t": "texto", "v": "SP"}
    assert ler(porta, SALLES, "partido")["t"] == "referencia"


def test_c4_travessia_da_votacao_alcanca_quem_votou(porta, carga):
    votaram = {a["papeis"]["deputado"] for a in carga.acontecimentos
               if a["tipo"] == "voto_registrado" and a["papeis"]["votacao"] == VOTACAO}
    status, corpo = carregar.Porta(porta, "t-agente-camara").pedir(
        "POST", "/atravessar", {"origem": VOTACAO, "proposito": "consultar", "saltos": 1})
    assert status == 200
    assert votaram <= set(corpo["entidades"])


def test_c5_troca_de_partido_vira_filiacao_e_o_vigente_e_o_ultimo(porta, carga):
    filiacoes = [a for a in carga.acontecimentos if a["tipo"] == "filiacao" and a["papeis"]["deputado"] == SALLES]
    assert [a["papeis"]["partido"] for a in filiacoes] == ["partido:PL", "partido:NOVO"]
    primeiro_no_novo = min(a["dados"]["data"]["v"] for a in carga.acontecimentos
                           if a["tipo"] == "voto_registrado" and a["papeis"]["deputado"] == SALLES
                           and a["papeis"]["partido"] == "partido:NOVO")
    assert filiacoes[1]["dados"]["data"]["v"] == primeiro_no_novo
    assert ler(porta, SALLES, "partido") == {"t": "referencia", "v": "partido:NOVO"}


def test_c6_total_de_despesas_e_a_soma_do_valor_liquido(porta):
    linhas = json.loads((RECORTE / "Ano-2024.json").read_text(encoding="utf-8"))["dados"]
    soma = sum(fontes.centavos(r["valorLiquido"]) for r in linhas if r["nomeParlamentar"] == "Ricardo Salles")
    assert ler(porta, SALLES, "total_de_despesas") == {"t": "quantia", "q": soma, "u": "BRL"}


def test_c7_despesa_sem_deputado_fica_de_fora_e_e_contada(carga):
    assert carga.despesas_sem_deputado == {"LIDERANÇA DO PT": 40, "Yury do Paredão": 40}
    assert not any("LIDERAN" in json.dumps(a, ensure_ascii=False) for a in carga.acontecimentos)


def test_c8_nenhum_cpf_entra(carga, tmp_path):
    linhas = json.loads((RECORTE / "Ano-2024.json").read_text(encoding="utf-8"))["dados"]
    cpfs = {re.sub(r"\D", "", r[c]) for r in linhas for c in ("cpf", "cnpjCPF")}
    cpfs = {c for c in cpfs if len(c) == 11}
    assert cpfs, "o recorte tem CPF de deputado e de fornecedor pessoa física"
    pf = [a for a in carga.acontecimentos if a["tipo"] == "fornecedor_registrado" and ":pf:" in a["papeis"]["fornecedor"]]
    assert pf
    texto = json.dumps(carga.acontecimentos, ensure_ascii=False)
    banco = base.montar(carga, tmp_path / "c.sqlite")
    texto += "".join(banco.iterdump())
    formatados = {f"{c[:3]}.{c[3:6]}.{c[6:9]}-{c[9:]}" for c in cpfs}
    assert not [c for c in cpfs | formatados if c in texto]


def test_c9_proposicao_votada_tem_sigla_ementa_votacao_e_autores(porta, carga):
    autorias = [a for a in carga.acontecimentos if a["tipo"] == "autoria"]
    proposicao = autorias[0]["papeis"]["proposicao"]
    assert ler(porta, proposicao, "sigla")["v"]
    assert ler(porta, proposicao, "ementa")["t"] == "texto"
    status, corpo = carregar.Porta(porta, "t-agente-camara").pedir(
        "POST", "/atravessar", {"origem": proposicao, "proposito": "consultar", "saltos": 1})
    alcancadas = set(corpo["entidades"])
    assert any(e.startswith("votacao:") for e in alcancadas)
    assert autorias[0]["papeis"]["autor"] in alcancadas


def test_c10_data_do_mundo_fica_nos_dados(carga):
    for tipo in ("voto_registrado", "votacao_realizada", "despesa_declarada", "filiacao"):
        exemplo = next(a for a in carga.acontecimentos if a["tipo"] == tipo)
        assert exemplo["dados"]["data"]["t"] == "instante"
    voto = next(a for a in carga.acontecimentos if a["tipo"] == "voto_registrado")
    assert time.gmtime(voto["dados"]["data"]["v"] / 1000).tm_year == 2024


def test_c11_carregar_de_novo_nao_duplica(porta, carga):
    antes = ler(porta, SALLES, "total_de_despesas")
    resultado = carregar.carregar(porta, carga)
    assert resultado["recusas"] == []
    assert ler(porta, SALLES, "total_de_despesas") == antes
    assert all(a["chave"] for a in carga.acontecimentos)
    assert len({a["chave"] for a in carga.acontecimentos}) == len(carga.acontecimentos)


def test_c12_sqlite_tem_as_mesmas_contagens(carga, tmp_path):
    banco = base.montar(carga, tmp_path / "c.sqlite")
    contagem = carga.contagem()
    assert banco.execute("SELECT COUNT(*) FROM votos").fetchone()[0] == contagem["voto_registrado"]
    assert banco.execute("SELECT COUNT(*) FROM despesas").fetchone()[0] == contagem["despesa_declarada"]
    assert banco.execute("SELECT COUNT(*) FROM deputados").fetchone()[0] == contagem["deputado_registrado"]
    assert banco.execute("SELECT partido_atual FROM deputados WHERE id = '220633'").fetchone()[0] == "NOVO"
    assert isinstance(banco, sqlite3.Connection)


def test_c8_cpf_do_deputado_nao_entra_nem_na_chave(tmp_path):
    """Trocar o CPF do deputado e o do fornecedor não muda nenhum acontecimento: eles não são lidos."""
    pasta = tmp_path / "recorte"
    shutil.copytree(RECORTE, pasta)
    arquivo = pasta / "Ano-2024.json"
    linhas = json.loads(arquivo.read_text(encoding="utf-8"))
    for r in linhas["dados"]:
        r["cpf"] = "99999999999"
        r["passageiro"] = "Outra Pessoa"
    arquivo.write_text(json.dumps(linhas, ensure_ascii=False), encoding="utf-8")
    assert fontes.montar(pasta).acontecimentos == fontes.montar(RECORTE).acontecimentos
    pf = next(a for a in fontes.montar(RECORTE).acontecimentos if ":pf:" in a["papeis"].get("fornecedor", ""))
    assert pf["papeis"]["fornecedor"].split(":", 2)[2] == fontes.normalizar(pf["papeis"]["fornecedor"].split(":", 2)[2])


def test_c6_linhas_iguais_sao_duas_despesas(tmp_path):
    pasta = tmp_path / "recorte"
    shutil.copytree(RECORTE, pasta)
    arquivo = pasta / "Ano-2024.json"
    linhas = json.loads(arquivo.read_text(encoding="utf-8"))
    salles = next(r for r in linhas["dados"] if r["nomeParlamentar"] == "Ricardo Salles")
    linhas["dados"].append(dict(salles))
    arquivo.write_text(json.dumps(linhas, ensure_ascii=False), encoding="utf-8")
    antes = fontes.montar(RECORTE).contagem()["despesa_declarada"]
    assert fontes.montar(pasta).contagem()["despesa_declarada"] == antes + 1


def buscar(endereco, **parametros):
    import urllib.parse

    consulta = urllib.parse.urlencode({**parametros, "proposito": "consultar"})
    status, corpo = carregar.Porta(endereco, "t-agente-camara").pedir("GET", f"/buscar?{consulta}")
    assert status == 200, corpo
    return corpo["achados"]


def test_spec44_c12_acha_deputado_e_proposicao_pelo_nome(porta):
    assert buscar(porta, texto="Acácio Favacho")[0]["entidade"] == "deputado:204379"
    assert buscar(porta, texto="REQ 3015/2024", relacao="sigla")[0]["entidade"] == "proposicao:2452555"


def atravessar(endereco, **pedido):
    status, corpo = carregar.Porta(endereco, "t-agente-camara").pedir(
        "POST", "/atravessar", {"proposito": "consultar", "saltos": 1, **pedido})
    assert status == 200, corpo
    return corpo


def test_spec45_c13_voto_de_um_deputado_e_contagem_por_voto(porta, carga):
    r = atravessar(porta, origem=VOTACAO, com=SALLES, detalhe=True)
    assert [e["tipo"] for e in r["detalhe"]] == ["voto_registrado"]
    assert r["detalhe"][0]["papeis"]["deputado"] == SALLES
    r = atravessar(porta, origem=VOTACAO, tipos=["voto_registrado"], agrupar_por="dado:voto")
    votos = sum(1 for a in carga.acontecimentos
                if a["tipo"] == "voto_registrado" and a["papeis"]["votacao"] == VOTACAO)
    assert votos > 100 and sum(g["contagem"] for g in r["grupos"]) == votos


def test_spec46_c14_partido_na_colunar_e_salles_trocou(porta):
    import urllib.parse

    consulta = urllib.parse.urlencode({"relacao": "partido", "ordem": "contagem", "maximo": 500,
                                       "proposito": "consultar"})
    prazo = time.monotonic() + 30
    while True:
        status, corpo = carregar.Porta(porta, "t-agente-camara").pedir("GET", f"/agregar?{consulta}")
        assert status == 200, corpo
        salles = [e for e in corpo["entidades"] if e["entidade"] == SALLES]
        if salles:
            break
        assert time.monotonic() < prazo, corpo
        time.sleep(0.2)
    assert salles[0]["contagem"] == 2
    assert salles[0]["ultimo"] == {"t": "referencia", "v": "partido:NOVO"}
    assert corpo["entidades"][0]["contagem"] >= 2


def test_spec48_c10_varias_origens_numa_chamada(porta, carga):
    from collections import Counter

    votos = Counter(a["papeis"]["deputado"] for a in carga.acontecimentos if a["tipo"] == "voto_registrado")
    dois = sorted(d for d, n in votos.items() if n == 4)[:2]
    assert len(dois) == 2
    r = atravessar(porta, origens=dois, tipos=["voto_registrado"], agrupar_por="papel:deputado")
    assert {g["chave"]: g["contagem"] for g in r["grupos"]} == {dois[0]: 4, dois[1]: 4}


def test_spec49_c9_votos_sim_pelo_filtro_por_dado(porta, carga):
    r = atravessar(porta, origem=VOTACAO, tipos=["voto_registrado"], onde={"voto": "Sim"},
                   agrupar_por="papel:deputado")
    sim = sum(1 for a in carga.acontecimentos if a["tipo"] == "voto_registrado"
              and a["papeis"]["votacao"] == VOTACAO and a["dados"]["voto"]["v"] == "Sim")
    assert sim > 0 and r["atravessados"] == sim
    assert "entidades" not in r and "acontecimentos" not in r


def test_spec51_c7_descricao_sem_a_sigla_volta_parcial(porta, carga):
    descricoes = [a for a in carga.acontecimentos if a["tipo"] != "voto_registrado"
                  and "descricao" in a.get("dados", {})]
    assert descricoes, "o recorte tem votações com descrição"
    palavras = descricoes[0]["dados"]["descricao"]["v"].split()[:2]
    achados = buscar(porta, texto=" ".join(palavras + ["zzzpalavraausente"]), relacao="descricao_da_votacao")
    # Os que têm mais palavras vêm primeiro: o primeiro só não tem a ausente.
    assert achados and achados[0]["faltaram"] == ["zzzpalavraausente"]
    assert all("zzzpalavraausente" in a["faltaram"] for a in achados)


def _dominio_da_camara():
    return json.loads((RAIZ / "exemplos" / "camara" / "dominio.json").read_text(encoding="utf-8"))


def test_spec52_c6_todo_tipo_e_todo_papel_tem_significado():
    for t in _dominio_da_camara()["tipos"]:
        assert t.get("significado"), t["nome"]
        assert set(t["papeis"]) == set(t.get("significado_dos_papeis", {})), t["nome"]
        assert all(t["significado_dos_papeis"].values()), t["nome"]


def test_spec52_c7_todo_dado_gravado_tem_significado(carga):
    explicados = {t["nome"]: set(t.get("significado_dos_dados", {})) for t in _dominio_da_camara()["tipos"]}
    for a in carga.acontecimentos:
        faltam = set(a["dados"]) - explicados[a["tipo"]]
        assert not faltam, (a["tipo"], faltam)
