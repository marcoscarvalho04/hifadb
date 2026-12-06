# 26-pedidos-entre-nos

## Intenção
Os leitores que escrevem em partições de outros passam a alcançar partições em outro nó:
- o encaminhador entrega pedidos ao dono e traz a resposta (ARQUITETURA 3.5; MODELO 12.2);
- o cartório testemunha passos e pede compensações (MODELO 12.4).

Um nó parado atrasa a entrega, mas não a perde e não segura as escritas dos outros nós.

## Depende de
25-nos-e-roteamento

## Critérios
- [ ] **C1** `[performance]` — Com o nó B aceitando conexão e nunca respondendo, e um pedido do nó A esperando por ele, uma escrita mandada ao nó A para uma partição dele volta aceita em menos de 1 s.
- [ ] **C2** `[dominio]` — Um acontecimento aceito no nó A, cujo pedido tem o dono numa partição do nó B, faz o nó B gravar o acontecimento do dono: o efeito dele aparece no estado da entidade em B.
- [ ] **C3** `[dominio]` — Depois disso, a resposta de aceite declarada no pedido fica gravada na partição de origem, no nó A.
- [ ] **C4** `[dominio]` — Quando o dono no nó B recusa o pedido, a resposta de recusa fica gravada na partição de origem, no nó A, com a regra que recusou.
- [ ] **C5** `[persistencia]` — Um pedido aceito no nó A enquanto o nó B está parado é entregue depois que o nó B volta, sem nenhuma escrita nova no nó A.
- [ ] **C6** `[persistencia]` — Entregar de novo um pedido já entregue não dá segundo efeito: com a posição do encaminhador apagada e o nó A reaberto, o registro do nó B não cresce.
- [ ] **C7** `[dominio]` — Enquanto o nó B está parado, o `/saude` do nó A conta em `atraso.encaminhador` o pedido que espera por ele.
- [ ] **C8** `[seguranca]` — `/fluxo` com o token dos nós devolve as entradas da partição e o total dela.
- [ ] **C9** `[persistencia]` — Um `/fluxo` com o token dos nós não conta como cópia da réplica: com uma réplica exigida e nenhuma réplica no ar, a escrita não volta aceita depois desse pedido.
- [ ] **C10** `[arquitetura]` — Só o nó dono de `cartorio/p0` roda o cartório: o arquivo de acordos existe no diretório dele e não no dos outros.
- [ ] **C11** `[dominio]` — Um acordo cujos passos são gravados em partições de nós diferentes chega à situação `confirmado`.
- [ ] **C12** `[dominio]` — Um acordo desfeito pede a compensação declarada, e ela é gravada na partição do dono em outro nó.

## Contrato técnico
- **Núcleo.**
  - O trait `Vista` diz o que um leitor precisa: domínio, diretório, partições lidas, trecho, total e
    `escrever_lote`. `Ecossistema` o implementa.
  - `Leitor`, `Encaminhador` e `Cartorio` recebem qualquer `Vista`. Os leitores que só leem continuam recebendo o
    `Ecossistema`.
- **Porta.**
  - `Malha` é a vista pela rede. Uma partição daqui se lê pelo decisor local, e uma de outro nó por `/fluxo` com o
    token dos nós. A escrita vai ao nó dono, pelo mesmo caminho das escritas de participantes (spec 25).
  - A thread `expedidor` roda o encaminhador sobre as partições locais e, no nó dono de `cartorio/p0`, o cartório
    sobre todas. Ela anda a cada 50 ms e só enquanto o processo decide.
  - A thread do decisor não roda mais encaminhador nem cartório. Ela continua com os prazos, a vizinhança e os
    avisos.
  - `/fluxo` aceita o token dos nós e devolve `total`. Só o pedido de um participante réplica atualiza a marca de
    replicação.
  - Um nó que não responde faz a volta falhar. A posição do leitor fica na última confirmada, e a entrega é pelo menos
    uma vez, sem segundo efeito por causa das chaves `<id>/pedido/<i>` e `<id>/resposta/<i>`.

## Fora de escopo
- Vizinhança, avisos e consulta entre nós: spec 28.
- Mais de uma partição do cartório em nós diferentes: o cartório roda num nó só, o dono de `cartorio/p0`.
- Uma fila durável à parte para pedidos: a posição do leitor sobre o registro já é a fila.

## Plano
1. `nucleo/src/vista.rs`: o trait e a implementação para `Ecossistema`.
2. `nucleo/src/fluxo.rs`, `encaminhador.rs`, `cartorio.rs`: genéricos sobre `Vista`.
3. `porta/src/malha.rs`: a vista pela rede (C8 no `/fluxo` de lá).
4. `porta/src/lib.rs` e `decisor.rs`: a thread `expedidor` (C1, C7, C10), o `/fluxo` dos nós e a marca só da réplica
   (C8, C9), e o roteador que devolve decisões.
5. `porta/tests/entre_nos.rs`: C1–C12.

## Perguntas em aberto
