# 48-buscar-perto-e-varias-origens

## Intenção
Duas operações da porta passam a receber o resultado de outra sem o agente carregar uma chamada por entidade: a busca
por palavra se restringe ao que está ligado a uma entidade, e a travessia parte de várias entidades de uma vez.

## Depende de
47-segunda-avaliacao

## Critérios
- [ ] **C1** `[nucleo]` — Com `com: <entidade>`, a busca só acha entidades que aparecem num acontecimento junto dela:
  `buscar("primeiro turno", com: proposicao:P)` acha a votação da proposição P e não a de outra proposição com a mesma
  descrição.
- [ ] **C2** `[nucleo]` — Com `com` de uma entidade que nenhum acontecimento cita, a busca não acha nada.
- [ ] **C3** `[privacidade]` — Um acontecimento de sensibilidade que o propósito não alcança não liga a entidade a
  `com`: por ele, ela não é achada.
- [ ] **C4** `[nucleo]` — O `maximo` e o `cortado` da busca contam só os achados que passaram por `com`.
- [ ] **C5** `[porta]` — `GET /buscar` aceita `com`.
- [ ] **C6** `[nucleo]` — Uma travessia com `origens` parte de todas elas no salto 0 e alcança o que é alcançável de
  qualquer uma.
- [ ] **C7** `[nucleo]` — Com várias origens, um acontecimento que cita duas delas é atravessado, listado e contado em
  grupo uma vez só.
- [ ] **C8** `[nucleo]` — A resposta traz `origens_sem_ligacoes`, as origens que nenhum acontecimento alcançável pelo
  propósito cita; `origem_sem_ligacoes` é verdadeiro só quando todas estão nela.
- [ ] **C9** `[porta]` — `POST /atravessar` aceita `origens` (lista) com ou sem `origem`; sem nenhuma das duas, é
  recusado com 400.
- [ ] **C10** `[dados]` — No nó carregado com o recorte de `tests/dados/camara/`, uma travessia com `origens` nos dois
  deputados do recorte que votaram nas quatro votações, `tipos: [voto_registrado]` e `agrupar_por: papel:deputado`,
  traz a contagem de votos de cada um numa chamada.
- [ ] **C11** `[agente]` — As ferramentas `buscar` e `atravessar` do agente expõem `com` e `origens`, e o texto de
  sistema diz para usá-las em vez de uma chamada por entidade.
- [ ] **C12** `[medicao]` — `docs/medicoes/2026-12-08-agente-3.md` traz a rodada das 25 perguntas nas duas bases, com a
  coluna da rodada `2026-12-08-3`.

## Contrato técnico
- `com` na busca é resolvido pela vizinhança, sem ler entradas: a entidade passa se uma ligação dela, alcançável pelo
  propósito, está num acontecimento que também cita `com`, alcançável pelo propósito. A busca e a vizinhança ficam na
  mesma thread dos leitores da porta.
- `Travessia::origem` continua; `Travessia::origens` acrescenta origens. A ordem dos atravessados é por salto e, no
  salto 0, pela ordem das origens.

## Fora de escopo
- Filtro da busca pelo valor de outra relação (data, por exemplo): `com` cobre os casos medidos.
- Consulta composta (o resultado de um passo como entrada do seguinte dentro da porta).

## Plano
1. `nucleo/src/busca.rs`: `buscar_onde` com o predicado de entidade; `nucleo/tests/busca.rs` (C1–C4 com a vizinhança).
2. `nucleo/src/consulta.rs`: `origens` e `origens_sem_ligacoes`; `nucleo/tests/travessia_seletiva.rs` (C6–C8).
3. `porta/src/leitores.rs`, `porta/src/lib.rs`: `com` em `/buscar`, `origens` em `/atravessar`; `porta/tests/busca.rs`
   (C5, C9).
4. `exemplos/camara/ferramentas.py`, `agente.py`; `tests/test_camara.py` (C10), `tests/test_agente_camara.py` (C11).
5. Rodar a avaliação (C12).

## Perguntas em aberto
