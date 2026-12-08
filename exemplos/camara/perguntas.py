"""As perguntas da avaliação do agente e os seus gabaritos, calculados no SQLite (spec 43).

Uso: python exemplos/camara/perguntas.py   (grava exemplos/camara/perguntas.json)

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


def gabaritos(banco: sqlite3.Connection) -> list[dict]:
    saida = []
    for id_, categoria, com_id, texto, sql_entidades, sql_valor, forma in PERGUNTAS:
        gabarito: dict = {}
        if sql_entidades:
            gabarito["entidades"] = sorted({linha[0] for linha in banco.execute(sql_entidades)})
            assert gabarito["entidades"], f"{id_}: gabarito sem entidades"
        if sql_valor:
            linhas = banco.execute(sql_valor).fetchall()
            assert len(linhas) == 1 and linhas[0][0] is not None, f"{id_}: o valor precisa ser uma linha só"
            v = linhas[0][0]
            gabarito["valor"] = {forma: round(v, 2) if forma == "numero" else v}
        saida.append({"id": id_, "categoria": categoria, "com_identificador": com_id, "texto": texto,
                      "sql": {"entidades": sql_entidades, "valor": sql_valor}, "gabarito": gabarito})
    return saida


def main():
    banco = sqlite3.connect(RAIZ / "dados" / "camara" / "camara.sqlite")
    perguntas = gabaritos(banco)
    destino = Path(__file__).resolve().parent / "perguntas.json"
    destino.write_text(json.dumps(perguntas, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    for p in perguntas:
        g = p["gabarito"]
        print(p["id"], len(g.get("entidades", [])), "entidades", g.get("valor", ""))


if __name__ == "__main__":
    main()
