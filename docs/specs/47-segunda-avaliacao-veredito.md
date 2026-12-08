# Veredito — 47-segunda-avaliacao

Fonte: `docs/specs/47-segunda-avaliacao.md` e `git diff ec3086b..fb879a5 -- .`. Nada além disso foi lido, e os testes não foram executados.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido

## Por quê

**C1.** No diff, `perguntas.json` só ganha entradas depois do último elemento (`p21` a `p25`). Nenhuma linha de `p01` a `p20` muda, então texto e gabarito continuam iguais. Em `perguntas.py`, as cinco tuplas novas vêm depois de `p20`. O teste `test_spec47_c1_c2_cinco_novas_e_as_vinte_de_antes_iguais` confere os ids `p01`–`p25` e compara `p[:20]` com o `perguntas.json` de `a6da27f`.

**C2.** As cinco novas batem com o que o critério pede:
- `p21`: o partido em 1º/07/2024, pela tabela `filiacoes` com `data <=`.
- `p22`: junta o cadastro (`deputados.partido_atual`) com o legislativo (`votos`).
- `p23`: junta despesas com o cadastro (`despesas` → `fornecedores` → `deputados.partido_atual`).
- `p24`: `COUNT(DISTINCT fornecedor_id)` sobre as despesas de um deputado.
- `p25`: o partido no dia do voto, por `votos.partido`.

Cada uma traz SQL e gabarito. Duas ressalvas, nenhuma das quais contradiz o texto do critério:
- `p24` conta os fornecedores distintos, o que equivale a agrupar as despesas por fornecedor. O SQL não tem um `GROUP BY fornecedor`, e a pergunta usa uma tabela só (`despesas`).
- `p22` e `p24` dizem "em 2024" no texto, mas o SQL não filtra por ano. O critério de `p20`, da spec 43, faz o mesmo.

**C3.** `avaliar.py` ganha `--anterior` e a função `anteriores()`. Ela lê `dados/camara/rodadas/<rodada>/ecossistema-<id>.json` e devolve as execuções com a base `ecossistema (<rodada>)`, que entram em `relatorio()` junto com as da rodada. Assim elas aparecem na tabela de totais e na de pergunta a pergunta. O `if not es: continue` evita uma base vazia. O teste `test_spec47_c3_rodada_anterior_entra_como_coluna` confere a linha de total `| ecossistema (velha) | 0/1 |` e o "—" de uma pergunta sem execução anterior, como pede o contrato técnico.

**C4.** O arquivo `docs/medicoes/2026-12-08-agente-2.md` existe. Ele traz as 25 perguntas nas bases `ecossistema` e `sqlite` (25/25 em cada) e a coluna `ecossistema (2026-12-08-2)`, que fica com "—" de `p21` a `p25`. Os recortes batem entre si: 13 perguntas com identificador e 12 só com nomes. A seção "O que mudou e o que ainda pesa" compara as duas rodadas e descreve três padrões de custo que ainda sobram. Como nenhuma resposta saiu errada, "o que ainda falha" aparece como excesso de chamadas, não como erro. Fica sem verificação, porque ficou fora do que foi lido: se os números e os padrões descritos vêm de fato das transcrições em `dados/camara/rodadas/`. Um detalhe: a rodada nova se chama `2026-12-08-3`, e o critério não fixa esse nome.

**C5.** O diff não toca `exemplos/camara/agente.py` nem `ferramentas.py`. Modelo, esforço, limite de chamadas, corte e texto de sistema do SQLite continuam, portanto, os de `ec3086b`. O teste `test_spec47_c5_...` fixa os valores `claude-sonnet-5-5`, `medium`, 25 e 20.000. Ele também confere que `BASES["sqlite"]` está contido no `agente.py` de `a6da27f`, mas por inclusão de substring, não por igualdade. O cabeçalho da medição repete os mesmos valores.

## Execução como prova (ROTEIRO, decisão 5)

- `uv run --group agente pytest`: 109 passaram, inclusive os testes da spec 47 (C1, C2, C3 e C5).
- C4, rodado: `avaliar.py --rodada 2026-12-08-3 --anterior 2026-12-08-2` executou as 50 execuções (25 perguntas × 2
  bases) contra o nó release com a carga completa e escreveu `docs/medicoes/2026-12-08-agente-2.md`. Os números e os
  padrões do texto vêm das transcrições em `dados/camara/rodadas/2026-12-08-3/` (chamadas de p09, p12, p13 e p22
  conferidas uma a uma).
- O texto das ressalvas foi mantido: "em 2024" em p22 e p24 vale para todos os dados carregados, que são só de 2024.
