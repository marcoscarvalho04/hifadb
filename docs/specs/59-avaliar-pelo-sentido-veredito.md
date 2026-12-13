# Veredito — 59-avaliar-pelo-sentido

Base: a spec e o diff `592c264..HEAD` limitado a `.`. Nada foi executado.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — não atendido
- **C9** — não atendido
- **C10** — não atendido

## Por quê

**C1.** `perguntas.py` passou a gravar `perguntas_por_sentido.json` (com `newline="\n"`) a partir de
`gabaritos_por_sentido`. O arquivo do diff tem 13 perguntas, de `s01` a `s13`. Cada gabarito é calculado no SQLite:
as entidades pela consulta de autorias, os valores por `COUNT`/`substr` sobre `votos`, `objetos_votados` e
`votacoes`. Há asserts para gabarito vazio e para valor que não seja de uma linha só. O teste
`test_spec59_c1_gabaritos_recalculados_no_sqlite_sao_os_gravados` confere o arquivo gravado contra o recálculo. Ele
pula quando o banco não está montado, e eu não o rodei.

**C2.** Nenhum dos 13 textos traz o identificador numérico da proposição (`proposicao:<id>`), a sigla com número
(`EMP 1`, `PL 81/2024`, `EMS 528/2020`, `PLV 1/2024` etc.) nem um id de votação. As perguntas falam do tipo por
extenso ("emenda de plenário", "emendas do Senado", "projeto de lei de conversão"), nunca da sigla com número. O
teste `test_spec59_c2_...` proíbe a entidade do alvo, o id dela, as duas partes da sigla (`EMP x` e `PL y`), as
entidades do gabarito e o nome dos deputados do gabarito. Essa última parte só roda com o banco montado. Pelos textos
do diff, nenhuma pergunta traz nome de pessoa.

**C3.** Cada item do JSON tem `alvo` com `entidade` (`proposicao:...`), `sigla` e `trecho`. A função `alvo()` acha a
proposição por `sigla = ? AND ementa LIKE %trecho%` e exige uma única linha. O gabarito parte do id que ela devolve.
Conferi os 13 trechos ("faixa de isenção", "plataformas digitais", "tributação monofásica", "estocagem geológica",
"Transição Energética", "compensação tributária" etc.): nenhum aparece literalmente na sua pergunta. O teste
`test_spec59_c3_...` verifica isso com o texto normalizado, sem acentos e em minúsculas.

**C4.** `Ecossistema(..., sentido=True)` acrescenta a definição `SEMELHANTES` às ferramentas. `executar("semelhantes")`
faz `GET /semelhantes` com `texto`, `proposito=PROPOSITO` e, quando vierem, `especie` e `maximo`. Em `avaliar.py`,
`--sentido` monta a base como `ecossistema+semelhantes`. O teste `test_spec59_c4_...` cobre a ausência sem a flag, a
presença com ela, o método, o caminho e o `proposito=consultar`.

**C5.** Em `agente.responder`, quando a base é `rag`, o contexto entra na primeira mensagem e o laço termina com
`break` depois da primeira resposta do modelo. A resposta é lida do bloco `responder`, se houver. `Rag.definicoes` é
`[]`. Os testes `test_spec59_c5_...` confirmam que há um único pedido ao modelo, que `tools == ["responder"]` e que não
há segunda chamada quando o modelo não usa `responder`.

**C6.** `Rag.documentos` pede `/semelhantes` com o texto da pergunta e `maximo=10`, sem `especie`. Para cada achado,
monta a ficha com um `/ler` por relação do `/dominio`, guardando só os valores não nulos, e as ligações com
`POST /atravessar` (1 salto, `detalhe`, até 20 acontecimentos). O teste `test_spec59_c6_...` confere as 10 origens, a
ficha e as ligações no conteúdo. Uma observação: cada documento é cortado em 3.000 caracteres
(`CARACTERES_POR_DOCUMENTO`), então parte das ligações pode ficar de fora do contexto. A spec não fixa tamanho.

**C7.** `--conjunto` aceita `nomes` e `sentido`, e `sentido` lê `perguntas_por_sentido.json`. O relatório põe uma
coluna por base (`bases = sorted({e.base ...})`) e cita o arquivo do conjunto. O teste `test_spec59_c7_...` confere o
cabeçalho com `ecossistema | ecossistema+semelhantes | rag | sqlite`.

**C8.** O diff não traz `docs/medicoes/2026-12-13-sentido.md`, nem outra medição. A rodada pedida (as perguntas por
sentido respondidas por `rag`, `ecossistema`, `ecossistema+semelhantes` e `sqlite`) não está no intervalo.

**C9.** Pelo mesmo motivo, não há medição com as 25 perguntas da spec 47 respondidas por `rag` e por
`ecossistema+semelhantes`.

**C10.** O relatório ganhou a seção "Os textos dados a `semelhantes`", que diz, pergunta a pergunta, "não chamou" ou o
texto usado. O teste dela passa no código, mas o critério pede isso na medição, e a medição não existe no diff.

## Execução como prova (ROTEIRO, decisão 5)

- **C1 a C3:** `python exemplos/camara/perguntas.py` regenera as 13 perguntas, e os testes `spec59` de
  `tests/test_camara.py` passam com o `camara.sqlite` montado (5 de 5, sem pular). Entre eles:
  - o gabarito recalculado é o gravado;
  - nenhuma pergunta traz o nome de um deputado do gabarito;
  - o alvo é o único do seu tipo com aquela ementa.
- **Defeito achado na execução:** na primeira rodada, s01, s04, s05 e s08 tinham alvos cuja ementa se repetia em 5,
  11, 3 e 12 emendas do mesmo tipo, e as quatro bases erraram s01, s04 e s08. O gerador agora recusa esse alvo; as
  quatro perguntas foram trocadas e rodaram de novo nas quatro bases.
- **C4 a C7:** os testes `spec59` de `tests/test_agente_camara.py` passam (7 de 7), com um cliente e uma porta falsos.
- **C8:** `docs/medicoes/2026-12-13-sentido.md`, rodada `sentido-20261213`:
  - ecossistema 13/13 (5,2 chamadas, US$ 0,73);
  - ecossistema+semelhantes 13/13 (3,5 chamadas, US$ 0,50);
  - rag 7/13 (US$ 0,58);
  - sqlite 12/13 (US$ 0,34).
- **C9:** a mesma medição, rodada `nomes-20261213`: ecossistema+semelhantes 25/25 (1,6 chamadas, US$ 0,58) e rag 5/25
  (US$ 1,08).
- **C10:** as seções "Os textos dados a `semelhantes`" das duas rodadas, pergunta a pergunta. No conjunto por sentido,
  o agente com `semelhantes` a chamou em todas as 13 perguntas.
- **Custo total das rodadas:** cerca de US$ 4.
