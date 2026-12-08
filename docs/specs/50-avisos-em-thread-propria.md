# 50-avisos-em-thread-propria

## Intenção
O aviso de uma escrita chega em milissegundos mesmo quando outro leitor (vizinhança, busca, colunar) demora para
gravar a posição no disco: o leitor de avisos não divide a thread com eles.

## Depende de
49-grupos-primeiro-e-filtro-por-dado

## Critérios
- [ ] **C1** `[porta]` — O leitor de avisos roda numa thread chamada `avisos`, com a sua própria `Malha`; a thread
  `leitores` não abre `Avisos`.
- [ ] **C2** `[porta]` — O decisor acorda só a thread `avisos` a cada escrita sincronizada ou fluxo aplicado; a thread
  `leitores` não recebe pedido de acordar.
- [ ] **C3** `[porta]` — `/avisos/inscrever` e `/avisos` são atendidos pela thread `avisos`; `/atravessar`, `/buscar` e
  `/agregar`, pela `leitores`.
- [ ] **C4** `[porta]` — `/saude` continua trazendo em `atraso` as chaves `vizinhanca`, `avisos`, `busca`, `colunar` e
  `encaminhador`.
- [ ] **C5** `[porta]` — `Porta::parar` termina as duas threads: a `avisos` responde as esperas abertas e sai.
- [ ] **C6** `[nucleo]` — `Avisos::andar` grava e sincroniza os avisos e não grava a posição; `confirmar` a grava.
- [ ] **C7** `[nucleo]` — Avisos reabertos depois de `andar` sem `confirmar` releem o trecho e não repetem nenhum
  aviso na caixa.
- [ ] **C8** `[porta]` — Acordada por uma escrita, a thread `avisos` usa `andar`; a posição vai ao disco na volta
  do intervalo e ao parar.
- [ ] **C9** `[performance]` — `cargo test -p porta --test leitores_acordados` passa em 50 de 50 execuções seguidas
  nesta máquina.

## Contrato técnico
- As duas threads leem o fluxo, cada uma pela sua `Malha`; nenhuma estrutura de leitor é compartilhada entre elas.
- A espera de avisos (`/avisos?esperar`) continua respondida quando chega aviso, quando vence o prazo ou ao parar.

## Fora de escopo
- Uma thread por leitor para vizinhança, busca e colunar: a travessia e a busca com `com` leem a vizinhança junto
  da busca, e separá-las pediria compartilhar o índice.
- Adiar a gravação da posição da vizinhança, da busca e da colunar: reler um trecho nelas não é idempotente como
  na caixa de avisos.

## Plano
1. `porta/src/avisos.rs`: `LeitorDeAvisos` e `PedidoDeAvisos` (inscrever, esperar, atraso, acordar, parar).
2. `porta/src/leitores.rs`: tirar os avisos; `porta/src/decisor.rs`: acordar a thread `avisos`.
3. `porta/src/lib.rs`: as duas threads, os dois canais, `/saude` e `parar`.
4. `nucleo/src/avisos.rs`: `andar` e `confirmar`; `nucleo/tests/avisos_sem_confirmar.rs` (C6, C7).
5. Rodar `leitores_acordados` 50 vezes (C9).

## Perguntas em aberto
