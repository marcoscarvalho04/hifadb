# 35-leitores-acordados

## Intenção
Os leitores da porta (vizinhança e avisos) deixam de esperar a volta de 50 ms para ler uma escrita deste nó: o decisor
os acorda quando o lote é sincronizado. Um inscrito passa a receber o aviso em milissegundos. É o item 4 da
ARQUITETURA (seção 12); hoje o aviso leva 66 ms de mediana (`docs/medicoes/2026-12-06-final.md`).

## Depende de
34-replica-com-espera-longa

## Critérios
- [ ] **C1** `[performance]` — Um inscrito que espera avisos neste nó recebe o aviso de uma escrita deste nó com mediana abaixo de 20 ms, contada da resposta da escrita, em 20 escritas.
- [ ] **C2** `[performance]` — Logo depois de uma escrita deste nó, o atraso dos avisos em `/saude` chega a 0 em menos de 20 ms.
- [ ] **C3** `[performance]` — Numa réplica, a entrada aplicada pelo fluxo também acorda os leitores: o inscrito na réplica recebe o aviso de uma escrita feita no decisor em menos de 100 ms de mediana.
- [ ] **C4** `[confiabilidade]` — Sem escrita deste nó, os leitores continuam andando a cada 50 ms: os testes de `porta/tests/leitores_entre_nos.rs` passam.
- [ ] **C5** `[performance]` — Na medição desta máquina (`medicao_final`), o aviso pela porta tem mediana abaixo de 10 ms.

## Contrato técnico
- **O decisor** manda `Leitura::Acordar` à thread dos leitores uma vez por volta em que sincronizou escritas ou
  aplicou fluxo, e nunca espera por ela (canal sem limite, envio sem bloqueio).
- **A thread dos leitores** anda assim que recebe o `Acordar`. Vários `Acordar` na mesma volta contam como um só, e o
  intervalo de 50 ms continua valendo para as partições de outros nós.

## Fora de escopo
- Acordar os leitores de um nó com a escrita de outro nó: a malha continua lendo as partições de fora a cada 50 ms.
  Para isso, a malha teria de esperar pela rede sem travar a thread dos leitores.

## Plano
1. `porta/src/leitores.rs`: `Leitura::Acordar`, e a volta na hora.
2. `porta/src/decisor.rs` e `porta/src/lib.rs`: o canal dos leitores criado antes do decisor, e o `Acordar` depois de
   cada lote e de cada fluxo aplicado.
3. `porta/tests/leitores_acordados.rs`: C1–C3.
4. Medir com `medicao_final` e registrar na ARQUITETURA (seção 12, item 4).

## Perguntas em aberto
