"""As perguntas da avaliação do agente e os seus gabaritos, calculados no SQLite (spec 43).

Uso: python exemplos/camara/perguntas.py
       (grava exemplos/camara/perguntas.json e exemplos/camara/perguntas_por_sentido.json, da spec 59)

Cada pergunta traz a consulta que dá o gabarito. Metade nomeia a entidade de partida pelo identificador
(`deputado:<id>`, `votacao:<id>`); a outra metade só por nomes, como uma pessoa perguntaria.

O gabarito tem `entidades` (conjunto de identificadores com prefixo; a ordem não conta) e/ou `valor`, com uma das
formas `{"numero": n}`, `{"data": "AAAA-MM-DD"}` ou `{"texto": t}`.
"""

import json
import sqlite3
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
PEC_31_PRIMEIRO_TURNO = "347421-200"
SALLES = "220633"

# (id, categoria, com_identificador, texto, sql_das_entidades, sql_do_valor, forma_do_valor)
PERGUNTAS = [
    ("p01", "pontual", True, "Qual é o partido atual do deputado deputado:220633?",
     f"SELECT 'partido:' || partido_atual FROM deputados WHERE id = '{SALLES}'", None, None),
    ("p02", "pontual", False, "Qual é o partido atual do deputado Pompeo de Mattos?",
     "SELECT 'partido:' || partido_atual FROM deputados WHERE nome = 'Pompeo de Mattos'", None, None),
    ("p03", "pontual", True, "Por qual UF foi eleito o deputado deputado:204379?",
     None, "SELECT uf FROM deputados WHERE id = '204379'", "texto"),
    ("p04", "despesa", True, "Qual o total, em reais, das despesas da cota parlamentar de deputado:220633 em 2024?"
     " Conte todas as despesas da planilha da cota de 2024, qualquer que seja a data do documento.",
     None, f"SELECT SUM(valor_centavos) / 100.0 FROM despesas WHERE deputado_id = '{SALLES}'", "numero"),
    ("p05", "despesa", False, "Quanto, em reais, o deputado Acácio Favacho gastou da cota parlamentar em 2024?"
     " Conte todas as despesas da planilha da cota de 2024, qualquer que seja a data do documento.",
     None, "SELECT SUM(x.valor_centavos) / 100.0 FROM despesas x JOIN deputados d ON d.id = x.deputado_id "
           "WHERE d.nome = 'Acácio Favacho'", "numero"),
    ("p06", "historico", True,
     "Em que partido o deputado deputado:220633 estava filiado antes de trocar de partido em 2024? Responda o partido "
     "anterior nas entidades e, no valor, a data em que ele passou ao partido atual.",
     f"SELECT 'partido:' || partido FROM filiacoes WHERE deputado_id = '{SALLES}' ORDER BY data LIMIT 1",
     f"SELECT substr(data, 1, 10) FROM filiacoes WHERE deputado_id = '{SALLES}' ORDER BY data DESC LIMIT 1", "data"),
    ("p07", "historico", False, "Quais deputados trocaram de partido durante 2024?",
     "SELECT 'deputado:' || deputado_id FROM filiacoes GROUP BY deputado_id HAVING COUNT(*) > 1", None, None),
    ("p08", "ligacao", True, f"Como o deputado deputado:220633 votou na votação votacao:{PEC_31_PRIMEIRO_TURNO}?",
     None, f"SELECT voto FROM votos WHERE deputado_id = '{SALLES}' AND votacao_id = '{PEC_31_PRIMEIRO_TURNO}'", "texto"),
    ("p09", "ligacao", False,
     "Quantos deputados votaram Não na votação, em primeiro turno, da Emenda Aglutinativa Substitutiva à PEC 31/2007, "
     "no plenário, em 19 de dezembro de 2024?",
     None, f"SELECT COUNT(*) FROM votos WHERE votacao_id = '{PEC_31_PRIMEIRO_TURNO}' AND voto = 'Não'", "numero"),
    ("p10", "ligacao", True,
     f"Quais deputados do PT (pelo partido no dia do voto) não votaram Sim na votação votacao:{PEC_31_PRIMEIRO_TURNO}?",
     f"SELECT 'deputado:' || deputado_id FROM votos WHERE votacao_id = '{PEC_31_PRIMEIRO_TURNO}' AND partido = 'PT' "
     "AND voto <> 'Sim'", None, None),
    ("p11", "orientacao", True, f"Qual foi a orientação da bancada do PL na votação votacao:{PEC_31_PRIMEIRO_TURNO}?",
     None, f"SELECT orientacao FROM orientacoes WHERE votacao_id = '{PEC_31_PRIMEIRO_TURNO}' AND bancada = 'PL'", "texto"),
    ("p12", "orientacao", False,
     "Na votação, em primeiro turno, da Emenda Aglutinativa Substitutiva à PEC 31/2007, no plenário, em 19 de dezembro "
     "de 2024, quais deputados do PL (pelo partido no dia do voto) votaram diferente da orientação da bancada do PL?",
     f"SELECT 'deputado:' || v.deputado_id FROM votos v JOIN orientacoes o ON o.votacao_id = v.votacao_id "
     f"AND o.bancada = 'PL' WHERE v.votacao_id = '{PEC_31_PRIMEIRO_TURNO}' AND v.partido = 'PL' "
     "AND v.voto <> o.orientacao", None, None),
    ("p13", "autoria", True,
     "Quais proposições de autoria do deputado deputado:220633 foram objeto de votação nominal em 2024?",
     f"SELECT DISTINCT 'proposicao:' || a.proposicao_id FROM autorias a WHERE a.deputado_id = '{SALLES}'", None, None),
    ("p14", "autoria", False, "Quem são os deputados autores da emenda de plenário EMP 747 ao PLP 68/2024?",
     "SELECT 'deputado:' || a.deputado_id FROM autorias a JOIN proposicoes p ON p.id = a.proposicao_id "
     "WHERE p.sigla = 'EMP 747 => PLP 68/2024'", None, None),
    ("p15", "agregacao", False, "Qual deputado teve o maior total de despesas da cota parlamentar em 2024?",
     "SELECT 'deputado:' || deputado_id FROM despesas GROUP BY deputado_id ORDER BY SUM(valor_centavos) DESC LIMIT 1",
     None, None),
    ("p16", "agregacao", False,
     "Qual o total, em reais, das despesas da cota parlamentar em 2024 dos deputados que estão hoje no NOVO?"
     " Conte todas as despesas da planilha da cota de 2024, qualquer que seja a data do documento.",
     None, "SELECT SUM(x.valor_centavos) / 100.0 FROM despesas x JOIN deputados d ON d.id = x.deputado_id "
           "WHERE d.partido_atual = 'NOVO'", "numero"),
    ("p17", "fornecedor", True, "Qual fornecedor recebeu o maior valor das despesas do deputado deputado:220633 em 2024?",
     f"SELECT 'fornecedor:' || fornecedor_id FROM despesas WHERE deputado_id = '{SALLES}' GROUP BY fornecedor_id "
     "ORDER BY SUM(valor_centavos) DESC LIMIT 1", None, None),
    ("p18", "fornecedor", False,
     "Quantos deputados diferentes tiveram despesas com o fornecedor MNR Serviços Especializados LTDA em 2024?",
     None, "SELECT COUNT(DISTINCT x.deputado_id) FROM despesas x JOIN fornecedores f ON f.id = x.fornecedor_id "
           "WHERE f.nome = 'MNR Serviços Especializados LTDA'", "numero"),
    ("p19", "votacao", False,
     "Em que data o plenário aprovou a Subemenda Substitutiva Global ao Projeto de Lei Complementar 68/2024?",
     None, "SELECT substr(data, 1, 10) FROM votacoes WHERE orgao = 'PLEN' AND descricao LIKE "
           "'Aprovada a Subemenda Substitutiva Global ao Projeto de Lei Complementar nº 68, de 2024%'", "data"),
    ("p20", "contagem", True, "Em quantas votações nominais de 2024 o deputado deputado:220633 votou?",
     None, f"SELECT COUNT(DISTINCT votacao_id) FROM votos WHERE deputado_id = '{SALLES}'", "numero"),
    # Spec 47: o tempo do mundo e o cruzamento de fontes.
    ("p21", "historico_mundo", True, "Em que partido estava o deputado deputado:220633 em 1º de julho de 2024?",
     f"SELECT 'partido:' || partido FROM filiacoes WHERE deputado_id = '{SALLES}' AND data <= '2024-07-01' "
     "ORDER BY data DESC LIMIT 1", None, None),
    ("p22", "entre_fontes", False,
     "Entre os deputados que estão hoje no NOVO, qual votou em mais votações nominais em 2024?",
     "SELECT 'deputado:' || d.id FROM deputados d JOIN votos v ON v.deputado_id = d.id WHERE d.partido_atual = 'NOVO' "
     "GROUP BY d.id ORDER BY COUNT(DISTINCT v.votacao_id) DESC LIMIT 1", None, None),
    ("p23", "entre_fontes", False,
     "Qual é o partido atual do deputado que mais gastou, em 2024, com o fornecedor MNR Serviços Especializados LTDA?",
     "SELECT 'partido:' || d.partido_atual FROM despesas x JOIN fornecedores f ON f.id = x.fornecedor_id "
     "JOIN deputados d ON d.id = x.deputado_id WHERE f.nome = 'MNR Serviços Especializados LTDA' "
     "GROUP BY d.id ORDER BY SUM(x.valor_centavos) DESC LIMIT 1", None, None),
    ("p24", "entre_fontes", True,
     "De quantos fornecedores diferentes o deputado deputado:220633 declarou despesas da cota parlamentar em 2024?",
     None, f"SELECT COUNT(DISTINCT fornecedor_id) FROM despesas WHERE deputado_id = '{SALLES}'", "numero"),
    ("p25", "historico_mundo", True,
     "Por qual partido o deputado deputado:220633 votou na votação votacao:2444417-7?",
     f"SELECT 'partido:' || partido FROM votos WHERE deputado_id = '{SALLES}' AND votacao_id = '2444417-7'", None, None),
]


# As perguntas por sentido (spec 59): cada uma descreve o assunto de uma proposição com outras palavras, sem o nome,
# a sigla nem o identificador dela. O alvo é achado no SQLite pela sigla e por um trecho literal da ementa, que a
# pergunta não traz; o gabarito parte dele.
# (id, categoria, texto, sigla do alvo, trecho da ementa, sql_das_entidades, sql_do_valor, forma_do_valor)
AUTORES = "SELECT 'deputado:' || deputado_id FROM autorias WHERE proposicao_id = '{alvo}'"
VOTOS = ("SELECT COUNT(*) FROM votos v JOIN objetos_votados o ON o.votacao_id = v.votacao_id "
         "WHERE o.proposicao_id = '{alvo}' AND v.voto = '{voto}'")
PERGUNTAS_POR_SENTIDO = [
    ("s01", "autoria",
     "Quais deputados assinaram a emenda de plenário que dá mais trinta dias para servidores dos antigos territórios "
     "federais escolherem passar aos quadros da União?",
     "EMP 5 => PL 1213/2024", "prazo de opção", AUTORES, None, None),
    ("s02", "autoria",
     "Quem é o autor da emenda à regulamentação da reforma tributária que torna os aplicativos e sites de vendas "
     "responsáveis pelos novos tributos sobre o consumo?",
     "EMP 748 => PLP 68/2024", "plataformas digitais", AUTORES, None, None),
    ("s03", "autoria",
     "Quem propôs a emenda que só deixa o novo imposto incidir numa etapa única sobre combustíveis gasosos depois que o "
     "imposto estadual sobre circulação de mercadorias deixar de existir?",
     "EMP 464 => PLP 68/2024", "tributação monofásica", AUTORES, None, None),
    ("s04", "votacao",
     "Em quantas votações nominais de 2024 foram objeto as emendas do Senado ao projeto sobre como deputados e "
     "senadores indicam e fazem executar verbas do orçamento federal?",
     "EMS 175/2024", "execução de emendas parlamentares", None,
     "SELECT COUNT(DISTINCT votacao_id) FROM objetos_votados WHERE proposicao_id = '{alvo}'", "numero"),
    ("s05", "votacao",
     "Quantos deputados votaram Sim no substitutivo do Senado ao projeto que mexe na lei que pune agentes públicos por "
     "desonestidade na gestão?",
     "EMS 1269/2022", "improbidade administrativa", None, VOTOS.replace("{voto}", "Sim"), "numero"),
    ("s06", "autoria",
     "Quem apresentou a emenda que suspende por um ano as multas de motoristas que não pagaram o pedágio cobrado sem "
     "cancela?",
     "EMP 1 => PL 7452/2010", "livre passagem", AUTORES, None, None),
    ("s07", "autoria",
     "Quem propôs, na regulamentação da reforma tributária, a emenda para aliviar os impostos sobre casas, "
     "apartamentos e terrenos?",
     "EMP 296 => PLP 68/2024", "carga tributária imobiliária", AUTORES, None, None),
    ("s08", "votacao",
     "Em quantas votações nominais de 2024 entrou o substitutivo do Senado ao projeto que redefine as regras da última "
     "etapa da educação básica?",
     "EMS 5230/2023", "ensino médio", None,
     "SELECT COUNT(DISTINCT votacao_id) FROM objetos_votados WHERE proposicao_id = '{alvo}'", "numero"),
    ("s09", "autoria",
     "Quais deputados propuseram incluir o campo e os pequenos produtores rurais entre as políticas que as emendas de "
     "bancada podem financiar?",
     "EMP 13 => PLP 175/2024", "agricultura familiar", AUTORES, None, None),
    ("s10", "votacao",
     "Em quantas votações nominais de 2024 foram objeto as emendas do Senado ao projeto que trata de guardar gás "
     "carbônico no subsolo e de combustíveis menos poluentes?",
     "EMS 528/2020", "estocagem geológica", None,
     "SELECT COUNT(DISTINCT votacao_id) FROM objetos_votados WHERE proposicao_id = '{alvo}'", "numero"),
    ("s11", "votacao",
     "Em que data a Câmara votou as emendas do Senado ao programa que financia a troca por fontes de energia mais "
     "limpas?",
     "EMS 327/2021", "Transição Energética", None,
     "SELECT substr(v.data, 1, 10) FROM votacoes v JOIN objetos_votados o ON o.votacao_id = v.id "
     "WHERE o.proposicao_id = '{alvo}'", "data"),
    ("s12", "votacao",
     "Quantos deputados votaram Sim na votação das emendas do Senado ao projeto que flexibiliza compras e obras "
     "públicas para socorrer regiões em situação de desastre?",
     "EMS 3117/2024", "medidas excepcionais para a aquisição", None, VOTOS.replace("{voto}", "Sim"), "numero"),
    ("s13", "votacao",
     "Quantos deputados votaram Não no projeto de lei de conversão que restringe o uso de créditos ganhos na Justiça "
     "contra a Receita para abater tributos?",
     "PLV 1/2024", "compensação tributária", None, VOTOS.replace("{voto}", "Não"), "numero"),
]


def alvo(banco: sqlite3.Connection, sigla: str, trecho: str) -> str:
    """O identificador da proposição de `sigla` cuja ementa tem `trecho`: uma e só uma, e a única do seu tipo com
    aquela ementa."""
    linhas = banco.execute("SELECT id, ementa FROM proposicoes WHERE sigla = ? AND ementa LIKE ?",
                           (sigla, f"%{trecho}%")).fetchall()
    assert len(linhas) == 1, f"{sigla} / {trecho}: {len(linhas)} proposições"
    id_, ementa = linhas[0]
    # A pergunta só descreve o assunto: se outra proposição do mesmo tipo tem a mesma ementa, ela não acha uma só.
    tipo = sigla.split()[0]
    iguais = banco.execute("SELECT COUNT(*) FROM proposicoes WHERE ementa = ? AND sigla LIKE ?",
                           (ementa, f"{tipo} %")).fetchone()[0]
    assert iguais == 1, f"{sigla}: {iguais} proposições {tipo} com a mesma ementa"
    return id_


def gabarito_de(banco: sqlite3.Connection, id_: str, sql_entidades, sql_valor, forma) -> dict:
    gabarito: dict = {}
    if sql_entidades:
        gabarito["entidades"] = sorted({linha[0] for linha in banco.execute(sql_entidades)})
        assert gabarito["entidades"], f"{id_}: gabarito sem entidades"
    if sql_valor:
        linhas = banco.execute(sql_valor).fetchall()
        assert len(linhas) == 1 and linhas[0][0] is not None, f"{id_}: o valor precisa ser uma linha só"
        v = linhas[0][0]
        gabarito["valor"] = {forma: round(v, 2) if forma == "numero" else v}
    return gabarito


def gabaritos_por_sentido(banco: sqlite3.Connection) -> list[dict]:
    saida = []
    for id_, categoria, texto, sigla, trecho, sql_entidades, sql_valor, forma in PERGUNTAS_POR_SENTIDO:
        proposicao = alvo(banco, sigla, trecho)
        sql_entidades = sql_entidades and sql_entidades.replace("{alvo}", proposicao)
        sql_valor = sql_valor and sql_valor.replace("{alvo}", proposicao)
        saida.append({"id": id_, "categoria": categoria, "com_identificador": False, "texto": texto,
                      "alvo": {"entidade": f"proposicao:{proposicao}", "sigla": sigla, "trecho": trecho},
                      "sql": {"entidades": sql_entidades, "valor": sql_valor},
                      "gabarito": gabarito_de(banco, id_, sql_entidades, sql_valor, forma)})
    return saida


def gabaritos(banco: sqlite3.Connection) -> list[dict]:
    saida = []
    for id_, categoria, com_id, texto, sql_entidades, sql_valor, forma in PERGUNTAS:
        gabarito = gabarito_de(banco, id_, sql_entidades, sql_valor, forma)
        saida.append({"id": id_, "categoria": categoria, "com_identificador": com_id, "texto": texto,
                      "sql": {"entidades": sql_entidades, "valor": sql_valor}, "gabarito": gabarito})
    return saida


def main():
    banco = sqlite3.connect(RAIZ / "dados" / "camara" / "camara.sqlite")
    pasta = Path(__file__).resolve().parent
    perguntas = gabaritos(banco)
    (pasta / "perguntas.json").write_text(json.dumps(perguntas, ensure_ascii=False, indent=2) + "\n",
                                          encoding="utf-8", newline="\n")
    por_sentido = gabaritos_por_sentido(banco)
    (pasta / "perguntas_por_sentido.json").write_text(json.dumps(por_sentido, ensure_ascii=False, indent=2) + "\n",
                                                      encoding="utf-8", newline="\n")
    for p in perguntas + por_sentido:
        g = p["gabarito"]
        print(p["id"], len(g.get("entidades", [])), "entidades", g.get("valor", ""))


if __name__ == "__main__":
    main()
