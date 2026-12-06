# 02-compromisso-e-acordo

## Intenção
Uma compra que atravessa marketplace e banco termina sempre num desfecho conhecido, sem que nenhuma fonte escreva o estado da outra (MANIFESTO P24; MODELO 12; ARQUITETURA 3.5).

## Depende de
01-nucleo-de-particao

## Critérios
- [ ] **C1** `[dominio]` — Uma `reserva` aceita de 1800 BRL faz `limite_comprometido` do cartão valer 1800 BRL.
- [ ] **C2** `[dominio]` — Uma `captura` da reserva faz `limite_comprometido` voltar a 0 e `limite_utilizado` valer 1800 BRL.
- [ ] **C3** `[dominio]` — Uma `captura` não altera `limite_disponível`.
- [ ] **C4** `[dominio]` — Com o relógio avançado além do prazo de uma reserva sem desfecho, `limite_disponível` volta ao valor anterior à reserva.
- [ ] **C5** `[dominio]` — A expiração aparece no registro do banco como acontecimento `expiração` cujo autor é a própria fonte `banco`.
- [ ] **C6** `[dominio]` — Uma `captura` de reserva já expirada é recusada.
- [ ] **C7** `[dominio]` — Um acordo de compra cujos passos reserva, pedido e captura foram aceitos tem situação `confirmado`.
- [ ] **C8** `[dominio]` — Um acordo cuja reserva foi recusada tem situação `desfeito`, e o marketplace não tem pedido vigente para ele.
- [ ] **C9** `[dominio]` — Um acordo com reserva aceita e sem captura tem situação `em_andamento`.
- [ ] **C10** `[dominio]` — Dois pedidos de reserva com o mesmo `(acordo, passo)` produzem uma única reserva no registro do banco.
- [ ] **C11** `[seguranca]` — Nenhuma entrada do registro do banco tem como autor o marketplace ou o cartório.
- [ ] **C12** `[dominio]` — Uma reserva que expira faz o acordo correspondente ficar `desfeito`, e o pedido do marketplace é compensado por um acontecimento de cancelamento.

## Contrato técnico
- Usa o núcleo da spec 01 sem contorná-lo: reserva, captura, expiração e cancelamento são tipos de acontecimento com regras declarativas.
- Prazos ficam nos relógios da partição dona; a expiração é gerada ao avançar o relógio injetável (`avançar_relógio`).
- O cartório é um componente que só lê registros e grava o próprio acordo; nunca chama escrita em partição de outra fonte em nome dela.

## Fora de escopo
- Conciliação periódica e divergência entre partes: precisa do fluxo da spec 03.
- Cotas e compromisso interno entre partições: depois do protótipo.

## Plano
1. `src/ecossistema/compromisso.py`: tipos `reserva`, `captura`, `expiração`, `cancelamento`; relógios de prazo na `Partição` (C1–C6).
2. `src/ecossistema/cartorio.py`: `Acordo`, situação derivada dos registros, orquestração da compra pelo marketplace (C7–C12).
3. `tests/test_compromisso.py`, `tests/test_acordo.py`.

## Perguntas em aberto
