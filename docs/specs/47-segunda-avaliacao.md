# 47-segunda-avaliacao

## Intenção
A avaliação da spec 43 roda de novo, com o ecossistema das specs 44 a 46, e ganha perguntas que cruzam fontes e o
tempo do mundo, para que a comparação com o SQLite meça as duas direções.

## Depende de
46-agregar-pela-porta

## Critérios
- [ ] **C1** `[agente]` — `exemplos/camara/perguntas.json` traz 25 perguntas: as 20 da spec 43, com texto e gabarito
  iguais, e 5 novas (`p21` a `p25`).
- [ ] **C2** `[agente]` — Das 5 novas, uma pergunta o partido numa data do mundo, três cruzam fontes (cadastro com
  legislativo, despesas com cadastro, despesas agrupadas por fornecedor) e uma pergunta o partido de um deputado no
  dia de um voto; cada uma tem o gabarito calculado por SQL no SQLite.
- [ ] **C3** `[agente]` — `avaliar.py --anterior <rodada>` põe no relatório, ao lado das bases da rodada, as execuções
  do ecossistema da rodada anterior, pergunta a pergunta e no total.
- [ ] **C4** `[medicao]` — `docs/medicoes/2026-12-08-agente-2.md` traz a rodada nova (25 perguntas × 2 bases) com a
  coluna da rodada `2026-12-08-2`, e um parágrafo sobre o que mudou e o que ainda falha, tirado das transcrições.
- [ ] **C5** `[agente]` — O modelo, o esforço, o limite de chamadas, o corte de 20.000 caracteres e o texto de sistema
  do SQLite são os da spec 43.

## Contrato técnico
- As perguntas novas seguem a forma de `PERGUNTAS` em `exemplos/camara/perguntas.py`; `com_identificador` continua
  sendo "o texto cita `deputado:` ou `votacao:`".
- A rodada anterior é lida de `dados/camara/rodadas/<rodada>/ecossistema-<id>.json`; pergunta sem execução anterior
  aparece com "—".

## Fora de escopo
- Mudar o ecossistema pelo que esta rodada mostrar: vira spec, se pedir.
- Repetições para variância: uma rodada por base.

## Plano
1. `exemplos/camara/perguntas.py`: `p21`–`p25` e `perguntas.json` regerado (C1, C2).
2. `exemplos/camara/avaliar.py`: `--anterior` (C3).
3. `tests/test_agente_camara.py`: C1, C2, C3, C5.
4. Rodar a avaliação e escrever `docs/medicoes/2026-12-08-agente-2.md` (C4).

## Perguntas em aberto
