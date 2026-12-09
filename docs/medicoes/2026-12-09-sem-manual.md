# O agente nos dados da Câmara — 2026-12-09

Gerado por `exemplos/camara/avaliar.py` (spec 43), rodada `2026-12-09-sem-manual`. Modelo `claude-sonnet-5-5`, esforço `medium`, até 25 chamadas de ferramenta por pergunta, resultados cortados em 20000 caracteres. 25 perguntas com gabarito calculado no SQLite (`exemplos/camara/perguntas.json`); a correção compara entidades e valor, sem outro modelo julgando. As transcrições ficam em `dados/camara/rodadas/`.

**Sem manual** (spec 52): os agentes não recebem o texto escrito à mão sobre os dados. O do ecossistema aprende pela ferramenta `dominio`; o do SQLite, pelo `esquema`.

| Base | Acertos | Chamadas (média) | Tokens de entrada | Tokens de saída | Tempo (média) | Custo estimado |
|---|---|---|---|---|---|---|
| ecossistema | 25/25 | 2.8 | 628,781 | 10,237 | 5.6 s | US$ 0.73 |
| ecossistema (2026-12-08-5b) | 25/25 | 1.7 | 397,639 | 8,901 | 4.8 s | US$ 0.56 |
| sqlite | 24/25 | 2.3 | 158,503 | 7,348 | 4.5 s | US$ 0.26 |

## Por categoria e por identificador

| Recorte | ecossistema | ecossistema (2026-12-08-5b) | sqlite |
|---|---|---|---|
| agregacao | 2/2 | 2/2 | 2/2 |
| autoria | 2/2 | 2/2 | 2/2 |
| contagem | 1/1 | 1/1 | 1/1 |
| despesa | 2/2 | 2/2 | 2/2 |
| entre_fontes | 3/3 | 3/3 | 2/3 |
| fornecedor | 2/2 | 2/2 | 2/2 |
| historico | 2/2 | 2/2 | 2/2 |
| historico_mundo | 2/2 | 2/2 | 2/2 |
| ligacao | 3/3 | 3/3 | 3/3 |
| orientacao | 2/2 | 2/2 | 2/2 |
| pontual | 3/3 | 3/3 | 3/3 |
| votacao | 1/1 | 1/1 | 1/1 |
| **com identificador** | 13/13 | 13/13 | 12/13 |
| **só com nomes** | 12/12 | 12/12 | 12/12 |

## Pergunta a pergunta

| Pergunta | Categoria | Id. | ecossistema | ecossistema (2026-12-08-5b) | sqlite |
|---|---|---|---|---|---|
| p01 | pontual | sim | ✅ 1 ch., 11 s | ✅ 1 ch., 5 s | ✅ 3 ch., 4 s |
| p02 | pontual | não | ✅ 2 ch., 13 s | ✅ 2 ch., 6 s | ✅ 2 ch., 4 s |
| p03 | pontual | sim | ✅ 2 ch., 9 s | ✅ 1 ch., 3 s | ✅ 2 ch., 3 s |
| p04 | despesa | sim | ✅ 2 ch., 6 s | ✅ 1 ch., 3 s | ✅ 2 ch., 5 s |
| p05 | despesa | não | ✅ 3 ch., 3 s | ✅ 2 ch., 4 s | ✅ 2 ch., 4 s |
| p06 | historico | sim | ✅ 3 ch., 4 s | ✅ 2 ch., 11 s | ✅ 2 ch., 6 s |
| p07 | historico | não | ✅ 2 ch., 4 s | ✅ 1 ch., 4 s | ✅ 3 ch., 6 s |
| p08 | ligacao | sim | ✅ 1 ch., 2 s | ✅ 1 ch., 7 s | ✅ 2 ch., 4 s |
| p09 | ligacao | não | ✅ 5 ch., 7 s | ✅ 3 ch., 6 s | ✅ 2 ch., 3 s |
| p10 | ligacao | sim | ✅ 2 ch., 4 s | ✅ 2 ch., 5 s | ✅ 3 ch., 4 s |
| p11 | orientacao | sim | ✅ 2 ch., 3 s | ✅ 1 ch., 2 s | ✅ 2 ch., 3 s |
| p12 | orientacao | não | ✅ 8 ch., 15 s | ✅ 3 ch., 8 s | ✅ 4 ch., 7 s |
| p13 | autoria | sim | ✅ 3 ch., 10 s | ✅ 2 ch., 8 s | ✅ 3 ch., 10 s |
| p14 | autoria | não | ✅ 3 ch., 4 s | ✅ 2 ch., 4 s | ✅ 2 ch., 3 s |
| p15 | agregacao | não | ✅ 2 ch., 3 s | ✅ 1 ch., 3 s | ✅ 2 ch., 5 s |
| p16 | agregacao | não | ✅ 3 ch., 4 s | ✅ 2 ch., 4 s | ✅ 2 ch., 9 s |
| p17 | fornecedor | sim | ✅ 2 ch., 3 s | ✅ 1 ch., 4 s | ✅ 2 ch., 4 s |
| p18 | fornecedor | não | ✅ 3 ch., 4 s | ✅ 2 ch., 4 s | ✅ 2 ch., 3 s |
| p19 | votacao | não | ✅ 5 ch., 6 s | ✅ 2 ch., 5 s | ✅ 4 ch., 4 s |
| p20 | contagem | sim | ✅ 2 ch., 3 s | ✅ 1 ch., 3 s | ✅ 2 ch., 6 s |
| p21 | historico_mundo | sim | ✅ 3 ch., 4 s | ✅ 2 ch., 3 s | ✅ 2 ch., 3 s |
| p22 | entre_fontes | não | ✅ 3 ch., 4 s | ✅ 2 ch., 4 s | ✅ 2 ch., 4 s |
| p23 | entre_fontes | não | ✅ 4 ch., 5 s | ✅ 3 ch., 5 s | ✅ 2 ch., 3 s |
| p24 | entre_fontes | sim | ✅ 2 ch., 7 s | ✅ 1 ch., 7 s | ❌ 2 ch., 3 s |
| p25 | historico_mundo | sim | ✅ 2 ch., 2 s | ✅ 1 ch., 3 s | ✅ 2 ch., 4 s |

## O que a rodada mostra

A rodada tira dos dois agentes o texto escrito à mão sobre os dados da Câmara. O agente do ecossistema aprende pelo
domínio (`GET /dominio`), e o do SQLite pelo esquema. A coluna `ecossistema (2026-12-08-5b)` é a rodada com manual,
com as mesmas 25 perguntas.

- **Acertos:** o ecossistema fez 25/25 e o SQLite 24/25.
- **O erro do SQLite é o que o significado previne.**
  - A p24 pergunta de quantos fornecedores Salles declarou despesas da cota de 2024. Ela não traz a dica "qualquer
    que seja a data do documento", que outras três perguntas trazem.
  - O SQLite filtrou `data like '2024%'` e contou 71. O esquema diz que a coluna se chama `data`, mas não diz que é a
    data do documento fiscal, nem que um documento de 2023 reembolsado em 2024 é despesa da cota de 2024.
  - O ecossistema contou 72. O domínio diz, no dado `data` de `despesa_declarada`, que ela "não decide o ano da cota".
- **Custo:** o ecossistema subiu de US$ 0,56 para 0,73, porque chamou `dominio` em 22 das 25 perguntas e a resposta
  tem 8 mil caracteres. O SQLite caiu de 0,33 para 0,26: o esquema é curto e o manual saiu.
- **Limite da prova:** é um caso só. As perguntas foram mantidas como eram, e muitas ainda trazem no próprio texto o
  significado que o manual dava ("pelo partido no dia do voto", "qualquer que seja a data do documento"). Com essas
  dicas, o SQLite não precisa do manual. A spec 53 mede as perguntas sem dica, e as regras e a procedência.
