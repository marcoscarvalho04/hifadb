# 34-replica-com-espera-longa

## Intenção
A escrita com réplica exigida deixa de esperar a volta seguinte da réplica, que hoje pergunta pelo fluxo de 10 em
10 ms. O pedido de fluxo da réplica passa a ficar aberto até haver entrada nova, e ela puxa cada partição por conta
própria. É o item 3 da ARQUITETURA (seção 12): com a cópia exigida em outra VM, a escrita leva 13,7 ms, contra 2,1 ms
sem réplica (spec 33).

## Depende de
33-replica-entre-maquinas

## Critérios
- [ ] **C1** `[performance]` — Um pedido de fluxo com `esperar` sem entrada nova fica aberto, e volta com a primeira entrada aceita depois dele.
- [ ] **C2** `[confiabilidade]` — Sem entrada nova, o pedido com `esperar` volta vazio, com o total, quando o prazo pedido vence.
- [ ] **C3** `[confiabilidade]` — Um `esperar` acima de 5 s é limitado a 5 s.
- [ ] **C4** `[compatibilidade]` — Sem `esperar`, o pedido de fluxo responde na hora, como antes.
- [ ] **C5** `[confiabilidade]` — Parar o nó responde os pedidos de fluxo que estavam abertos.
- [ ] **C6** `[performance]` — Com réplica exigida, uma escrita numa partição sai aceita enquanto outra partição do mesmo decisor fica sem escrita nenhuma, sem esperar o prazo do pedido aberto da outra.
- [ ] **C7** `[dados]` — O decisor recusa aplicar entradas puxadas de outro decisor depois que este processo passou a decidir.
- [ ] **C8** `[dados]` — Os critérios da troca de decisor continuam valendo: `porta/tests/replica.rs` e `porta/tests/replica_entre_nos.rs` passam.
- [ ] **C9** `[performance]` — Numa medição desta máquina, a escrita com uma réplica exigida (`medicao_final`) tem mediana abaixo de 5 ms.
- [ ] **C10** `[performance]` — O arquivo da rodada na nuvem traz a mediana e o p99 da escrita mandada ao nó B, que exige a cópia na réplica de outra VM, ao lado dos 13,7 ms e 18,1 ms da spec 33.

## Contrato técnico
- **`GET /fluxo`** aceita `esperar` (ms, padrão 0, teto 5.000). O pedido que espera fica com o decisor, que o
  responde na mesma volta em que a partição passa de `desde`, no prazo, ou ao parar. A thread do decisor não dorme
  por ele.
- **A réplica** tem um puxador por partição, cada um numa thread, pedindo com `esperar=1000`. O `desde` de cada pedido
  continua contando como cópia (spec 23).
- **A troca** segue a regra de antes: a réplica só toma a época quando todos os puxadores estão em dia, isto é, quando
  o último pedido de cada um voltou vazio ou falhou. Ela olha a época a cada intervalo de renovação (spec 33).
- **Depois de tomar a época**, os puxadores param. Uma entrada que um deles ainda traga é recusada pelo decisor, porque
  o processo já decide (C7).

## Fora de escopo
- Empurrar o fluxo do decisor para a réplica: inverter quem chama mudaria quem guarda a posição (spec 23).
- Os leitores de outros nós (malha, spec 28) continuam sem `esperar`. Eles andam a cada 50 ms, e isso é da spec
  seguinte.

## Plano
1. `porta/src/decisor.rs`: `Ordem::Fluxo` com prazo; os pedidos que esperam; a resposta deles em
   `responder_esperas`; `Ordem::Replicar` recusada quando o processo decide.
2. `porta/src/lib.rs`: `esperar` em `/fluxo`; `replicar` com um puxador por partição e a troca só com todos em dia.
3. `porta/tests/fluxo_com_espera.rs`: C1–C7.
4. Medir com `medicao_final` nesta máquina e com `nuvem/rodar.py`, e registrar na ARQUITETURA (seção 12, item 3).

## Perguntas em aberto
