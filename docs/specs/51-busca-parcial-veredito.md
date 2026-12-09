# Veredito — 51-busca-parcial

Diff avaliado: `9c8c938..2d9dfa9`, limitado a `.`. Nada foi executado; o julgamento vem do código e dos testes do diff.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — não atendido

## Por quê

**C1.** Em `nucleo/src/busca.rs`, o caminho completo roda primeiro e só cruza os conjuntos quando toda palavra pedida existe
no índice. Os achados saem com `Vec::new()` em `faltaram`, e o parcial só roda se `casados.is_empty()`. O teste
`spec51_c1_c2_...` busca "emenda aglutinativa" e confere um achado só, com `faltaram` vazio.

**C2.** Quando não há nenhum completo e `pedidas.len() > 1`, os candidatos vêm da união dos conjuntos das palavras que
existem. Cada um leva em `faltaram` as palavras pedidas que não estão em `vigente.palavras`. A chave `Ordem` começa por
`faltaram.len()`. O teste confere que ANA (faltam 3) vem antes de BIA (faltam 4) e que as palavras que faltaram são essas.

**C3.** Com uma palavra ausente, `conjuntos` fica vazio. O caminho completo não roda (0 ≠ 1) e o parcial também não
(`pedidas.len() > 1` é falso), então a busca volta vazia. O teste `spec51_c3_...` confere isso.

**C4.** O fechamento `passa` reúne `relacao`, a sensibilidade alcançada pelo propósito e `aceita` (que implementa `com`), e
vale nos dois caminhos. `maximo` corta os dois do mesmo jeito, com `take(maximo)` e `cortado`. O teste `spec51_c4_...`
cobre `maximo`/`cortado`, `relacao` e um propósito inexistente. Ressalva: nenhum teste exercita `com` no parcial, nem um
propósito que exista mas não alcance a sensibilidade do valor. O critério fica atendido pelo código.

**C5.** Em `porta/src/lib.rs`, `/buscar` devolve `"parcial": achados.iter().any(|a| !a.faltaram.is_empty())`. O teste
`spec51_c5_c6_...` confere `false` para "acacio favacho" e `true` para "acacio souza". O teste antigo `c7_...` também foi
atualizado para esperar `"parcial": false`.

**C6.** `faltaram` tem `#[serde(skip_serializing_if = "Vec::is_empty")]`. O teste confere que o campo não aparece num
achado completo e aparece, como `["souza"]`, nos parciais.

**C7.** `tests/test_camara.py::test_spec51_c7_...` pega as duas primeiras palavras de uma descrição do recorte, junta
"zzzpalavraausente" e busca com `relacao="descricao_da_votacao"`. Ele espera que o primeiro achado tenha
`faltaram == ["zzzpalavraausente"]`. Pela ordem do núcleo (menos palavras faltando primeiro), a votação de onde vieram as
duas palavras tem só a ausente faltando e vem na frente. O teste não foi rodado aqui.

**C8.** Em `exemplos/camara/ferramentas.py`, a descrição de `buscar` cita `parcial: true` e `faltaram`. Em
`exemplos/camara/agente.py`, o texto de sistema diz para usar o que vem em `faltaram` "em vez de tentar palavras às
cegas". `tests/test_agente_camara.py::test_spec51_c8_...` confere os dois.

**C9.** O diff não cria nem altera `docs/medicoes/2026-12-09-agente-5.md`. Falta a rodada das 25 perguntas nas duas bases.

## Execução como prova (ROTEIRO, decisão 5)

- Depois do veredito, dois testes novos cobrem o C4:
  - `spec51_c4_parcial_respeita_com`: o parcial com `com` traz só a votação ligada à proposição;
  - `spec51_c4_parcial_respeita_a_sensibilidade`: `consultar` não acha o valor de saúde no parcial, e `medico` acha,
    com a palavra que faltou.
- `cargo test -p nucleo --test busca --test busca_perto`: 11 e 8 passaram. A suíte Rust inteira passou, com
  `cargo clippy -D warnings`.
- Suíte Python: 116 passaram, inclusive `test_spec51_c7_descricao_sem_a_sigla_volta_parcial` (C7) e
  `test_spec51_c8_parcial_exposto_ao_agente` (C8).
- C9, rodado: `avaliar.py --rodada 2026-12-08-5b --anterior 2026-12-08-5` escreveu
  `docs/medicoes/2026-12-09-agente-5.md`. Deu 25/25 nas duas bases; no ecossistema, 1,7 chamadas por pergunta, contra
  2,2 do SQLite.
