# 49-grupos-primeiro-e-filtro-por-dado

## Intenção
Quem agrupa recebe os grupos sem o peso das listas, e quem quer só certos acontecimentos (os votos "Sim", os que não
seguiram a orientação) os pede pelo valor de um dado, em vez de paginar tudo com detalhe.

## Depende de
48-buscar-perto-e-varias-origens

## Critérios
- [ ] **C1** `[nucleo]` — Com `onde: {<dado>: <valor>}`, a travessia só atravessa acontecimentos em que o dado tem esse
  valor (`Valor::chave`); acontecimento sem o dado não passa.
- [ ] **C2** `[nucleo]` — Com `exceto: {<dado>: <valor>}`, só atravessa acontecimentos em que o dado existe e tem outro
  valor.
- [ ] **C3** `[nucleo]` — Um acontecimento barrado por `onde` ou `exceto` não é listado, não conta em grupo e não leva
  às entidades que só ele cita.
- [ ] **C4** `[nucleo]` — A resposta traz `atravessados`: quantos acontecimentos passaram pelos filtros, também os fora
  da página.
- [ ] **C5** `[porta]` — No JSON de `/atravessar`, `grupos` vem antes de `entidades`, `acontecimentos` e `detalhe`.
- [ ] **C6** `[porta]` — Com `agrupar_por` e sem `listar`, a resposta não traz `entidades`, `acontecimentos` nem
  `detalhe`.
- [ ] **C7** `[porta]` — Com `agrupar_por` e `listar: true`, as listas vêm como sem agrupamento.
- [ ] **C8** `[porta]` — `onde` ou `exceto` que não seja um objeto de textos é recusado com 400.
- [ ] **C9** `[dados]` — No nó carregado com o recorte de `tests/dados/camara/`, de `votacao:2432975-44` com
  `tipos: [voto_registrado]`, `onde: {voto: Sim}` e `agrupar_por: papel:deputado`, `atravessados` é o número de votos
  Sim da votação no recorte.
- [ ] **C10** `[agente]` — A ferramenta `atravessar` expõe `onde`, `exceto` e `listar`, e o texto de sistema diz que,
  agrupando, as listas só vêm com `listar`.
- [ ] **C11** `[medicao]` — `docs/medicoes/2026-12-08-agente-4.md` traz a rodada das 25 perguntas nas duas bases, com a
  coluna da rodada `2026-12-08-4`.

## Contrato técnico
- `onde` e `exceto` são mapas de dado para texto; vários pares valem juntos (todos têm de passar).
- O filtro por dado roda depois de ler a entrada (o dado está nela); `tipos` e `com` continuam antes, pela vizinhança.
- Sem `agrupar_por`, a resposta continua com as listas, como antes.

## Fora de escopo
- Comparar um dado com outro acontecimento (voto contra a orientação numa operação só): o agente lê a orientação e
  filtra com `exceto`.
- Faixas e desigualdades em dados numéricos.

## Plano
1. `nucleo/src/consulta.rs`: `onde`, `exceto`, `atravessados`; `nucleo/tests/travessia_seletiva.rs` (C1–C4).
2. `porta/src/lib.rs`: os campos, a ordem do JSON, `listar` e o 400; `porta/tests/busca.rs` (C5–C8).
3. `exemplos/camara/ferramentas.py`, `agente.py`; `tests/test_camara.py` (C9), `tests/test_agente_camara.py` (C10).
4. Rodar a avaliação (C11).

## Perguntas em aberto
