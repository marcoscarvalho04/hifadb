# 39-medir-agrupamento

## Intenção
O operador vê no `/saude` que fração das escritas aceitas foi decidida numa partição só, e se ela está abaixo da meta
de 90% (ARQUITETURA 3.5). É a resposta da questão 1 da ARQUITETURA (seção 15): o agrupamento é fixo, e o que muda com
o uso é medido, não corrigido sozinho.

## Depende de
38-mover-particao

## Critérios
- [ ] **C1** `[observabilidade]` — Sem nenhuma escrita, `GET /saude` traz `agrupamento` com `aceitas` 0, `numa_particao` 0, `fracao` nula e `meta` 0.9.
- [ ] **C2** `[observabilidade]` — Uma escrita aceita de um tipo sem pedidos soma 1 a `aceitas` e 1 a `numa_particao`.
- [ ] **C3** `[observabilidade]` — Uma escrita aceita cujo pedido vai a uma entidade de outra partição soma 1 a `aceitas` e nada a `numa_particao`.
- [ ] **C4** `[observabilidade]` — Uma escrita aceita cujo pedido vai a uma entidade da mesma partição da âncora soma 1 a `numa_particao`.
- [ ] **C5** `[observabilidade]` — Uma escrita recusada não soma a `aceitas`.
- [ ] **C6** `[observabilidade]` — Uma escrita recusada com a regra `particao_unica` soma 1 a `recusadas_por_particao_unica`.
- [ ] **C7** `[observabilidade]` — As escritas que o encaminhador faz pelos pedidos não somam a `aceitas`.
- [ ] **C8** `[observabilidade]` — Uma escrita levada a outro nó soma a `aceitas` só no nó em que o participante escreveu.
- [ ] **C9** `[observabilidade]` — Com 1 escrita numa partição e 1 com outra, `fracao` é 0.5 e `abaixo_da_meta` é verdadeiro; com só escritas numa partição, `fracao` é 1 e `abaixo_da_meta` é falso.
- [ ] **C10** `[compatibilidade]` — Os testes de `porta/tests/porta.rs` e `porta/tests/entre_nos.rs` passam.

## Contrato técnico
- **A partição de um pedido** é a da âncora do tipo pedido: a entidade do papel de origem que o pedido dá a ela, na
  fonte do tipo pedido. Uma função do núcleo, ao lado de `particao_do_acontecimento`, devolve as partições dos pedidos
  de um acontecimento. Uma escrita é "numa partição só" quando todas são a partição da âncora dela, ou quando não há
  pedido. Pedido a outra fonte conta como outra partição, e o pedido cuja partição não se sabe (sem a entidade da
  âncora, ou a uma fonte sem partições) também.
- **Quem conta** é a rota `/escrever` e `/lote` do nó em que o participante escreveu, depois das decisões. Escrita de
  outro nó (token dos nós) e as do encaminhador não contam.
- **Os contadores** valem desde que o nó subiu e não são gravados. `fracao` é `numa_particao / aceitas`, nula com zero
  aceitas; `abaixo_da_meta` é `fracao < meta`, falso com `fracao` nula.

## Fora de escopo
- Janela de tempo: quem quer a fração recente subtrai duas leituras dos contadores.
- Somar os nós: cada nó mostra os próprios números.
- Corrigir o agrupamento: é fixo pelo id (ARQUITETURA 15, questão 1).

## Plano
1. `nucleo/src/ecossistema.rs`: `particoes_dos_pedidos(dominio, totais, acontecimento)`, exportada em `nucleo/src/lib.rs`.
2. `porta/src/lib.rs`: os contadores no `Contexto`, a contagem em `escrever` e o bloco `agrupamento` no `/saude`.
3. `porta/tests/varios_nos/mod.rs`: o domínio da loja, vindo de `entre_nos.rs`; `porta/tests/agrupamento.rs` (C1–C9).

## Perguntas em aberto
