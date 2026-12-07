# 32-conexoes-entre-nos

## Intenção
Um pedido levado a outro nó deixa de abrir uma conexão nova e de resolver o nome do nó a cada vez: as conexões entre
nós ficam abertas e são reusadas. É o item 7 da ARQUITETURA (seção 12). Entre VMs, a escrita levada custa 3,1 ms a
mais que a mandada ao dono, e a suspeita é a conexão. A medição de antes e de depois diz se a suspeita estava certa.

## Depende de
31-nos-na-nuvem

## Critérios
- [ ] **C1** `[performance]` — Dez pedidos seguidos do mesmo cliente ao mesmo endereço chegam por uma só conexão TCP.
- [ ] **C2** `[confiabilidade]` — Uma conexão guardada que o outro lado fechou enquanto estava ociosa não vira erro: o pedido seguinte sai por uma conexão nova e recebe a resposta.
- [ ] **C3** `[confiabilidade]` — Uma conexão ociosa há mais de 30 s não é reusada.
- [ ] **C4** `[dados]` — Um pedido enviado por uma conexão reusada que fecha antes da resposta não é enviado de novo: o outro lado o recebe uma vez, e quem chamou recebe erro.
- [ ] **C5** `[confiabilidade]` — Pedidos simultâneos ao mesmo endereço saem por conexões diferentes, e cada um recebe a própria resposta.
- [ ] **C6** `[confiabilidade]` — Uma resposta com `Connection: close` não deixa a conexão guardada.
- [ ] **C7** `[confiabilidade]` — Um pedido que estoura o prazo de resposta não deixa a conexão guardada.
- [ ] **C8** `[performance]` — Abrir uma segunda conexão ao mesmo nome não resolve o nome de novo.
- [ ] **C9** `[confiabilidade]` — Uma conexão recusada no endereço guardado faz o cliente esquecer o endereço daquele nome.
- [ ] **C10** `[performance]` — Ficam guardadas no máximo 32 conexões ociosas por endereço; a que passa disso é fechada.
- [ ] **C11** `[confiabilidade]` — Um nó parado com `Porta::parar` não responde mais por conexões que já estavam abertas: o pedido seguinte do outro nó vai à réplica.
- [ ] **C12** `[performance]` — `docs/medicoes/<data>-nuvem.md` desta spec traz mediana e p99 da escrita mandada ao dono e da levada a ele por outro nó, na mesma máquina e zona da spec 31, ao lado dos números de lá.

## Contrato técnico
- **Dono:** um cliente em `porta/src/http.rs`, compartilhado pelo nó (`Contexto`). Ele guarda as conexões ociosas por
  endereço e o endereço resolvido de cada nome. Toda chamada a outro nó passa por ele: `chamar_no`, a malha dos
  leitores, o expedidor e a réplica que puxa o fluxo.
- **Pedido:** `Connection: keep-alive`. A resposta é lida pelo `Content-Length`, e não até o fim da conexão.
- **Antes de reusar**, o cliente olha se o outro lado já fechou a conexão (uma leitura sem bloquear que devolve 0 ou
  erro). Uma conexão fechada é descartada sem enviar nada por ela. Depois de enviado, um pedido nunca é repetido pelo
  cliente: quem repete é quem chamou, com as chaves de idempotência (spec 09).
- **Prazo de ociosidade** de 30 s no cliente, metade dos 60 s em que o servidor fecha a conexão ociosa. Assim o
  servidor não fecha uma conexão no instante em que o cliente a reusa.
- **Erro** de qualquer tipo numa conexão a descarta. Uma conexão recusada ou que estoura o prazo de conectar descarta
  também o endereço guardado do nome: o container que volta pode voltar com outro IP.
- **Servidor:** com o nó parando, a thread de uma conexão que recebe um pedido fecha a conexão sem responder.

## Fora de escopo
- Repetir automaticamente o pedido que falhou depois de enviado: sem saber se o outro lado o decidiu, quem decide
  repetir é quem tem a chave de idempotência.
- O cliente de medição (`medicao_nos`): ele já reusa a conexão. Mudá-lo mudaria o número do "mandada ao dono", que é a
  referência.
- HTTP/2 ou multiplexar pedidos numa conexão: uma conexão por pedido em andamento basta para o que se mede aqui.

## Plano
1. `porta/src/http.rs`: o cliente com conexões guardadas e endereços resolvidos; os testes C1–C10, contra um servidor
   de teste no próprio módulo.
2. `porta/src/lib.rs` e `porta/src/malha.rs`: o cliente no `Contexto`; `chamar_no`, o expedidor e a réplica passam a
   usá-lo. A thread de conexão fecha sem responder quando o nó está parando.
3. `porta/tests/replica_entre_nos.rs`: C11.
4. Medir dentro desta máquina (`medicao_nos`) e na nuvem (`nuvem/rodar.py`), e registrar o resultado na ARQUITETURA,
   seção 12, item 7.

## Perguntas em aberto
