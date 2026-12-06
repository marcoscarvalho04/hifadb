# 23-replica-e-troca-de-decisor

## Intenção
Uma partição sobrevive à queda do seu decisor (ARQUITETURA 3.2, 11 e 13; ROTEIRO, decisão 6):
- uma réplica acompanha o registro pelo fluxo e serve leituras;
- quem acabou de escrever pode exigir ler pelo menos até a própria escrita;
- quando o decisor cai, a réplica assume o papel por época com arrendamento, sem que dois decisores aceitem escritas ao mesmo tempo;
- com réplica exigida, uma escrita só é respondida como aceita depois de estar na réplica, de modo que nenhuma escrita confirmada se perde na troca.

## Depende de
18-porta

## Critérios
- [ ] **C1** `[dominio]` — `Ecossistema::replicar(entradas)` aplica entradas já decididas por outro decisor. Depois, `ler` devolve o mesmo valor que no decisor de origem.
- [ ] **C2** `[persistencia]` — Replicar de novo uma entrada que a réplica já tem não a duplica, e uma entrada que pula posição é recusada com erro.
- [ ] **C3** `[persistencia]` — Uma réplica reaberta mantém o que replicou: `total()` igual por partição.
- [ ] **C4** `[seguranca]` — A rota `/fluxo` só atende participante declarado como réplica. Qualquer outro recebe 403.
- [ ] **C5** `[dominio]` — Uma porta em modo réplica chega ao mesmo `total()` do decisor, em cada partição, depois das escritas feitas no decisor.
- [ ] **C6** `[dominio]` — Uma escrita mandada a uma réplica é recusada com 421, e a resposta traz o endereço do decisor.
- [ ] **C7** `[dominio]` — Na réplica, `/ler` com `ate=<id de uma escrita>` devolve um valor que já inclui aquela escrita.
- [ ] **C8** `[performance]` — `/ler` com `ate=` numa posição que não chega dentro do prazo pedido devolve 504 com a posição atual, e não um valor velho.
- [ ] **C9** `[persistencia]` — Com uma réplica exigida, toda escrita que o decisor responde como aceita já está na réplica quando a resposta chega.
- [ ] **C10** `[seguranca]` — Duas tentativas de tomar a mesma época terminam com um único dono.
- [ ] **C11** `[seguranca]` — Um decisor cujo arrendamento foi superado por uma época maior recusa a escrita com 503, e o registro dele não cresce.
- [ ] **C12** `[dominio]` — Parado o decisor, a réplica toma a época seguinte depois do vencimento do arrendamento e passa a aceitar escritas.
- [ ] **C13** `[persistencia]` — Depois da troca, toda escrita que o antigo decisor respondeu como aceita está no novo decisor.
- [ ] **C14** `[dominio]` — As escritas do novo decisor continuam a numeração das posições, sem lacuna e sem repetição.
- [ ] **C15** `[seguranca]` — Uma porta que inicia como decisor enquanto outro tem arrendamento válido não sobe.

## Contrato técnico
- **Núcleo.** `Particao::replicar` acrescenta e aplica entradas como na recuperação, sem decidir, e sincroniza antes de devolver. A posição de cada entrada sai do id (`<fonte>/p<i>/<posição>`).
- **Fluxo.**
  - `GET /fluxo?fonte&indice&desde&maximo` devolve `{"entradas": [...]}`.
  - O `desde` que uma réplica pede é a prova de que ela já tem até ali, e o decisor guarda essa marca por partição.
  - Com `replicas_exigidas > 0`, a resposta de uma escrita aceita espera essa marca alcançar a posição dela. O prazo é de 5 s; vencido, a resposta é 503, e a decisão fica (quem chamou repete com chave de idempotência).
- **Réplica.**
  - `Configuracao.replica_de` traz o endereço e o token do decisor.
  - Uma thread puxa `/fluxo` de cada partição e entrega as entradas ao decisor local, que só replica.
  - Prazos, encaminhador e cartório não andam na réplica, porque escrevem.
- **Arrendamento.**
  - `Configuracao.arrendamento` traz `{diretorio, duracao_ms, dono}`.
  - Cada época é o arquivo `epoca-<n>.json`, criado com exclusividade, com o dono e o vencimento.
  - Renovar regrava o arquivo da própria época por troca atômica. A renovação só vale se terminar antes do vencimento menos a margem (um quinto da duração); senão o decisor se dá por deposto.
  - O decisor só decide enquanto o relógio está antes do vencimento menos a margem, e confere isso antes de cada lote.
  - A réplica toma a época `n+1` quando a época mais alta já venceu.

## Fora de escopo
- Replicação para mais de uma réplica e escolha entre réplicas: um par decisor–réplica prova o mecanismo.
- O antigo decisor voltar como réplica do novo: ele volta com diretório novo. Reconciliar uma cauda não confirmada fica para depois.
- Regiões e residência de dados: o par roda numa máquina, com o arrendamento num diretório compartilhado.

## Plano
1. `nucleo/src/particao.rs` e `nucleo/src/ecossistema.rs`: `replicar` (C1–C3).
2. `porta/src/arrendamento.rs`: épocas, tomar, renovar, validade (C10, C11, C15).
3. `porta/src/decisor.rs`: as ordens `Fluxo`, `Replicar`, `LerAte`, `Totais`; a marca de replicação; a espera da escrita; o modo réplica (C5, C7–C9).
4. `porta/src/lib.rs`: a configuração, as rotas `/fluxo` e `ate=`, o 421, a thread replicadora com a promoção, e a thread de renovação (C4, C6, C12–C14).
5. `nucleo/tests/replicar.rs`, `porta/tests/replica.rs`.

## Perguntas em aberto
