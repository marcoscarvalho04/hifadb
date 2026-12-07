# 38-mover-particao

## Intenção
Uma partição passa de um nó para outro sem parar nenhum nó. O dono atual coordena:
1. o novo dono copia o fluxo da partição;
2. o dono atual congela as escritas dela pelo tempo de copiar o resto;
3. o mapa ganha uma versão nova, gravada em cada nó.

Os nós com o mapa velho são corrigidos quando mandam uma escrita a quem não é mais dono. É o "mover partições entre
nós" da ARQUITETURA (seção 4) e da terceira volta do ROTEIRO.

## Depende de
37-vazao-em-maquinas

## Critérios
- [ ] **C1** `[segurança]` — `POST /mover` só é aceito com o token dos nós; com outro token, 403.
- [ ] **C2** `[dados]` — Depois de mover a partição de A para B, B tem todas as entradas que A tinha aceitado nela, nas mesmas posições.
- [ ] **C3** `[dados]` — A primeira escrita na partição depois de mover é aceita por B na posição seguinte à última de A.
- [ ] **C4** `[disponibilidade]` — Enquanto a partição muda, as escritas nas outras partições de A continuam aceitas, nenhuma com 503.
- [ ] **C5** `[disponibilidade]` — Com um escritor mandando escritas na partição durante a mudança, cada resposta é 200 ou 503, os 503 ficam juntos numa janela de menos de 1 s, e toda escrita respondida com 200 está em B depois.
- [ ] **C6** `[dados]` — Uma escrita da partição mandada a A depois de mover é levada a B e aceita.
- [ ] **C7** `[dados]` — Um terceiro nó C, que tinha o mapa velho, aceita e leva a B uma escrita da partição depois de mover, e `GET /mapa` em C dá a versão nova.
- [ ] **C8** `[dados]` — A e B reiniciados depois de mover sobem com o mapa novo.
- [ ] **C9** `[dados]` — `POST /mapa` com uma versão que não é maior que a do nó é recusado com 409, e o mapa do nó não muda.
- [ ] **C10** `[confiabilidade]` — `POST /mover` recusa, sem mudar nada: uma partição que o nó não tem (409); um nó de destino que não está no mapa (400); uma partição do cartório (400); um nó de origem ou de destino com réplica (400).
- [ ] **C11** `[confiabilidade]` — Se o destino não alcança a origem no prazo (o destino parado), `POST /mover` responde 503, e A continua aceitando escritas na partição.
- [ ] **C12** `[dados]` — Um nó que decide recusa aplicar fluxo de uma partição que ele decide, e aceita o de uma partição que está recebendo.
- [ ] **C13** `[dados]` — Os prazos de uma partição só andam no nó que a decide: nem no destino enquanto ela chega, nem na origem depois de sair.
- [ ] **C14** `[compatibilidade]` — Os testes de `porta/tests/entre_nos.rs`, `nos.rs`, `leitores_entre_nos.rs` e `replica_entre_nos.rs` passam.

## Contrato técnico
- **O mapa vigente** fica em `<diretorio>/mapa.json`, com `versao` e o mapa (`nos.mapa`). O da configuração é a
  versão 0. Ao subir, o nó usa o arquivo se ele existe; `este` e o token vêm sempre da configuração.
- **`GET /mapa`** (token dos nós) devolve a versão e o mapa. **`POST /mapa`** (token dos nós) adota um mapa de versão
  maior: grava, troca em memória e passa a decidir ou deixa de decidir as partições conforme ele.
- **`POST /mover`** (token dos nós) recebe `{"particao": "<fonte>/p<i>", "para": "<nó>"}`, é mandado ao dono e tem
  prazo de 30 s:
  1. O dono pede ao destino `POST /receber {"particao", "de"}`. O destino abre a partição sem decidi-la e a puxa com
     `/fluxo?esperar`, com o token dos nós. Cada pedido dele conta como a cópia que o destino tem.
  2. Quando o destino alcança o total, o dono congela a partição: as escritas dela respondem 503 ("a partição está
     mudando de nó; repita").
  3. Quando o destino alcança de novo o total, agora fixo, o dono grava o mapa de versão seguinte e deixa de decidir
     a partição. Ele manda o mapa ao destino, que passa a decidi-la, e depois aos outros nós.
  4. Se falhar antes do passo 3, o dono descongela a partição e pede ao destino `POST /receber` com
     `"cancelar": true`.
- **Um 421** (o nó chamado não é dono pelo mapa dele) traz a versão do mapa de quem responde. Se ela for maior que a
  de quem chamou, quem chamou busca `GET /mapa`, adota e tenta de novo uma vez.
- **A origem** fecha a partição no ecossistema depois de sair; os arquivos ficam no disco.

## Fora de escopo
- Mover partições de nós com réplica (specs 29 e 33). O arrendamento e a réplica são por nó, e mover pede decidir o
  que a réplica de cada lado passa a ter.
- Mover o cartório, que tem leitor próprio no nó que o decide.
- Escolher sozinho o que mover (balancear carga): aqui, quem move é quem chama `POST /mover`.

## Plano
1. `nucleo/src/ecossistema.rs`: abrir e fechar uma partição com o ecossistema aberto, e os prazos só das partições
   decididas.
2. `porta/src/nos.rs`: o mapa com versão, lido e gravado em `mapa.json`, e trocado em memória.
3. `porta/src/decisor.rs`: as ordens para abrir, receber, congelar, adotar e fechar; o `Replicar` por partição.
4. `porta/src/lib.rs`: `/mapa`, `/mover`, `/receber`, o puxador da partição recebida e o 421 com versão.
5. `porta/tests/mover_particao.rs`: C1–C13.

## Perguntas em aberto
