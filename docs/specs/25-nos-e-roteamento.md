# 25-nos-e-roteamento

## Intenção
As partições de um ecossistema passam a viver em processos diferentes, chamados nós. Cada nó decide só as partições
dele. Quem chama fala com qualquer nó e recebe a mesma resposta que receberia do nó dono, porque a porta leva a
escrita, a leitura e o "por que" até ele (ARQUITETURA 2, roteamento por entidade; 14).

## Depende de
24-medicao-final

## Critérios
- [ ] **C1** `[arquitetura]` — Uma configuração com `nos` em que uma partição de alguma fonte não está em nenhum nó não sobe, e o erro nomeia a partição.
- [ ] **C2** `[arquitetura]` — Uma configuração com `nos` em que a mesma partição está em dois nós não sobe, e o erro nomeia a partição.
- [ ] **C3** `[persistencia]` — Um nó só cria no disco as partições dele: o diretório do nó A não tem pasta de partição que o mapa põe no nó B.
- [ ] **C4** `[dominio]` — Uma escrita mandada ao nó A, cuja âncora cai numa partição do nó B, volta aceita com um id daquela partição.
- [ ] **C5** `[dominio]` — Depois dessa escrita, o `/saude` do nó B conta a entrada na partição dele, e o `/saude` do nó A não lista aquela partição.
- [ ] **C6** `[dominio]` — Um `/lote` mandado ao nó A com acontecimentos de partições de A e de B devolve uma decisão por acontecimento, na ordem do lote, e cada id aceito é de uma partição do nó dono.
- [ ] **C7** `[dominio]` — `/ler` mandado ao nó A para uma entidade de uma partição do nó B devolve o valor que o nó B tem.
- [ ] **C8** `[dominio]` — `/por-que` mandado ao nó A para uma entidade de uma partição do nó B devolve a entrada que o nó B tem.
- [ ] **C9** `[seguranca]` — Uma escrita com autor diferente do participante, mandada ao nó A para uma partição do nó B, volta 403, e o registro do nó B não cresce.
- [ ] **C10** `[seguranca]` — `/ler` mandado ao nó A com um propósito não concedido, para uma entidade do nó B, volta 403.
- [ ] **C11** `[arquitetura]` — Um pedido com o token dos nós para uma partição que não é do nó que o recebe volta 421 com o nome do nó dono. Ele não é levado adiante, e nenhum pedido anda em círculo.
- [ ] **C12** `[dominio]` — Com o nó B parado, uma escrita mandada ao nó A para uma partição do nó B volta 503, e a resposta nomeia o nó B.
- [ ] **C13** `[dominio]` — Com o nó B parado, uma escrita mandada ao nó A para uma partição do próprio nó A volta aceita.
- [ ] **C14** `[seguranca]` — Um acontecimento de tipo desconhecido, ou sem o papel da âncora, volta 422 com a regra que o recusou, e a porta continua atendendo o pedido seguinte.
- [ ] **C15** `[dominio]` — Num `Ecossistema` aberto com só parte das partições, `escrever_lote` com um acontecimento de partição ausente devolve erro, e nenhuma partição presente grava o que veio no mesmo lote.

## Contrato técnico
- **Configuração.**
  - `Configuracao.nos: Option<Nos>`, com `Nos { este, token, mapa }`.
  - `mapa` vai do nome do nó a `{endereco, particoes}`, e cada partição se escreve `"<fonte>/p<i>"`.
  - Sem `nos`, a porta é um nó só com todas as partições, como até a spec 24.
- **Núcleo.**
  - `Ecossistema::abrir_parte` recebe o conjunto de partições locais. `abrir` continua abrindo todas.
  - O total de partições de cada fonte é o do mapa inteiro, para o roteamento por CRC-32 dar a mesma partição em
    qualquer nó.
  - `particao_do_acontecimento` diz a partição dona, ou a recusa, sem tocar partição. Tipo que o domínio não declara
    é `tipo_desconhecido`. Sem a âncora, a recusa é a que a decisão daria (permissão ou papéis ausentes); só se a
    decisão aceitasse, ela vira `ancora_ausente`. Tipo de fonte sem partições é `fonte_sem_particoes`.
- **Porta.**
  - O nó de entrada confere autor (P15) e propósito (P18). Depois divide o lote por nó dono e manda cada parte ao dono
    pela rota pública, com o token dos nós. A ordem das decisões volta a ser a do lote.
  - O token dos nós dispensa a conferência de autor e de propósito, e quem o usa nunca é levado adiante.
  - As chamadas a outro nó saem da thread da conexão. A thread do decisor nunca espera a rede (ROTEIRO, segunda etapa,
    decisão 3).
  - Um nó dono que não responde vira 503 com `{"erro", "no"}`. Se outras partes do lote foram decididas, elas ficam;
    quem chamou repete o lote com as mesmas chaves de idempotência (spec 09).

## Fora de escopo
- Pedidos ao dono e compensações de acordo que cruzam nós: ficam com a spec 26. Até lá, o encaminhador de um nó tenta
  de novo a cada volta e não entrega a outro nó.
- Vizinhança, avisos, inscrições e consulta em profundidade enxergam só as partições do nó: ficam com a spec 28.
- Mover partições entre nós e mudar o mapa com o ecossistema no ar.

## Plano
1. `nucleo/src/ecossistema.rs`: `abrir_parte`, `particao_do_acontecimento`, e erro em vez de pânico para partição
   ausente (C14, C15).
2. `porta/src/http.rs`: cliente que manda método, corpo e token, e devolve status e corpo.
3. `porta/src/nos.rs`: o mapa, a validação (C1, C2) e a partição dona de uma entidade ou de um acontecimento.
4. `porta/src/lib.rs` e `porta/src/decisor.rs`: abrir só as partições locais (C3), dividir e levar escritas, leituras e
   "por que" (C4–C10), 421 para o token dos nós (C11), 503 com o nó (C12, C13).
5. `nucleo/tests/parte.rs`, `porta/tests/nos.rs`.

## Perguntas em aberto
