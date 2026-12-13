# 59-avaliar-pelo-sentido

## Intenção
Medir, nos dados da Câmara, o que achar pelo sentido muda para quem pergunta sem saber os nomes: as mesmas perguntas
respondidas por um RAG comum, pelo agente com as ferramentas de hoje, pelo agente com `semelhantes` e pelo SQLite, com
correção automática.

## Depende de
58-achar-pelo-sentido

## Critérios
- [ ] **C1** `[avaliacao]` — `exemplos/camara/perguntas.py` grava `exemplos/camara/perguntas_por_sentido.json` com
  pelo menos 12 perguntas, cada uma com o gabarito calculado no SQLite.
- [ ] **C2** `[avaliacao]` — Nenhuma pergunta por sentido traz o identificador, o nome ou a sigla de uma entidade do
  gabarito, nem a da proposição ou votação de que ela trata.
- [ ] **C3** `[avaliacao]` — Cada pergunta por sentido traz `alvo`: a entidade que só se acha pelo sentido. A consulta
  do gabarito chega ao alvo por um trecho literal do texto dele, e esse trecho não aparece na pergunta.
- [ ] **C4** `[agente]` — Com `--sentido`, a base `ecossistema` passa a ter a ferramenta `semelhantes`, que chama
  `GET /semelhantes` com o propósito do agente.
- [ ] **C5** `[agente]` — A base `rag` responde com uma chamada só ao modelo, em que a única ferramenta é `responder`.
- [ ] **C6** `[agente]` — O contexto da base `rag` é montado com as 10 primeiras entidades de `/semelhantes` para o
  texto da pergunta, cada uma com a ficha e as ligações dela.
- [ ] **C7** `[avaliacao]` — `avaliar.py --conjunto sentido` roda as perguntas por sentido, e o relatório põe cada base
  numa coluna.
- [ ] **C8** `[medicao]` — `docs/medicoes/2026-12-13-sentido.md` traz as perguntas por sentido respondidas por `rag`,
  `ecossistema`, `ecossistema` com `semelhantes` e `sqlite`.
- [ ] **C9** `[medicao]` — A mesma medição traz as 25 perguntas da spec 47 respondidas por `rag` e por `ecossistema`
  com `semelhantes`.
- [ ] **C10** `[medicao]` — A medição diz, pergunta a pergunta, se `semelhantes` foi chamada e com que texto.

## Contrato técnico
- **A correção não muda**: `agente.corrigir`, sem outro modelo julgando.
- **As perguntas por sentido ficam num arquivo próprio**, com ids `s01` em diante, para que `perguntas.json` e as
  rodadas anteriores continuem comparáveis.
- **O alvo é achado pelo texto dele, não pelo nome**: ementa de proposição ou descrição de votação. A pergunta descreve
  o assunto com outras palavras; o gabarito pode pedir um passo a mais (quem é o autor, quantos votaram Sim).
- **O alvo é a única proposição do seu tipo com aquela ementa**: emendas de plenário costumam repetir a ementa do
  projeto, e aí a pergunta não acha uma só. O gerador recusa esse alvo.
- **A base `rag` é o RAG comum feito com as mesmas peças**: os mesmos vetores de `/semelhantes`, os 10 primeiros, sem
  filtro de espécie, e os documentos montados pela porta. O modelo, o esforço e a ferramenta `responder` são os do
  agente.
- **As bases de agente rodam com o manual**, como na spec 47, e o modelo é o mesmo das rodadas anteriores
  (`agente.MODELO`).

## Fora de escopo
- Mudar as ferramentas que já existem, ou o manual do agente.
- Um RAG com pedaços de texto de tamanho fixo sobre um despejo da base: com o modelo na CPU, vetorizar os 420 mil
  acontecimentos levaria horas. O documento do RAG é a entidade.
- Julgar a resposta por outro modelo.

## Plano
1. `exemplos/camara/perguntas.py`: as perguntas por sentido, o `alvo` e o arquivo próprio (C1 a C3). Testes em
   `tests/test_camara.py`.
2. `exemplos/camara/ferramentas.py`: a ferramenta `semelhantes`, e os documentos do RAG (C4, C6).
3. `exemplos/camara/agente.py`: a base `rag`, com uma chamada só (C5). Testes em `tests/test_agente_camara.py`, sem
   chamar o modelo.
4. `exemplos/camara/avaliar.py`: `--conjunto` e `--sentido` (C7).
5. Execução contra a porta da Câmara com os vetores, e a medição (C8 a C10).

## Perguntas em aberto
