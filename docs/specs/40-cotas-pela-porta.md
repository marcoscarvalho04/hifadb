# 40-cotas-pela-porta

## Intenção
O operador divide, junta e repõe as cotas de uma entidade quente pela porta, e vê no `/saude` quais entidades passam
de um limiar de escritas por segundo. As escritas de quem participa usam as cotas de uma entidade dividida sem mudar
nada do lado delas. É a resposta da questão 2 da ARQUITETURA (seção 15): quem liga, desliga e rebalanceia é o
operador, com um sinal da porta.

## Depende de
39-medir-agrupamento

## Critérios
- [ ] **C1** `[segurança]` — `POST /cotas` de um participante sem o propósito `repassar_cota` responde 403, e nenhuma cota muda.
- [ ] **C2** `[dados]` — Depois de `POST /cotas?acao=dividir` e do encaminhador, `GET /cotas` lista as N cotas da entidade, e o `total` dele é o valor de antes.
- [ ] **C3** `[dados]` — Depois de `acao=juntar` e do encaminhador, a entidade tem o total, e as outras cotas estão em zero.
- [ ] **C4** `[dados]` — Depois de `acao=repor&minimo=M` e do encaminhador, a cota que estava abaixo de M recebeu repasse, e o total não mudou.
- [ ] **C5** `[dados]` — Com a entidade dividida, um débito por `/escrever` maior que o saldo da cota 0 e menor que o de outra cota é aceito.
- [ ] **C6** `[segurança]` — Com a entidade dividida, um débito maior que o saldo de cada cota responde 422 com a regra do invariante, e nenhuma cota fica negativa.
- [ ] **C7** `[dados]` — Repetir por `/escrever`, com a mesma chave, um débito aceito por uma cota que não é a 0 devolve a mesma decisão e não debita de novo.
- [ ] **C8** `[dados]` — Sem a entidade dividida, uma escrita por `/escrever` muda só a própria entidade.
- [ ] **C9** `[confiabilidade]` — `POST /cotas` numa relação que não declara cotas responde 400.
- [ ] **C10** `[confiabilidade]` — `POST /cotas` com uma cota da entidade em outro nó responde 409, e nenhuma cota muda.
- [ ] **C11** `[dados]` — `POST /cotas` mandado a um nó que não tem a partição da entidade é levado ao nó dono e aceito.
- [ ] **C12** `[observabilidade]` — Uma entidade de relação com cotas que recebe, numa janela de 1 s, escritas aceitas em número igual ou maior que `limiar_de_cotas` aparece em `cotas.quentes` do `/saude`, com a relação e as escritas por segundo.
- [ ] **C13** `[observabilidade]` — Uma entidade com menos escritas que o limiar na janela não aparece em `cotas.quentes`.
- [ ] **C14** `[observabilidade]` — Uma entidade de relação sem cotas não aparece em `cotas.quentes`, mesmo acima do limiar.
- [ ] **C15** `[compatibilidade]` — Os testes de `porta/tests/porta.rs`, `entre_nos.rs` e `agrupamento.rs` passam.

## Contrato técnico
- **`POST /cotas`**, com os parâmetros na consulta: `acao` (`dividir`, `juntar` ou `repor`), `entidade`, `relacao`, e
  `minimo` (unidades da quantia) para `repor`. Pede o propósito `repassar_cota` (o token dos nós também passa) e
  devolve as decisões dos repasses. Usa `nucleo::cotas::{dividir, juntar, repor}` no decisor do nó dono da entidade.
- **`GET /cotas?entidade&relacao&proposito`** devolve `{"cotas": [{"entidade", "valor"}], "total"}`, com o propósito
  concedido como em `/ler`.
- **Onde:** as duas rotas vão ao nó dono da partição da entidade (a cota 0). Elas pedem todas as cotas nesse nó;
  senão, 409. Os nomes das cotas vêm de uma função pura do núcleo, a mesma que `cotas::nomes` usa.
- **A escrita com cotas:** um acontecimento cujo tipo tem efeito, no papel da âncora, numa relação com cotas, e cuja
  entidade está **dividida** (alguma outra cota com saldo diferente de zero), com todas as cotas decididas neste nó, é
  escrito por `nucleo::cotas::escrever`, fora do lote. Os outros seguem no lote, como antes. Dividida não é estado
  gravado: vem dos saldos.
- **O sinal:** a porta conta, por entidade e relação com cotas, as escritas aceitas de participantes, em janelas de
  1 s. `cotas.quentes` lista as da última janela fechada com contagem igual ou maior que `limiar_de_cotas`
  (configuração, 500 se ausente).

## Fora de escopo
- Cotas em nós diferentes: a idempotência entre cotas precisa ler a chave em cada uma, e isso fica num decisor só.
- Ligar ou juntar sozinho: é do operador (ARQUITETURA 15, questão 2).
- `/ler` da entidade com o total das cotas: o total vem de `GET /cotas`.

## Plano
1. `nucleo/src/cotas.rs`: os nomes das cotas como função pura, e a relação com cotas do papel âncora de um tipo.
2. `porta/src/decisor.rs`: as ordens de ler e mexer nas cotas; a escrita de entidade dividida por `cotas::escrever`.
3. `porta/src/lib.rs`: as rotas `/cotas`, o limiar na configuração, a contagem das quentes e o bloco `cotas` no
   `/saude`; `porta/tests/comum.rs` com o campo novo.
4. `porta/tests/cotas.rs` (C1–C14).

## Perguntas em aberto
