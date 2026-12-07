# 36-inferencia-incremental

## Intenção
O inferidor deixa de regravar o estado inteiro a cada trecho: ele anexa a um diário só o que mudou, e o custo de uma
entidade nova passa a depender da mudança, não do tamanho do estado. É o item 5 da ARQUITETURA (seção 12); hoje uma
entidade nova leva 77 ms de mediana para virar entendimento com 100.000 já indexadas
(`docs/medicoes/2026-12-07-final.md`).

## Depende de
35-leitores-acordados

## Critérios
- [ ] **C1** `[performance]` — Na medição desta máquina (`medicao_final`), uma entidade nova vira entendimento, com 100.000 já indexadas, em mediana abaixo de 10 ms.
- [ ] **C2** `[performance]` — Com 100.000 entidades indexadas, tratar uma entidade nova não regrava `estado.json` e acrescenta ao diário menos de 4 KiB.
- [ ] **C3** `[dados]` — Reaberto depois de vários trechos, o inferidor tem os mesmos entendimentos e grupos (`mesma_que`) que tinha antes de fechar.
- [ ] **C4** `[dados]` — Um trecho cuja linha no diário ficou incompleta (gravação cortada) é descartado ao abrir; o trecho é entregue de novo, e o estado final é o mesmo de uma execução sem corte.
- [ ] **C5** `[dados]` — Quando o diário passa do limite, o estado é regravado inteiro e o diário recomeça vazio; reaberto depois disso, o inferidor tem o mesmo estado.
- [ ] **C6** `[dados]` — Se o processo para depois de regravar o estado e antes de esvaziar o diário, reabrir dá o mesmo estado: aplicar de novo as linhas do diário sobre o estado regravado não muda nada.
- [ ] **C7** `[compatibilidade]` — Um diretório gravado antes desta spec, só com `estado.json`, abre com o mesmo estado.
- [ ] **C8** `[dados]` — Os testes de `nucleo/tests/inferencia.rs` e `cofre/tests/cofre.rs` passam.

## Contrato técnico
- **O diário** é `inferencia/diario.jsonl`, com uma linha JSON por trecho processado. A linha traz o valor final de cada
  coisa que o trecho mudou:
  - os fatos de cada entidade mudada, ou `null` quando a entidade saiu;
  - cada entendimento mudado, inteiro;
  - os titulares esquecidos.
- **A ordem do trecho** não muda: primeiro as escritas, depois a linha anexada ao diário e sincronizada, e só então a
  posição confirmada.
- **Ao abrir**, o inferidor lê `estado.json` e aplica as linhas do diário em ordem. Uma última linha que não é JSON
  completo é cortada do arquivo.
- **A regravação** acontece quando o diário passa do tamanho do `estado.json` e de 1 MiB, ou quando alguém chama
  `Inferidor::regravar_estado`. O estado vai inteiro para `estado.json` (gravação atômica, como hoje) e, depois, o
  diário é esvaziado.

## Fora de escopo
- Tirar a varredura de todos os entendimentos em `reavaliar`, `descartar` e `entendimentos_de`. O custo dela cresce com
  o número de entendimentos, não de entidades, e a medição não mostra peso nela.
- A indexação inicial de 100.000 entidades, que é um trecho só.

## Plano
1. `nucleo/src/inferencia.rs`:
   - marcar o que cada trecho muda, nos pontos em que os fatos, os entendimentos e os esquecidos mudam;
   - anexar a linha ao diário;
   - aplicar o diário ao abrir;
   - a regravação.
2. `nucleo/tests/inferencia_incremental.rs`: C2–C7.
3. Medir com `medicao_final` e registrar na ARQUITETURA (seção 12, item 5).

## Perguntas em aberto
