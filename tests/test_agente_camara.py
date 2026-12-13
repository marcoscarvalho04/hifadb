"""Spec 43: o laço do agente com um cliente falso no lugar da API, contra um nó real carregado com o recorte."""

import json
import sqlite3
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

RAIZ = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(RAIZ / "exemplos" / "camara"))
pytest.importorskip("anthropic")
import agente  # noqa: E402
import carregar  # noqa: E402
import avaliar  # noqa: E402
import ferramentas  # noqa: E402
import perguntas as gerador  # noqa: E402
import sqlite as base  # noqa: E402
from test_camara import carga, porta  # noqa: E402,F401  (fixtures: o nó carregado com o recorte)

SALLES = "deputado:220633"


class Bloco(SimpleNamespace):
    def to_dict(self):
        return dict(vars(self))


def mensagem(*blocos, parada="tool_use"):
    uso = SimpleNamespace(input_tokens=100, output_tokens=20, cache_read_input_tokens=0, cache_creation_input_tokens=0)
    return SimpleNamespace(content=list(blocos), stop_reason=parada, usage=uso)


def chamada(id_, nome, entrada):
    return Bloco(type="tool_use", id=id_, name=nome, input=entrada)


class ClienteFalso:
    """Devolve as mensagens do roteiro, uma por pedido, e guarda o que recebeu."""

    def __init__(self, roteiro):
        self.roteiro = list(roteiro)
        self.pedidos = []
        self.beta = SimpleNamespace(messages=SimpleNamespace(create=self.criar))

    def criar(self, **pedido):
        self.pedidos.append(pedido)
        return self.roteiro.pop(0)


PERGUNTA = {"id": "t01", "texto": "Qual é o partido atual de deputado:220633?",
            "gabarito": {"entidades": ["partido:NOVO"]}}


@pytest.fixture(scope="module")
def sqlite_do_recorte(tmp_path_factory, porta, carga):  # noqa: F811
    caminho = tmp_path_factory.mktemp("sqlite") / "c.sqlite"
    acontecimentos = carregar.resolver(carregar.Porta(porta, carregar.TOKEN), carga, guardar=False)
    base.montar(acontecimentos, caminho).close()
    return caminho


def test_c13_ecossistema_de_ponta_a_ponta(porta):  # noqa: F811
    cliente = ClienteFalso([
        mensagem(chamada("a", "ler", {"entidade": SALLES, "relacao": "partido"})),
        mensagem(chamada("b", "responder", {"entidades": ["partido:NOVO"], "valor": ""})),
    ])
    e = agente.responder(cliente, "ecossistema", ferramentas.Ecossistema(porta), PERGUNTA)
    assert e.acerto and len(e.chamadas) == 1
    resultado = cliente.pedidos[1]["messages"][2]["content"][0]
    assert "partido:NOVO" in resultado["content"] and not resultado["is_error"]


def test_c13_sqlite_de_ponta_a_ponta(sqlite_do_recorte):
    cliente = ClienteFalso([
        mensagem(chamada("a", "consultar_sql", {"sql": "SELECT partido_atual FROM deputados WHERE id = '220633'"})),
        mensagem(chamada("b", "responder", {"entidades": ["partido:NOVO"], "valor": ""})),
    ])
    e = agente.responder(cliente, "sqlite", ferramentas.Sqlite(sqlite_do_recorte), PERGUNTA)
    assert e.acerto and e.chamadas[0]["ferramenta"] == "consultar_sql"


def test_c3_ecossistema_so_tem_buscar_ler_por_que_e_atravessar():
    assert [d["name"] for d in ferramentas.Ecossistema.definicoes] == ["buscar", "ler", "por_que", "atravessar", "agregar"]
    assert ferramentas.TOKEN == "t-agente-camara"


def test_c4_sqlite_so_le(sqlite_do_recorte):
    assert [d["name"] for d in ferramentas.Sqlite.definicoes] == ["esquema", "consultar_sql"]
    antes = sqlite_do_recorte.read_bytes()
    texto, erro = ferramentas.Sqlite(sqlite_do_recorte).executar("consultar_sql", {"sql": "DELETE FROM votos"})
    assert erro and "readonly" in texto.lower()
    assert sqlite_do_recorte.read_bytes() == antes


def test_c5_mesmo_modelo_sistema_e_limites_nas_duas_bases(porta, sqlite_do_recorte):  # noqa: F811
    pedidos = {}
    for nome, b in (("ecossistema", ferramentas.Ecossistema(porta)), ("sqlite", ferramentas.Sqlite(sqlite_do_recorte))):
        cliente = ClienteFalso([mensagem(chamada("b", "responder", {"entidades": [], "valor": ""}))])
        agente.responder(cliente, nome, b, PERGUNTA)
        pedidos[nome] = cliente.pedidos[0]
    e, s = pedidos["ecossistema"], pedidos["sqlite"]
    for campo in ("model", "max_tokens", "output_config", "fallbacks"):
        assert e[campo] == s[campo]
    assert e["model"] == "claude-sonnet-5-5"
    assert e["system"][0]["text"].startswith(agente.DOMINIO) and s["system"][0]["text"].startswith(agente.DOMINIO)
    assert e["tools"][-1] == s["tools"][-1] == ferramentas.RESPONDER


def test_c6_resultado_grande_chega_cortado_com_aviso():
    texto = ferramentas.cortar("x" * 25_000)
    assert len(texto) < 20_100 and "5000 caracteres de 25000" in texto


def test_c7_erro_da_porta_volta_como_erro_e_o_laco_continua(porta):  # noqa: F811
    cliente = ClienteFalso([
        mensagem(chamada("a", "ler", {"entidade": SALLES, "relacao": "nao_existe"})),
        mensagem(chamada("b", "responder", {"entidades": ["partido:NOVO"], "valor": ""})),
    ])
    e = agente.responder(cliente, "ecossistema", ferramentas.Ecossistema(porta), PERGUNTA)
    assert e.chamadas[0]["erro"] and e.acerto
    assert cliente.pedidos[1]["messages"][2]["content"][0]["is_error"]


def test_c8_sem_responder_para_em_25_chamadas_e_conta_errada(sqlite_do_recorte):
    roteiro = [mensagem(chamada(f"c{i}", "esquema", {})) for i in range(30)]
    e = agente.responder(ClienteFalso(roteiro), "sqlite", ferramentas.Sqlite(sqlite_do_recorte), PERGUNTA)
    assert len(e.chamadas) == 25 and not e.acerto and e.resposta is None


def test_c9_correcao_deterministica():
    assert agente.corrigir({"entidades": ["a", "b"]}, {"entidades": ["b", "a"], "valor": ""})
    assert not agente.corrigir({"entidades": ["a", "b"]}, {"entidades": ["a"], "valor": ""})
    assert agente.corrigir({"valor": {"numero": 1234.56}}, {"entidades": [], "valor": "R$ 1.234,56"})
    assert agente.corrigir({"valor": {"numero": 1234.56}}, {"entidades": [], "valor": "1234.56"})
    assert not agente.corrigir({"valor": {"numero": 1234.56}}, {"entidades": [], "valor": "123456"})
    assert agente.corrigir({"valor": {"data": "2024-07-10"}}, {"entidades": [], "valor": "2024-07-10"})
    assert agente.corrigir({"valor": {"texto": "Não"}}, {"entidades": [], "valor": "nao"})
    assert not agente.corrigir({"valor": {"texto": "Não"}}, None)


def test_c10_execucao_gravada_com_tokens_tempo_e_transcricao(sqlite_do_recorte, tmp_path):
    cliente = ClienteFalso([
        mensagem(chamada("a", "esquema", {})),
        mensagem(chamada("b", "responder", {"entidades": ["partido:NOVO"], "valor": ""})),
    ])
    e = agente.responder(cliente, "sqlite", ferramentas.Sqlite(sqlite_do_recorte), PERGUNTA)
    agente.gravar(e, tmp_path)
    gravado = json.loads((tmp_path / "sqlite-t01.json").read_text(encoding="utf-8"))
    assert gravado["tokens_de_entrada"] == 200 and gravado["tokens_de_saida"] == 40
    assert gravado["segundos"] >= 0 and len(gravado["transcricao"]) == 5 and gravado["chamadas"]


def test_c1_c2_vinte_perguntas_metade_com_identificador():
    p = json.loads((RAIZ / "exemplos" / "camara" / "perguntas.json").read_text(encoding="utf-8"))[:20]
    assert len(p) == 20 and sum(x["com_identificador"] for x in p) == 10
    for x in p:
        assert x["categoria"] and (x["sql"]["entidades"] or x["sql"]["valor"]) and x["gabarito"]
        assert ("deputado:" in x["texto"] or "votacao:" in x["texto"]) == x["com_identificador"]
    assert [x[0] for x in gerador.PERGUNTAS][:20] == [x["id"] for x in p]


def test_c11_c12_relatorio_por_base_categoria_e_identificador():
    p = [{"id": "t01", "categoria": "pontual", "com_identificador": True},
         {"id": "t02", "categoria": "despesa", "com_identificador": False}]
    es = [agente.Execucao(pergunta=i, base=b, acerto=(b == "sqlite"), segundos=1.0, tokens_de_entrada=1000,
                          tokens_de_saida=100) for i in ("t01", "t02") for b in ("ecossistema", "sqlite")]
    texto = avaliar.relatorio(es, p, "teste")
    assert "| sqlite | 2/2 |" in texto and "| ecossistema | 0/2 |" in texto
    assert "| pontual | 0/1 | 1/1 |" in texto and "**com identificador**" in texto and "US$" in texto
    assert isinstance(sqlite3.sqlite_version, str)


def test_c8_limite_vale_dentro_de_um_lote_paralelo(sqlite_do_recorte):
    lote = mensagem(*[chamada(f"c{i}", "esquema", {}) for i in range(40)])
    e = agente.responder(ClienteFalso([lote]), "sqlite", ferramentas.Sqlite(sqlite_do_recorte), PERGUNTA)
    assert len(e.chamadas) == 25 and not e.acerto


def test_c7_porta_fora_do_ar_volta_como_erro():
    import socket

    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        endereco = f"127.0.0.1:{s.getsockname()[1]}"
    texto, erro = ferramentas.Ecossistema(endereco).executar("ler", {"entidade": SALLES, "relacao": "nome"})
    assert erro and "porta" in texto


def test_spec44_c13_buscar_acha_pelo_nome_e_o_sistema_diz_isso(porta):  # noqa: F811
    texto, erro = ferramentas.Ecossistema(porta).executar("buscar", {"texto": "Ricardo Salles"})
    assert not erro and SALLES in texto
    assert "use `buscar`" in agente.BASES["ecossistema"]


def test_spec45_c14_atravessar_expoe_filtros_e_agrupamento():
    atravessar = next(d for d in ferramentas.Ecossistema.definicoes if d["name"] == "atravessar")
    assert {"tipos", "com", "pular", "agrupar_por", "somar"} <= set(atravessar["input_schema"]["properties"])
    assert "`agrupar_por`" in agente.BASES["ecossistema"] and "`com`" in agente.BASES["ecossistema"]


def test_spec46_c15_agregar_e_o_sistema_diz_quando_usar():
    assert "agregar" in [d["name"] for d in ferramentas.Ecossistema.definicoes]
    assert "use `agregar`" in agente.BASES["ecossistema"]


def test_spec47_c1_c2_cinco_novas_e_as_vinte_de_antes_iguais():
    import subprocess

    p = json.loads((RAIZ / "exemplos" / "camara" / "perguntas.json").read_text(encoding="utf-8"))
    assert [x["id"] for x in p] == [f"p{i:02d}" for i in range(1, 26)]
    antes = subprocess.run(["git", "show", "a6da27f:exemplos/camara/perguntas.json"], cwd=RAIZ, capture_output=True,
                           check=True).stdout
    assert json.loads(antes) == p[:20]
    novas = p[20:]
    assert sorted(x["categoria"] for x in novas) == ["entre_fontes"] * 3 + ["historico_mundo"] * 2
    for x in novas:
        assert x["gabarito"] and (x["sql"]["entidades"] or x["sql"]["valor"])
        assert ("deputado:" in x["texto"] or "votacao:" in x["texto"]) == x["com_identificador"]


def test_spec47_c3_rodada_anterior_entra_como_coluna(tmp_path, monkeypatch):
    monkeypatch.setattr(avaliar, "RAIZ", tmp_path)
    pasta = tmp_path / "dados" / "camara" / "rodadas" / "velha"
    agente.gravar(agente.Execucao(pergunta="t01", base="ecossistema", acerto=False, segundos=9.0), pasta)
    p = [{"id": "t01", "categoria": "pontual", "com_identificador": True},
         {"id": "t02", "categoria": "pontual", "com_identificador": True}]
    velhas = avaliar.anteriores("velha", p)
    assert [e.base for e in velhas] == ["ecossistema (velha)"]
    novas = [agente.Execucao(pergunta=i, base="ecossistema", acerto=True, segundos=1.0) for i in ("t01", "t02")]
    texto = avaliar.relatorio(novas + velhas, p, "nova")
    assert "| ecossistema (velha) | 0/1 |" in texto and "| ecossistema | 2/2 |" in texto
    assert "| t02 | pontual | sim | ✅ 0 ch., 1 s | — |" in texto


def test_spec47_c5_mesmo_modelo_esforco_limites_e_sistema_do_sqlite():
    assert (agente.MODELO, agente.ESFORCO, agente.MAXIMO_DE_CHAMADAS, ferramentas.LIMITE) ==         ("claude-sonnet-5-5", "medium", 25, 20_000)
    import subprocess

    antes = subprocess.run(["git", "show", "a6da27f:exemplos/camara/agente.py"], cwd=RAIZ, capture_output=True,
                           check=True, text=True, encoding="utf-8").stdout
    assert agente.BASES["sqlite"] in antes


def test_spec48_c11_com_e_origens_expostos():
    por_nome = {d["name"]: d for d in ferramentas.Ecossistema.definicoes}
    assert "com" in por_nome["buscar"]["input_schema"]["properties"]
    assert "origens" in por_nome["atravessar"]["input_schema"]["properties"]
    assert "`origens`" in agente.BASES["ecossistema"] and "`buscar` com `com`" in agente.BASES["ecossistema"]


def test_spec49_c10_onde_exceto_e_listar():
    atravessar = next(d for d in ferramentas.Ecossistema.definicoes if d["name"] == "atravessar")
    assert {"onde", "exceto", "listar"} <= set(atravessar["input_schema"]["properties"])
    assert "`onde`" in agente.BASES["ecossistema"] and "só vêm com `listar`" in agente.BASES["ecossistema"]


def test_spec49_c10_pares_viram_o_mapa_da_porta(porta):  # noqa: F811
    texto, erro = ferramentas.Ecossistema(porta).executar("atravessar", {
        "origem": "votacao:2432975-44", "saltos": 1, "detalhe": False, "tipos": ["voto_registrado"],
        "onde": [{"dado": "voto", "valor": "Sim"}], "agrupar_por": "papel:deputado"})
    assert not erro and '"atravessados"' in texto and '"entidades"' not in texto


def test_spec51_c8_parcial_exposto_ao_agente():
    buscar = next(d for d in ferramentas.Ecossistema.definicoes if d["name"] == "buscar")
    assert "`faltaram`" in buscar["description"] and "`parcial: true`" in buscar["description"]
    assert "`faltaram`" in agente.BASES["ecossistema"]


def test_spec52_c8_sem_manual_sem_o_texto_dos_dados():
    for base in ("ecossistema", "sqlite"):
        texto = agente.texto_de_sistema(base, sem_manual=True)
        assert agente.DOMINIO not in texto
        assert "Deputados que votaram" not in texto and "deputado_registrado" not in texto
        assert "Relações que `ler`" not in texto
    assert agente.DOMINIO in agente.texto_de_sistema("sqlite", sem_manual=False)


def test_spec52_c9_ecossistema_sem_manual_tem_dominio(porta):  # noqa: F811
    eco = ferramentas.Ecossistema(porta, sem_manual=True)
    assert "dominio" in {d["name"] for d in eco.definicoes}
    assert "dominio" not in {d["name"] for d in ferramentas.Ecossistema(porta).definicoes}
    texto, erro = eco.executar("dominio", {})
    assert not erro and '"relacoes"' in texto and '"tipos"' in texto


def test_spec52_c10_sqlite_sem_manual_igual():
    assert {d["name"] for d in ferramentas.Sqlite.definicoes} == {"esquema", "consultar_sql"}


def test_spec52_c11_relatorio_diz_sem_manual():
    import avaliar

    p = {"id": "p01", "categoria": "pontual", "com_identificador": True, "texto": "?", "gabarito": {}}
    e = agente.Execucao(pergunta="p01", base="sqlite")
    assert "Sem manual" in avaliar.relatorio([e], [p], "r", sem_manual=True)
    assert "Sem manual" not in avaliar.relatorio([e], [p], "r")


# Spec 59-avaliar-pelo-sentido: a ferramenta semelhantes, a base rag e o relatório, sem chamar o modelo.
class PortaComSemelhantes:
    """Uma porta falsa que guarda os pedidos e responde /semelhantes e /atravessar."""

    def __init__(self):
        self.pedidos = []

    def __call__(self, metodo, caminho, corpo=None):
        self.pedidos.append((metodo, caminho, corpo))
        if caminho == "/dominio":
            return 200, {"relacoes": [{"nome": "sigla"}, {"nome": "nome"}]}
        if caminho.startswith("/ler?"):
            return 200, {"valor": {"t": "texto", "v": "EMP 7"} if "relacao=sigla" in caminho else None}
        if caminho.startswith("/semelhantes"):
            achados = [{"entidade": f"proposicao:{i}", "relacao": "ementa", "valor": f"ementa {i}",
                        "semelhanca": 0.9 - i / 100, "rotulo": f"EMP {i}"} for i in range(10)]
            return 200, {"semelhantes": achados}
        return 200, {"entidades": [corpo["origem"]], "acontecimentos": [{"tipo": "autoria"}]}


def test_spec59_c4_sentido_acrescenta_semelhantes_com_o_proposito():
    assert "semelhantes" not in {d["name"] for d in ferramentas.Ecossistema("127.0.0.1:1").definicoes}
    eco = ferramentas.Ecossistema("127.0.0.1:1", sentido=True)
    assert "semelhantes" in {d["name"] for d in eco.definicoes}
    falsa = PortaComSemelhantes()
    eco._pedir = falsa
    texto, erro = eco.executar("semelhantes", {"texto": "gás no subsolo", "especie": "proposicao"})
    metodo, caminho, _ = falsa.pedidos[0]
    assert not erro and metodo == "GET" and caminho.startswith("/semelhantes?")
    assert "proposito=consultar" in caminho and "especie=proposicao" in caminho and "proposicao:0" in texto


def test_spec59_c5_rag_uma_chamada_so_e_a_unica_ferramenta_e_responder():
    rag = ferramentas.Rag("127.0.0.1:1")
    rag.porta._pedir = PortaComSemelhantes()
    cliente = ClienteFalso([mensagem(chamada("a", "responder", {"entidades": ["partido:NOVO"], "valor": ""}))])
    e = agente.responder(cliente, "rag", rag, PERGUNTA)
    assert len(cliente.pedidos) == 1
    assert [t["name"] for t in cliente.pedidos[0]["tools"]] == ["responder"]
    assert e.acerto and e.chamadas[0]["ferramenta"] == "semelhantes"


def test_spec59_c5_rag_sem_responder_nao_tem_segunda_chamada():
    rag = ferramentas.Rag("127.0.0.1:1")
    rag.porta._pedir = PortaComSemelhantes()
    cliente = ClienteFalso([mensagem(Bloco(type="text", text="não sei"), parada="end_turn"),
                            mensagem(chamada("b", "responder", {"entidades": [], "valor": ""}))])
    e = agente.responder(cliente, "rag", rag, PERGUNTA)
    assert len(cliente.pedidos) == 1 and e.resposta is None and not e.acerto


def test_spec59_c6_contexto_do_rag_sao_as_10_primeiras_com_as_ligacoes():
    rag = ferramentas.Rag("127.0.0.1:1")
    falsa = PortaComSemelhantes()
    rag.porta._pedir = falsa
    cliente = ClienteFalso([mensagem(chamada("a", "responder", {"entidades": [], "valor": ""}))])
    agente.responder(cliente, "rag", rag, PERGUNTA)
    _, consulta, _ = falsa.pedidos[0]
    assert "maximo=10" in consulta and "especie" not in consulta
    travessias = [corpo for metodo, caminho, corpo in falsa.pedidos if caminho == "/atravessar"]
    assert [t["origem"] for t in travessias] == [f"proposicao:{i}" for i in range(10)]
    assert all(t["proposito"] == "consultar" and t["detalhe"] for t in travessias)
    conteudo = cliente.pedidos[0]["messages"][0]["content"]
    assert conteudo.startswith(PERGUNTA["texto"])
    for i in range(10):
        assert f"## proposicao:{i} — EMP {i}" in conteudo
    assert '"autoria"' in conteudo
    # A ficha: as relações que a entidade tem, e só elas.
    assert 'Ficha: {"sigla": {"t": "texto", "v": "EMP 7"}}' in conteudo


def test_spec59_c7_conjunto_sentido_e_uma_coluna_por_base(tmp_path):
    assert avaliar.CONJUNTOS["sentido"] == "perguntas_por_sentido.json"
    bases = avaliar.montar_bases("rag,ecossistema,sqlite", "127.0.0.1:1", sentido=True)
    assert set(bases) == {"rag", "ecossistema+semelhantes", "sqlite"}
    p = [{"id": "s01", "categoria": "autoria", "com_identificador": False, "texto": "?", "gabarito": {}}]
    es = [agente.Execucao(pergunta="s01", base=b, acerto=True,
                          chamadas=[{"ferramenta": "semelhantes", "entrada": {"texto": f"texto de {b}"}}])
          for b in ("rag", "ecossistema", "ecossistema+semelhantes", "sqlite")]
    es[1].chamadas = []
    texto = avaliar.relatorio(es, p, "r", arquivo="perguntas_por_sentido.json")
    assert "| Pergunta | Categoria | Id. | ecossistema | ecossistema+semelhantes | rag | sqlite |" in texto
    assert "perguntas_por_sentido.json" in texto
    # C10: pergunta a pergunta, com que texto `semelhantes` foi chamada.
    assert "“texto de rag”" in texto and "“texto de ecossistema+semelhantes”" in texto


def test_spec59_sistema_da_base_com_semelhantes_e_o_do_ecossistema():
    assert agente.texto_de_sistema("ecossistema+semelhantes", False) == agente.texto_de_sistema("ecossistema", False)
    assert agente.RAG in agente.texto_de_sistema("rag", False)


def test_spec59_c8_relatorio_junta_as_bases_gravadas_na_rodada(tmp_path):
    for base in ("rag", "ecossistema+semelhantes"):
        agente.gravar(agente.Execucao(pergunta="s01", base=base, acerto=True), tmp_path)
    agente.gravar(agente.Execucao(pergunta="p01", base="rag"), tmp_path)
    es = avaliar.gravadas(tmp_path, [{"id": "s01"}])
    assert sorted(e.base for e in es) == ["ecossistema+semelhantes", "rag"]
