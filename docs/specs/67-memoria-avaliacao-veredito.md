# 67-memoria-avaliacao — veredito

Base: a spec e o diff `e34619c..HEAD` (commit fca68e7). Os testes de `tests/test_memoria_avaliacao.py` não foram
executados neste veredito (a execução foi negada pelo ambiente); o julgamento vem da leitura do diff.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — não verificável
- **C9** — não verificável
- **C10** — não verificável

## Por quê

**C1.** O diff traz 42 páginas em `exemplos/memoria/corpus/paginas/` (9 armadilhas, 11 decisões, 7 notas,
8 procedimentos, 7 regras) e 10 sessões em `corpus/sessoes/`. O projeto é inventado: a cooperativa Vale do Socorro e o
sistema Vindima, com `cwd` `/trabalho/vindima` e remoto `example.invalid`. No corpus não aparece nome de usuário, nome
do repositório, caminho de máquina, e-mail nem URL. O teste `test_c1_corpus_sem_dado_de_trabalho_real` cobre esses
itens, e um grep no diff também não achou nada.

**C2.** `perguntas.json` traz 25 perguntas (m01 a m25), cada uma com `pagina` e `gabarito` (`valores` ou `trechos`).
Os fatos perguntados são inventados: a porta 6543, `balanca.pesagem.v2`, `TAB-ISA`, `socorro-app-02` e outros. Os
testes conferem que o gabarito está no corpo da página indicada (`test_c2_vinte_perguntas...`) e que não aparece no
texto da pergunta (`test_c2_gabarito_nao_aparece_na_pergunta`).

**C3.** Fiz a conta à mão com a regra de `palavras_significativas` (sem acento, sem palavras vazias, radical de
5 letras), comparando com os títulos que estão no diff. Já entre m02 e m09, m12 a m15, m17 e m18 há 14 perguntas sem
nenhuma palavra do título, acima das 13 que fazem metade de 25. Usam palavra do título, por exemplo, m01 ("Vindima"),
m10 ("publicar"), m11 ("arredondamento", "cálculo", "pagamento") e m16 ("certificado", "vence"). A checagem está em
`sem_palavras_do_titulo` e no teste `test_c3_metade_das_perguntas_sem_palavra_do_titulo`.

**C4.** `exigir_temporario` recusa o `~/.memoria` e qualquer caminho dentro dele, e `preparar_diretorio` passa por ela.
`main` usa por padrão uma pasta nova de `tempfile.mkdtemp`, valida também o `--memoria-dir` e sai com erro se ele for
recusado. A carga segue o contrato: as páginas entram por `memoria_escrever_pagina`, num cliente MCP em stdio, e as
sessões pelos eventos gravados passados a `memoria hook`, com `MEMORIA_DIR` apontando para a pasta temporária.

**C5.** `comando_claude` monta `claude -p <pergunta>` com `--mcp-config` e `--strict-mcp-config`. Na base
`sem-memoria` a configuração é `{"mcpServers": {}}`. Na base `memoria` ela tem o servidor `memoria` e acrescenta
`--allowedTools mcp__memoria`. Cada pergunta roda em processo novo, com `MEMORIA_DESLIGADA=1`, e `WebSearch` e
`WebFetch` ficam proibidos nas duas bases.

**C6.** `tem_sentido` descobre pelo `memoria_semelhantes` se o binário tem a feature. Quando tem, `montar_bases` carrega
um segundo diretório, copia o modelo para ele, reinicia o servidor e espera o índice responder antes de acrescentar a
base `memoria+sentido`. Sem a feature, essa base fica de fora e o roteiro avisa.

**C7.** `corrigir` só compara texto. Com `valores`, procura um deles como palavra inteira na última linha
`RESPOSTA:`. Com `trechos`, exige todos no texto da resposta. A comparação ignora maiúsculas e acentos. Nenhum modelo
julga, e `test_c7_*` cobre casos positivos e negativos.

**C8.** O gerador cumpre o critério. `relatorio()` traz uma tabela por base (acertos, média de chamadas, tokens de
entrada e de saída, tempo, custo) e uma tabela por pergunta, com acerto, chamadas, tokens e custo em cada célula. Na
rodada real, `main` grava o relatório em `docs/medicoes/<data>-memoria.md`. O critério, porém, fala do relatório nesse
caminho, e o diff não traz nenhum arquivo em `docs/medicoes/`, porque a rodada real não aconteceu (o commit diz "sem a
rodada real"). O formato só está provado pelo teste `test_c8_relatorio_por_base_e_por_pergunta`.

**C9.** Nenhuma rodada real foi feita, então não há medição. O `ExecutorSimulado` responde pelo próprio gabarito e não
diz nada sobre o desempenho da base com a memória.

**C10.** Pelo mesmo motivo de C9: sem rodada real não há como saber quanto a base sem a memória acerta. O "NÃO SEI" do
simulado foi programado no roteiro e não é medição.

## Execução como prova (ROTEIRO, decisão 5)

Rodada real autorizada pelo humano em 2026-12-14: `avaliar.py --autorizada --rodada 2026-12-14 --paralelo 2`, com o
binário compilado com `sentido`, o modelo `sonnet` e as 25 perguntas. Antes dela, uma rodada de teste com `m01` só
conferiu as flags do `claude`.

- **C8** — atendido. O relatório está em `docs/medicoes/2026-12-14-memoria.md`, com acerto, chamadas de ferramenta,
  tokens e custo por base e por pergunta.
- **C9** — atendido. A base `memoria` acertou 24/25 (96%), e a `memoria+sentido` 25/25 (100%). O único erro, `m22` na
  base só por palavra, respondeu "NÃO SEI" depois de 5 chamadas.
- **C10** — atendido. A base `sem-memoria` acertou 0/25 (0%) e respondeu "NÃO SEI" a todas.
- Custo da rodada: US$ 1,67 (sem memória), US$ 1,65 (memória) e US$ 1,61 (memória com sentido), cerca de US$ 4,93 ao
  todo, mais US$ 0,32 da pergunta de teste.
