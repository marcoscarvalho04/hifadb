# Veredito — 48-buscar-perto-e-varias-origens

Base: spec e diff `f85ccbb..83b4bad`. Nenhum teste foi executado nesta verificação.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — não verificável
- **C8** — atendido
- **C9** — atendido
- **C10** — não verificável
- **C11** — atendido
- **C12** — não atendido

## Porquê

- **C1** — `Vizinhanca::junto_de` monta o conjunto dos acontecimentos que citam `com` e aceita a entidade que tem uma
  ligação num deles. `Busca::buscar_onde` descarta quem o predicado recusa. `c1_so_as_ligadas_a_com` mostra que
  `proposicao:A` acha só `votacao:1` e `proposicao:B` acha só `votacao:2`, que têm a mesma descrição.
- **C2** — Quando o conjunto de `com` está vazio, o predicado devolve falso (`!de_com.is_empty() && ...`).
  `c2_com_sem_ligacoes_nao_acha_nada` cobre o caso com `proposicao:Z`.
- **C3** — `permitida` filtra pela sensibilidade tanto as ligações de `com` quanto as da entidade.
  `c3_acontecimento_sensivel_nao_liga` mostra que, com `consultar`, `votacao:3` (ligada a A só por `segredo`/saude)
  não aparece, e que com `medico` aparece.
- **C4** — `!aceita(&chave.0)` vem antes do `continue`, e portanto antes de qualquer contagem para `maximo`/`cortado`.
  `c4_maximo_conta_so_os_que_passaram` mostra `cortado` verdadeiro com 2 aceitas e máximo 1, e falso com 1 aceita e
  máximo 1.
- **C5** — `Buscado.com` é lido de `consulta.get("com")`. Em `leitores.rs`, `Some(com)` usa `buscar_onde` com
  `junto_de`, na mesma thread dos leitores, como pede o contrato. `spec48_c5_c9_...` faz `GET /buscar?...&com=cliente:1`
  e recebe 200 com o achado.
- **C6** — `origem` e `origens` são deduplicadas numa lista, que entra inteira em `entidades` com salto 0 e passa a ser
  a `fronteira` inicial. No teste `c6_c7_...`, as duas votações ficam no salto 0 e `deputado:a` e `deputado:c`, cada
  um alcançável por uma só delas, aparecem.
- **C7** — O critério pede um acontecimento que cite duas das origens. Nenhum teste monta esse caso. Com origens
  `votacao:1`/`votacao:2` e `deputado:a`/`deputado:b`, cada voto cita uma única origem, e as contagens (4 e 3) dão
  certo mesmo sem deduplicação. A deduplicação ficaria no `HashSet` `atravessados`, cujo uso está fora do diff. Por
  isso não dá para confirmar, só com o diff, que esse acontecimento é listado e contado em grupo uma vez só.
- **C8** — Cada origem sem ligação permitida pelo propósito vai para `origens_sem_ligacoes`, e
  `origem_sem_ligacoes = len == origens.len()`. O campo aparece no JSON (`resultado_json`). `c8_origens_sem_ligacoes`
  cobre o caso de uma origem sem ligações (lista `["votacao:9"]`, flag falsa) e o de todas sem ligações (flag
  verdadeira). O teste da porta confere `["cliente:9"]`.
- **C9** — `PedidoDeTravessia.origem` virou `Option` e `origens` tem `#[serde(default)]`. Sem nenhum dos dois, a
  resposta é `400 "falta a origem"`. O teste da porta faz um POST só com `origens` (200) e outro sem nenhuma das duas
  (400). O caso com as duas juntas é tratado pelo código (`chain`), mas não é testado.
- **C10** — `test_spec48_c10_varias_origens_numa_chamada` existe e afirma contagem 4 para cada um dos dois deputados
  numa chamada. Esta verificação não o executou, e o helper `atravessar(porta, origens=...)` está fora do diff, então
  não se vê se ele repassa `origens`. Há ainda uma ambiguidade: se o recorte tiver mais de dois deputados com quatro
  votos, o teste pega os dois primeiros em ordem e não "os dois" da spec.
- **C11** — `buscar` ganhou `com` no `input_schema` e `atravessar` ganhou `origens`. `origem` saiu de `required`, e
  `_executar` repassa os dois campos. O texto de sistema (`agente.py`) manda usar `origens` "em vez de uma chamada por
  entidade" e `buscar` com `com`. `test_spec48_c11_com_e_origens_expostos` confere isso.
- **C12** — O diff não traz `docs/medicoes/2026-12-08-agente-3.md` e não muda nenhum arquivo em `docs/medicoes/`.

## Execução como prova (ROTEIRO, decisão 5)

- `cargo test -p nucleo --test busca_perto`: 7 passaram; `cargo test -p porta --test busca`: 8 passaram. Suíte Rust
  inteira verde, com `cargo clippy -D warnings`; suíte Python: 111 passaram.
- Depois deste veredito (C7): `c7_acontecimento_que_cita_duas_origens_conta_uma_vez` atravessa de `votacao:1` e
  `deputado:a`; o voto de a na votação 1 cita as duas, e sai listado, com detalhe, e contado em grupo uma vez só.
- C9, depois do veredito: `spec48_c9_origem_e_origens_juntas` manda `origem` e `origens` com repetição, e a travessia
  parte das duas entidades uma vez cada.
- C10, rodado: `tests/test_camara.py::test_spec48_c10_varias_origens_numa_chamada` passou. O helper `atravessar` do
  arquivo repassa os campos como estão (`**pedido`). O teste usa os dois primeiros, em ordem, dos deputados com quatro
  votos no recorte.
- C12, rodado depois do commit: `avaliar.py --rodada 2026-12-08-4 --anterior 2026-12-08-3` escreveu
  `docs/medicoes/2026-12-08-agente-3.md` (25/25 nas duas bases; 2,6 chamadas por pergunta no ecossistema).
