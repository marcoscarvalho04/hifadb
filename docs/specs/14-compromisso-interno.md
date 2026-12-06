# 14-compromisso-interno

## Intenção
Um acontecimento que precisa de efeito numa entidade de outra partição (da mesma fonte ou de outra) pede ao dono, em vez de escrever no estado dele: o pedido é declarado no domínio, entregue ao dono por um leitor do fluxo com idempotência, e a recusa ou o aceite volta como acontecimento de quem pediu (ARQUITETURA 3.5, item 2; MODELO 12.2, 12.5).

## Depende de
11-fluxo-de-mudancas

## Critérios
- [ ] **C1** `[dominio]` — Um tipo declara `pedidos`; um pedido a tipo desconhecido falha ao carregar o domínio.
- [ ] **C2** `[dominio]` — Um pedido que mapeia papel inexistente no tipo de origem falha ao carregar o domínio.
- [ ] **C3** `[dominio]` — Depois de o encaminhador processar, o acontecimento pedido está aceito na partição dona e o estado dela mudou.
- [ ] **C4** `[dominio]` — A escrita de quem pede é aceita antes e independentemente do encaminhamento.
- [ ] **C5** `[dominio]` — O acontecimento entregue ao dono tem autor `fonte:<fonte de origem>`, o propósito declarado no pedido e `dados.origem` com o id do acontecimento que pediu.
- [ ] **C6** `[persistencia]` — Reprocessar o mesmo trecho do fluxo (queda antes de gravar a posição) não produz segundo efeito no dono.
- [ ] **C7** `[dominio]` — Se o dono recusa, o tipo `ao_recusar` é gravado na partição de quem pediu, com os papéis do acontecimento de origem e `dados.regra` com a regra da recusa.
- [ ] **C8** `[dominio]` — Se o dono aceita e o pedido declara `ao_aceitar`, esse tipo é gravado na partição de quem pediu.
- [ ] **C9** `[dominio]` — Um pedido cujo tipo tem prazo vira compromisso: sem desfecho, `processar_prazos` o expira e o estado do dono volta.
- [ ] **C10** `[dominio]` — Pedidos de uma mesma partição de origem chegam aos donos na ordem do registro de origem.
- [ ] **C11** `[dominio]` — O mesmo mecanismo funciona entre fontes: um pedido do marketplace é decidido pelo banco.
- [ ] **C12** `[dominio]` — O encaminhador é o leitor `encaminhador`, e retoma da posição gravada depois de reabrir o ecossistema.

## Contrato técnico
- Declaração, num tipo: `"pedidos": [{"tipo", "papeis": {papel_no_dono: papel_na_origem}, "dados": {campo_no_dono: campo_na_origem}, "proposito", "ao_recusar"?, "ao_aceitar"?}]`.
- Os tipos citados em `pedidos` podem vir depois no arquivo: a validação é feita com o domínio inteiro carregado.
- Chave de idempotência do pedido: `<id de origem>/pedido/<i>`; da resposta: `<id de origem>/resposta/<i>`.
- A resposta tem autor `fonte:<fonte de origem>` e propósito `responder_pedido`; o tipo de resposta precisa permitir isso.
- `nucleo/src/encaminhador.rs`: entrega, escreve os pedidos em lote, escreve as respostas em lote, e só então confirma a posição do leitor.

## Fora de escopo
- O acordo como entidade, a situação derivada e a conciliação: spec 15.
- Recusa lembrada depois de reiniciar: recusas não entram na fotografia (spec 04), então um pedido recusado e reentregue depois de reiniciar é decidido de novo.

## Plano
1. `nucleo/src/dominio.rs`: `pedidos` e validação (C1, C2).
2. `nucleo/src/encaminhador.rs` e `lib.rs` (C3–C12).
3. `nucleo/tests/encaminhador.rs`, com um domínio de estoque (pedido e produto em partições diferentes) e o da compra (C11).

## Perguntas em aberto
