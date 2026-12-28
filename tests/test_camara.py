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
if not RECORTE.is_dir():
    # O recorte fica fora do git (`dados/` no .gitignore): sem ele, o módulo é pulado em vez de dar erro em cada teste.
    pytest.skip("recorte da Câmara não montado em tests/dados/camara/", allow_module_level=True)
CARGO = shutil.which("cargo") or str(Path.home() / ".cargo" / "bin" / "cargo")
SALLES = "deputado:220633"
VOTACAO = "votacao:2432975-44"
# O diretório do ecossistema que a fixture `porta` abriu.
ESTADO: dict = {}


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
    ESTADO["eco"] = pasta / "eco"
    try:
        assert b"escutando" in processo.stdout.readline()
        resultado = carregar.carregar(endereco, carga)
        assert resultado["recusas"] == []
        yield endereco
    finally:
        processo.kill()
        processo.wait()
        shutil.rmtree(pasta, ignore_errors=True)


@pytest.fixture(scope="module")
def resolvidos(porta, carga):
    """Os acontecimentos como foram escritos: marcadores trocados pelos identificadores do cofre (spec 55)."""
    return carregar.resolver(carregar.Porta(porta, carregar.TOKEN), carga)


@pytest.fixture(scope="module")
def para_o_sqlite(porta, carga):
    return carregar.resolver(carregar.Porta(porta, carregar.TOKEN), carga, guardar=False)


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


def test_c8_nenhum_cpf_entra(resolvidos, para_o_sqlite, tmp_path):
    linhas = json.loads((RECORTE / "Ano-2024.json").read_text(encoding="utf-8"))["dados"]
    cpfs = {re.sub(r"\D", "", r[c]) for r in linhas for c in ("cpf", "cnpjCPF")}
    cpfs = {c for c in cpfs if len(c) == 11}
    assert cpfs, "o recorte tem CPF de deputado e de fornecedor pessoa física"
    pf = [a for a in resolvidos if a["tipo"] == "pessoa_fornecedora_registrada"]
    assert pf
    texto = json.dumps(resolvidos, ensure_ascii=False)
    banco = base.montar(para_o_sqlite, tmp_path / "c.sqlite")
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


def test_c12_sqlite_tem_as_mesmas_contagens(carga, para_o_sqlite, tmp_path):
    banco = base.montar(para_o_sqlite, tmp_path / "c.sqlite")
    contagem = carga.contagem()
    assert banco.execute("SELECT COUNT(*) FROM votos").fetchone()[0] == contagem["voto_registrado"]
    assert banco.execute("SELECT COUNT(*) FROM despesas").fetchone()[0] == contagem["despesa_declarada"]
    assert banco.execute("SELECT COUNT(*) FROM deputados").fetchone()[0] == contagem["deputado_registrado"]
    assert banco.execute("SELECT partido_atual FROM deputados WHERE id = '220633'").fetchone()[0] == "NOVO"
    assert isinstance(banco, sqlite3.Connection)


def test_c8_cpf_do_deputado_nao_entra_nem_na_chave(tmp_path):
    """Trocar o CPF do deputado e o passageiro não muda nenhum acontecimento: eles não são lidos. O CPF do fornecedor
    pessoa física só vira a chave do marcador, que o cofre troca por um identificador opaco (spec 55)."""
    pasta = tmp_path / "recorte"
    shutil.copytree(RECORTE, pasta)
    arquivo = pasta / "Ano-2024.json"
    linhas = json.loads(arquivo.read_text(encoding="utf-8"))
    for r in linhas["dados"]:
        r["cpf"] = "99999999999"
        r["passageiro"] = "Outra Pessoa"
    arquivo.write_text(json.dumps(linhas, ensure_ascii=False), encoding="utf-8")
    assert fontes.montar(pasta).acontecimentos == fontes.montar(RECORTE).acontecimentos
    pf = next(a for a in fontes.montar(RECORTE).acontecimentos if a["tipo"] == "pessoa_fornecedora_registrada")
    assert fontes.de_marcador(pf["papeis"]["fornecedor"])[0] == "fornecedor:pf"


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


# ---------- spec 55: titulares opacos na Câmara ----------

OPACO = re.compile(r"^fornecedor:(pf|sem_documento):[0-9a-f]{32}$")


def pessoas_fornecedoras(resolvidos) -> list[str]:
    return [a["papeis"]["fornecedor"] for a in resolvidos if a["tipo"] == "pessoa_fornecedora_registrada"]


def nomes_de_pessoas_fornecedoras() -> list[str]:
    linhas = json.loads((RECORTE / "Ano-2024.json").read_text(encoding="utf-8"))["dados"]
    return sorted({r["fornecedor"] for r in linhas if len(re.sub(r"\D", "", r["cnpjCPF"] or "")) != 14})


def test_spec55_c1_dominio_declara_os_titulares():
    dominio = json.loads((RAIZ / "exemplos" / "camara" / "dominio.json").read_text(encoding="utf-8"))
    assert dominio["titulares"] == ["fornecedor:pf", "fornecedor:sem_documento"]


def test_spec55_c2_nome_da_pessoa_fornecedora_e_pessoal():
    dominio = json.loads((RAIZ / "exemplos" / "camara" / "dominio.json").read_text(encoding="utf-8"))
    relacao = next(r for r in dominio["relacoes"] if r["nome"] == "nome_da_pessoa_fornecedora")
    assert relacao["pessoal"] is True
    assert relacao["significado"]


def test_spec55_c3_identificador_de_pessoa_fornecedora_e_opaco(resolvidos):
    fornecedores = {e for a in resolvidos for e in a["papeis"].values()
                    if e.startswith(("fornecedor:pf:", "fornecedor:sem_documento:"))}
    assert fornecedores, "o recorte tem fornecedor pessoa física"
    assert all(OPACO.match(f) for f in fornecedores), fornecedores


def test_spec55_c4_nome_de_pessoa_fornecedora_nao_vai_ao_disco(porta, resolvidos):
    nomes = nomes_de_pessoas_fornecedoras()[:50]
    assert nomes
    formas = {n for nome in nomes for n in (nome, fontes.normalizar(nome))}
    achados = []
    for arquivo in ESTADO["eco"].rglob("*"):
        if arquivo.is_file():
            conteudo = arquivo.read_bytes()
            achados += [(arquivo, n) for n in formas if n.encode() in conteudo]
    assert not achados, achados


def test_spec55_c5_mesmo_cpf_grafias_diferentes_mesma_entidade(porta, tmp_path):
    pasta = tmp_path / "recorte"
    shutil.copytree(RECORTE, pasta)
    arquivo = pasta / "Ano-2024.json"
    linhas = json.loads(arquivo.read_text(encoding="utf-8"))
    pf = next(r for r in linhas["dados"] if len(re.sub(r"\D", "", r["cnpjCPF"] or "")) == 11)
    outra = dict(pf, fornecedor=pf["fornecedor"].lower() + " ", valorLiquido="1.00")
    linhas["dados"].append(outra)
    arquivo.write_text(json.dumps(linhas, ensure_ascii=False), encoding="utf-8")
    acontecimentos = carregar.resolver(carregar.Porta(porta, carregar.TOKEN), fontes.montar(pasta), guardar=False)
    da_pessoa = {a["papeis"]["fornecedor"] for a in acontecimentos
                 if a["tipo"] == "despesa_declarada" and a["papeis"]["fornecedor"].startswith("fornecedor:pf:")}
    assert len(da_pessoa) == 1, da_pessoa


def test_spec55_c6_sem_documento_pelo_nome_normalizado(porta):
    marcador = fontes.fornecedor_de("", "José da Silva")
    assert fontes.de_marcador(marcador) == ("fornecedor:sem_documento", "JOSE DA SILVA")
    cliente = carregar.Porta(porta, carregar.TOKEN)
    carga = fontes.Carga(acontecimentos=[fontes.acontecimento("despesa_declarada", {"fornecedor": m}, {}, f"x/{m}")
                                         for m in (marcador, fontes.fornecedor_de(None, "JOSÉ  DA SILVA"))])
    a, b = carregar.resolver(cliente, carga, guardar=False)
    assert a["papeis"]["fornecedor"] == b["papeis"]["fornecedor"]
    assert OPACO.match(a["papeis"]["fornecedor"])


def referencia_do_nome(porta, resolvidos) -> str:
    pessoa = pessoas_fornecedoras(resolvidos)[0]
    valor = ler(porta, pessoa, "nome_da_pessoa_fornecedora")
    assert valor["v"].startswith(f"cofre:{pessoa}/"), valor
    return valor["v"]


def test_spec55_c8_agente_nao_le_o_nome(porta, resolvidos):
    referencia = referencia_do_nome(porta, resolvidos)
    status, corpo = carregar.Porta(porta, "t-agente-camara").pedir(
        "GET", f"/cofre?referencia={referencia}&proposito=prestacao_de_contas")
    assert status == 403, corpo


def test_spec55_c9_carga_le_o_nome_com_prestacao_de_contas(porta, resolvidos):
    referencia = referencia_do_nome(porta, resolvidos)
    status, corpo = carregar.Porta(porta, carregar.TOKEN).pedir(
        "GET", f"/cofre?referencia={referencia}&proposito=prestacao_de_contas")
    assert status == 200, corpo
    assert corpo["texto"] in nomes_de_pessoas_fornecedoras()


def test_spec55_c10_sqlite_com_os_mesmos_identificadores_e_sem_o_nome(resolvidos, para_o_sqlite, tmp_path):
    banco = base.montar(para_o_sqlite, tmp_path / "c.sqlite")
    pessoas = {p.split(":", 1)[1] for p in pessoas_fornecedoras(resolvidos)}
    linhas = banco.execute("SELECT id, nome FROM fornecedores WHERE id LIKE 'pf:%' OR id LIKE 'sem_documento:%'")
    no_sqlite = dict(linhas.fetchall())
    assert set(no_sqlite) == pessoas
    assert set(no_sqlite.values()) == {None}
    despesas = {f for (f,) in banco.execute("SELECT fornecedor_id FROM despesas WHERE fornecedor_id LIKE 'pf:%'")}
    assert despesas <= pessoas and despesas
    texto = "".join(banco.iterdump())
    assert not [n for n in nomes_de_pessoas_fornecedoras() if n in texto or fontes.normalizar(n) in texto]


def test_spec55_c11_pessoa_juridica_continua_pelo_cnpj(porta, resolvidos):
    pj = next(a for a in resolvidos if a["tipo"] == "fornecedor_registrado")
    fornecedor = pj["papeis"]["fornecedor"]
    assert re.fullmatch(r"fornecedor:pj:\d{14}", fornecedor), fornecedor
    assert ler(porta, fornecedor, "nome_do_fornecedor") == pj["dados"]["nome"]


def test_spec56_c11_camara_declara_as_especies(porta):
    dominio = json.loads((RAIZ / "exemplos" / "camara" / "dominio.json").read_text(encoding="utf-8"))
    especies = dominio["especies"]
    esperadas = {"deputado", "partido", "votacao", "proposicao", "bancada", "fornecedor:pj", "fornecedor:pf",
                 "fornecedor:sem_documento"}
    assert set(especies) == esperadas
    assert all(e["significado"] for e in especies.values())
    for especie in ("deputado", "votacao", "proposicao", "fornecedor:pj", "fornecedor:pf"):
        assert especies[especie]["rotulo"], especie
    status, corpo = carregar.Porta(porta, "t-agente-camara").pedir(
        "GET", "/entidades?especie=deputado&proposito=consultar&maximo=500")
    assert status == 200, corpo
    salles = next(e for e in corpo["entidades"] if e["entidade"] == SALLES)
    assert salles["rotulo"] == {"t": "texto", "v": "Ricardo Salles"}


# Spec 59-avaliar-pelo-sentido: as perguntas por sentido não trazem o que as acharia pelas palavras.
def _por_sentido():
    return json.loads((RAIZ / "exemplos" / "camara" / "perguntas_por_sentido.json").read_text(encoding="utf-8"))


def _normal(texto):
    import unicodedata
    return unicodedata.normalize("NFKD", texto).encode("ascii", "ignore").decode().lower()


def test_spec59_c1_doze_perguntas_ou_mais_com_gabarito():
    perguntas = _por_sentido()
    assert len(perguntas) >= 12
    assert [p["id"] for p in perguntas] == [f"s{i:02}" for i in range(1, len(perguntas) + 1)]
    for p in perguntas:
        assert p["gabarito"].get("entidades") or p["gabarito"].get("valor"), p["id"]
        assert p["sql"]["entidades"] or p["sql"]["valor"], p["id"]


def test_spec59_c1_gabaritos_recalculados_no_sqlite_sao_os_gravados():
    banco = RAIZ / "dados" / "camara" / "camara.sqlite"
    if not banco.exists():
        pytest.skip("dados/camara/camara.sqlite não montado")
    import perguntas as gerador
    assert gerador.gabaritos_por_sentido(sqlite3.connect(banco)) == _por_sentido()


def test_spec59_c2_sem_identificador_nome_ou_sigla():
    banco = RAIZ / "dados" / "camara" / "camara.sqlite"
    conexao = sqlite3.connect(banco) if banco.exists() else None
    for p in _por_sentido():
        texto = _normal(p["texto"])
        proibidos = [p["alvo"]["entidade"], p["alvo"]["entidade"].split(":", 1)[1], *p["gabarito"].get("entidades", [])]
        # A sigla do alvo e a da proposição principal ("PL 81/2024" em "EMP 1 => PL 81/2024").
        proibidos += [parte.strip() for parte in p["alvo"]["sigla"].split("=>")]
        if conexao:
            for entidade in p["gabarito"].get("entidades", []):
                id_ = entidade.split(":", 1)[1]
                nome = conexao.execute("SELECT nome FROM deputados WHERE id = ?", (id_,)).fetchone()
                if nome:
                    proibidos.append(nome[0])
        for proibido in proibidos:
            assert _normal(proibido) not in texto, (p["id"], proibido)


def test_spec59_c3_alvo_achado_por_um_trecho_que_a_pergunta_nao_traz():
    for p in _por_sentido():
        assert p["alvo"]["entidade"].startswith("proposicao:")
        trecho = p["alvo"]["trecho"]
        assert trecho and _normal(trecho) not in _normal(p["texto"]), p["id"]
        assert p["alvo"]["entidade"].split(":", 1)[1] in (p["sql"]["entidades"] or p["sql"]["valor"])


def test_spec59_c3_alvo_e_o_unico_do_seu_tipo_com_aquela_ementa():
    banco = RAIZ / "dados" / "camara" / "camara.sqlite"
    if not banco.exists():
        pytest.skip("dados/camara/camara.sqlite não montado")
    conexao = sqlite3.connect(banco)
    for p in _por_sentido():
        tipo = p["alvo"]["sigla"].split()[0]
        id_ = p["alvo"]["entidade"].split(":", 1)[1]
        iguais = conexao.execute(
            "SELECT COUNT(*) FROM proposicoes WHERE sigla LIKE ? AND ementa = "
            "(SELECT ementa FROM proposicoes WHERE id = ?)", (f"{tipo} %", id_)).fetchone()[0]
        assert iguais == 1, p["id"]
    import perguntas as gerador
    with pytest.raises(AssertionError, match="mesma ementa"):
        gerador.alvo(conexao, "EMP 11 => PL 2/2024", "depreciação acelerada")
