# 35-leitores-acordados

## Intenção
O leitor de avisos da porta deixa de esperar a volta de 50 ms para ler uma escrita deste nó: o decisor o acorda
quando o lote é sincronizado. Um inscrito passa a receber o aviso em milissegundos. É o item 4 da
ARQUITETURA (seção 12); hoje o aviso leva 66 ms de mediana (`docs/medicoes/2026-12-06-final.md`).

## Depende de
34-replica-com-espera-longa

## Critérios
- [ ] **C1** `[performance]` — Um inscrito que espera avisos neste nó recebe o aviso de uma escrita deste nó com mediana abaixo de 20 ms, contada da resposta da escrita, em 20 escritas.
- [ ] **C2** `[performance]` — Logo depois de uma escrita deste nó, o atraso dos avisos em `/saude` chega a 0 em menos de 20 ms em ao menos 95 de 100 escritas, com mediana abaixo de 5 ms.
  - Emenda de 2026-12-08, aprovada pelo humano. O texto anterior pedia menos de 20 ms em cada escrita.
  - O que fica acima de 20 ms é a sincronização da caixa de avisos com o disco: nesta máquina, de 21 a 93 ms. Ela é a
    gravação durável do aviso, e a sonda da spec 50 a mostrou em cada pico.
- [ ] **C3** `[performance]` — Numa réplica, a entrada aplicada pelo fluxo também acorda os leitores: o inscrito na réplica recebe o aviso de uma escrita feita no decisor com mediana abaixo de 20 ms, em 20 escritas.
- [ ] **C4** `[confiabilidade]` — Sem escrita deste nó, os leitores continuam andando a cada 50 ms: os testes de `porta/tests/leitores_entre_nos.rs` passam.
- [ ] **C5** `[performance]` — Na medição desta máquina (`medicao_final`), o aviso pela porta tem mediana abaixo de 10 ms.
- [ ] **C6** `[performance]` — Em 5 rodadas de `medicao_final`, a mediana da vazão com uma réplica exigida fica acima de 11.000 escritas/s. Antes desta spec, as 5 rodadas do commit f4820c0 deram de 11.836 a 13.833.

## Contrato técnico
- **O decisor** manda `Leitura::Acordar` à thread dos leitores uma vez por volta em que sincronizou escritas ou
  aplicou fluxo, e nunca espera por ela (canal sem limite, envio sem bloqueio).
- **A thread dos leitores**, ao receber o `Acordar`, faz andar só o leitor de avisos, e só se há alguém inscrito.
  Vários `Acordar` na mesma volta contam como um só. A volta inteira (avisos e vizinhança) continua a cada 50 ms, também
  para as partições de outros nós.
- **Por que só os avisos:** cada volta de um leitor grava no disco antes de confirmar, com 2 a 3 syncs. Acordar a
  vizinhança e os avisos a cada lote, sem inscritos, derrubou a vazão com réplica de cerca de 13.000 para entre 1.500 e
  10.700 escritas/s nesta máquina. O disco fica disputado, e a renovação do arrendamento atrasa junto.

## Fora de escopo
- Acordar a vizinhança pela escrita. A travessia de volta continua com até 50 ms de atraso, porque o custo de cada volta
  é o disco, e a meta da seção 12 que pede milissegundos é a do aviso.
- Acordar os leitores de um nó com a escrita de outro nó: a malha continua lendo as partições de fora a cada 50 ms.
  Para isso, a malha teria de esperar pela rede sem travar a thread dos leitores.

## Plano
1. `porta/src/leitores.rs`: `Leitura::Acordar`, e a volta na hora.
2. `porta/src/decisor.rs` e `porta/src/lib.rs`: o canal dos leitores criado antes do decisor, e o `Acordar` depois de
   cada lote e de cada fluxo aplicado.
3. `porta/tests/leitores_acordados.rs`: C1–C3.
4. Medir com `medicao_final` e registrar na ARQUITETURA (seção 12, item 4).

## Perguntas em aberto
