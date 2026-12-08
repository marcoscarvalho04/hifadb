# Veredito — 43-agente-na-camara

Base: `docs/specs/43-agente-na-camara.md` e o diff `fe1020c..ac6a22e`. Leitura do código, sem executar os testes.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — não verificável

## Por quê

**C1** — `exemplos/camara/perguntas.py` define as 20 perguntas com categoria, `com_identificador`, o SQL das entidades e
o do valor, e `gabaritos()` calcula o gabarito executando esse SQL no SQLite; `main()` grava `perguntas.json` com
`sql` e `gabarito` lado a lado. O `perguntas.json` do diff tem as 20 perguntas, com os mesmos textos e consultas do
script. Que os valores do gabarito saem do banco real só se confirmaria rodando o script.

**C2** — Dez perguntas trazem `deputado:<id>` ou `votacao:<id>` no texto (p01, p03, p04, p06, p08, p10, p11, p13, p17,
p20) e estão marcadas `com_identificador: true`. As outras dez usam só nomes ou nenhuma entidade de partida (p07 e p15
não nomeiam nenhuma entidade). O teste `test_c1_c2_...` confere a contagem e que a marca bate com o texto.

**C3** — `Ecossistema.definicoes` tem só `ler`, `por_que` e `atravessar`, e o laço acrescenta apenas `responder`.
Toda chamada à porta (`_pedir`) manda `Authorization: Bearer t-agente-camara`.

**C4** — `Sqlite.definicoes` tem só `esquema` e `consultar_sql`. A conexão abre com `file:...?mode=ro` (URI). Uma
escrita gera `sqlite3.Error`, que volta como `(texto, True)`. O teste `test_c4_sqlite_so_le` manda `DELETE`, espera o
erro "readonly" e confere que os bytes do arquivo não mudaram.

**C5** — O mesmo `agente.responder` serve às duas bases, com `MODELO = "claude-sonnet-5-5"`, `ESFORCO`, `max_tokens`,
`fallbacks`, o mesmo `DOMINIO` (que traz o domínio e os formatos dos identificadores) no início do `system`, o mesmo
`RESPONDER`, o mesmo `MAXIMO_DE_CHAMADAS` e o mesmo `LIMITE`. As bases só diferem no trecho `BASES[...]`, que descreve
as ferramentas próprias de cada uma. `test_c5_...` compara os pedidos das duas bases.

**C6** — `cortar()` deixa os primeiros 20.000 caracteres e acrescenta `[cortado: N caracteres de M ficaram de fora]`. Ele
é aplicado a todo resultado da porta e a `consultar_sql`. Ressalvas: `consultar_sql` lê no máximo 5.000 linhas
(`fetchmany(5_000)`) antes de cortar, então numa consulta maior que isso o aviso conta menos caracteres do que de fato
ficaram de fora; e a saída de `esquema` não passa por `cortar()`.

**C7** — Uma resposta da porta com status diferente de 200 vira `is_error: True`, e `sqlite3.Error` também. Nos dois
casos o laço segue para a próxima chamada ao modelo, como mostra `test_c7_...` com uma relação inexistente. Ressalva:
falhas de transporte (conexão recusada, timeout) e um corpo de erro que não seja JSON (`json.loads`) levantam exceção
dentro de `executar`, e essas exceções não são capturadas: nesse caso o laço para.

**C8** — O laço sai quando `responder` é chamado ou quando `len(chamadas) >= 25`. O limite é checado chamada a chamada,
inclusive dentro de um lote paralelo (`test_c8_limite_vale_dentro_de_um_lote_paralelo`). Sem `responder`,
`resposta` fica `None` e `corrigir` dá errado. O laço também termina, contando como errada, quando o modelo para por
outro motivo (`end_turn`, `max_tokens`) sem chamar ferramenta. Caso de borda: um `responder` no mesmo lote em que o
limite é atingido ainda é recebido e corrigido.

**C9** — `corrigir()` é uma função pura: compara as entidades como conjunto e o valor pela forma do gabarito (número
com tolerância de 0,005, data por substring, texto normalizado sem acento nem caixa). Não há outro modelo na
correção. Observação sobre o contrato técnico: o número é comparado só contra o gabarito em reais, e uma resposta em
centavos não é aceita como equivalente.

**C10** — `gravar()` escreve `<base>-<pergunta>.json` com `asdict(Execucao)`, que inclui `transcricao`, `chamadas`,
`tokens_de_entrada`, `tokens_de_saida` e `segundos`. `avaliar.py` grava cada execução em
`dados/camara/rodadas/<rodada>/`. `test_c10_...` confere o arquivo.

**C11** — `avaliar.py` roda as perguntas nas bases escolhidas, com `--base ambas|ecossistema|sqlite` e
`--perguntas p01,p02`.

**C12** — `docs/medicoes/2026-12-08-agente.md` traz, por base, os acertos, as chamadas médias, os tokens de entrada e
de saída, o tempo médio e o custo estimado. Traz também o acerto por categoria e por presença do identificador, além
da tabela pergunta a pergunta. Os números não foram conferidos contra as transcrições, que estão fora do diff.

**C13** — Os testes trocam a API por um cliente falso (`ClienteFalso`) e rodam uma pergunta de ponta a ponta nas
duas bases (`test_c13_ecossistema_de_ponta_a_ponta`, `test_c13_sqlite_de_ponta_a_ponta`). O "nó real carregado com o
recorte de `tests/dados/camara/`", porém, vem das fixtures `carga` e `porta` de `tests/test_camara.py` e de
`sqlite.montar`, que estão fora do diff. Não foi possível confirmar, só com o diff, que essas fixtures sobem um nó real
com esse recorte, nem que os testes passam.

## Observação sobre o contrato técnico (fora dos critérios)

O contrato pede "raciocínio adaptativo". A chamada a `messages.create` passa `output_config={"effort": "medium"}`, mas
não passa nenhum parâmetro `thinking`. Só com o diff não dá para saber se o raciocínio adaptativo fica ligado.

## Execução como prova (ROTEIRO, decisão 5)

- `uv run --group agente pytest tests/test_agente_camara.py`: 14 passaram. Os de ponta a ponta (C13) sobem um nó real
  da porta, carregam o recorte de `tests/dados/camara/` pela fixture `porta` de `tests/test_camara.py` e montam o SQLite
  do mesmo recorte; o cliente falso faz o agente chamar `ler` e `consultar_sql` e depois `responder`, e as duas
  execuções saem certas. A suíte Python inteira: 100 passaram.
- Depois deste veredito: uma falha de rede, de prazo ou um corpo que não é JSON vindo da porta voltam ao agente como
  erro (`test_c7_porta_fora_do_ar_volta_como_erro`). O contrato técnico foi emendado em dois pontos: dinheiro compara
  em reais, como as perguntas pedem, e o raciocínio adaptativo é o padrão do Sonnet 5.5 quando `thinking` não é enviado.
- A rodada real `2026-12-08-2`, com 40 execuções contra a carga completa da spec 42, está em
  [2026-12-08-agente.md](../medicoes/2026-12-08-agente.md): ecossistema 10/20, SQLite 20/20. Custo estimado das duas
  rodadas (a descartada e a que vale): cerca de US$ 5,80.
