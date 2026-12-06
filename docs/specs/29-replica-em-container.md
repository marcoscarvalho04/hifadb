# 29-replica-em-container

## Intenção
O nó B ganha uma réplica em outro container (ARQUITETURA 3.2 e 13; spec 23). Os dois containers disputam o
arrendamento num volume compartilhado (ROTEIRO, decisão 4 da segunda etapa). Quando o container do nó B para, a
réplica assume as partições dele, e os outros nós passam a levar a ela o que é do nó B. Nenhuma escrita confirmada se
perde. A spec 23 provou a troca num processo só; aqui ela acontece entre processos, em containers diferentes.

## Depende de
28-leitores-entre-nos

## Critérios
- [ ] **C1** `[dominio]` — Com o nó B e a réplica dele no ar, uma escrita mandada à réplica é recusada com 421, e a resposta traz o endereço do decisor.
- [ ] **C2** `[dominio]` — A réplica do nó B chega ao mesmo total do nó B na partição dele, depois de escritas mandadas ao nó A.
- [ ] **C3** `[dominio]` — Parado o nó B, uma escrita mandada ao nó A para uma entidade da partição do nó B volta aceita depois que a réplica assume.
- [ ] **C4** `[persistencia]` — Depois da troca, toda escrita para a partição do nó B que o nó A respondeu como aceita antes da parada é lida pelo nó A com o valor dela.
- [ ] **C5** `[persistencia]` — A primeira escrita aceita depois da troca recebe a posição seguinte à última do nó B, sem lacuna e sem repetição.
- [ ] **C6** `[dominio]` — Depois da troca, o `/saude` da réplica diz `decidindo: true`.
- [ ] **C7** `[dominio]` — Com o nó B parado, escritas mandadas ao nó A para as partições do nó A e do nó C continuam aceitas.
- [ ] **C8** `[dominio]` — Depois da troca, um inscrito no nó A recebe o aviso de uma mudança aceita pela réplica.
- [ ] **C9** `[seguranca]` — O nó B, iniciado de novo enquanto a réplica tem o arrendamento válido, não sobe como decisor: o processo termina com erro.
- [ ] **C10** `[seguranca]` — Uma réplica que sobe antes do nó B e fica mais que um arrendamento inteiro sem decisor não toma a época: o nó B, iniciado depois, sobe como decisor.
- [ ] **C11** `[performance]` — Com a réplica no ar e os nomes dos outros nós sem resolver (containers que não existem), o `/saude` dela volta em menos de 2 s.

## Contrato técnico
- **Mapa.**
  - `No.replicas` lista os endereços das réplicas do nó. É opcional, e vazia por padrão.
  - Um nó leva pedidos a outro tentando o endereço dele e depois os das réplicas, na ordem. Um endereço sem
    ninguém ouvindo é pulado. Uma réplica que ainda não decide também é pulada: ela responde 421 com `decisor`.
  - Se nenhum endereço decide, a escrita volta 503 com `"no"`. Um nó mudo continua valendo o recuo da spec 28.
  - Achar o endereço de um nome e conectar a ele tem prazo de 250 ms. Num container, um nome que não resolve leva 16 s
    para falhar; sem prazo, os leitores ficariam parados nele (C11).
  - A réplica usa o mesmo `este` do nó que ela copia: abre as mesmas partições, e só elas.
- **Réplica.** A réplica sucede um decisor e não o antecede. Ela só toma uma época se já existe alguma no
  diretório do arrendamento e se a mais alta venceu. Sem época nenhuma, o decisor ainda não subiu, e ela espera.
- **Containers.**
  - O compose ganha `no-b-replica`, com volume de dados próprio e a porta 7004.
  - O compose ganha o arquivo `implantacao/docker-compose.replica.yml`, que se soma ao `docker-compose.yml`. Assim o
    cenário da spec 27 continua com três containers.
  - `no-b` e `no-b-replica` montam o volume `arrendamento-b` em `/arrendamento`. A imagem cria `/arrendamento` para o
    usuário `porta`. O arrendamento dura 2 s.
  - O nó B exige uma réplica (`replicas_exigidas: 1`), para que nada que ele aceitou fique só nele (spec 23, C9).
- **Prova.**
  - Os critérios C1 a C10 têm teste no mesmo processo (`porta/tests/replica_entre_nos.rs`), com os nós A e B falando
    por TCP.
  - Os critérios C1 a C11 são conferidos de fora, pelo cenário `implantacao/troca.py`, contra os containers. Só lá
    estão o nó C (C7) e os nomes que não resolvem (C11).

## Fora de escopo
- O nó B voltar como réplica da nova decisora, sozinho. Para isso o operador precisa trocar a configuração dele.
- Réplicas para os nós A e C. O desenho é o mesmo, e a prova de um nó basta.
- Coordenação sem volume compartilhado (consenso). A decisão 4 fixou o volume.

## Plano
1. `porta/src/nos.rs`: `No.replicas`; `Mapa::enderecos`.
2. `porta/src/lib.rs`: `chamar_no`, que tenta os endereços em ordem, usado por `levar` e pela `Malha`; a réplica só
   toma época depois de existir uma (C10). `porta/src/http.rs`: prazo para resolver o nome (C11).
3. `porta/tests/varios_nos/mod.rs` e `porta/tests/replica_entre_nos.rs`.
4. `implantacao/docker-compose.yml`, `implantacao/config/no-b-replica.json`, os mapas de `no-a`, `no-b` e `no-c`,
   e o cenário `implantacao/troca.py`.

## Perguntas em aberto
