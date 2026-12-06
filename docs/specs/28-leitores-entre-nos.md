# 28-leitores-entre-nos

## Intenção
A vizinhança e os avisos de cada nó leem o fluxo de todas as partições do ecossistema, não só das partições do nó
(ARQUITETURA 5 e 6; P14). Assim, uma travessia ou um inscrito em qualquer nó enxerga o ecossistema inteiro. Um nó
parado ou mudo atrasa o que vem dele, mas não para o resto.

## Depende de
27-containers

## Critérios
- [ ] **C1** `[dominio]` — Uma travessia mandada ao nó A chega a uma entidade citada só num acontecimento gravado no nó B.
- [ ] **C2** `[dominio]` — Com `detalhe`, essa travessia traz a entrada do acontecimento gravado no nó B.
- [ ] **C3** `[dominio]` — O frescor dessa travessia tem uma marca para a partição do nó A e outra para a do nó B.
- [ ] **C4** `[dominio]` — Um participante inscrito no nó A recebe o aviso de uma mudança gravada numa partição do nó B.
- [ ] **C5** `[performance]` — Um `/avisos?esperar` aberto no nó A antes da mudança no nó B volta com o aviso antes do prazo pedido.
- [ ] **C6** `[persistencia]` — O inscrito no nó A recebe o aviso de uma mudança gravada no nó B enquanto o nó A estava parado.
- [ ] **C7** `[dominio]` — Com o nó B parado, um inscrito no nó A continua recebendo os avisos de mudanças gravadas no nó A.
- [ ] **C8** `[performance]` — Com o nó B aceitando conexão e nunca respondendo, `/atravessar` mandado ao nó A volta em menos de 2 s.
- [ ] **C9** `[performance]` — Com o nó B aceitando conexão e nunca respondendo, uma escrita mandada ao nó A para uma partição dele volta aceita em menos de 1 s.

## Contrato técnico
- **Núcleo.**
  - `Vizinhanca`, `Avisos` e `atravessar` recebem qualquer `Vista`.
  - `Vista::entrada(id)` lê uma entrada pelo id. A versão padrão usa `trecho`, e `Ecossistema` usa o índice dele.
- **Porta.**
  - A thread `leitores` é dona da vizinhança e dos avisos. Ela atende `/atravessar`, `/inscrever` e `/avisos`, e
    anda a cada 50 ms sobre uma `Malha` com todas as partições do mapa.
  - A thread do decisor fica só com as escritas, as leituras de estado, o fluxo, a réplica e os prazos.
  - Na `Malha`, um nó que não responde em 1 s, ou que responde 503, fica em recuo por 5 s. Durante o recuo, as
    partições dele não têm nada novo (o leitor fica na posição delas e segue com as outras). `total` delas é erro,
    e por isso ficam fora do atraso.
  - Inscrições e caixas de avisos são do nó onde o participante se inscreveu.
  - Cada nó guarda a vizinhança do ecossistema inteiro. É uma decisão sem gate: o sentido de volta não fica só na
    partição da entidade (ARQUITETURA 6), e a memória da vizinhança cresce com o ecossistema, não com o nó.

## Fora de escopo
- Dividir a vizinhança por nó, com a travessia saltando entre nós.
- Leitores de análise (colunar) e inferência entre nós: continuam usáveis como biblioteca sobre um `Ecossistema`.
- Avisos de um inscrito entregues em mais de um nó.

## Plano
1. `nucleo/src/vista.rs` (`entrada`), `vizinhanca.rs`, `avisos.rs`, `consulta.rs`: genéricos sobre `Vista`.
2. `porta/src/leitores.rs`: a thread, com as leituras que atende.
3. `porta/src/decisor.rs` e `lib.rs`: tirar vizinhança e avisos do decisor; as rotas vão aos leitores; `/saude` junta
   os atrasos.
4. `porta/src/malha.rs`: o recuo de nó fora do ar (C7–C9).
5. `porta/tests/leitores_entre_nos.rs`.

## Perguntas em aberto
