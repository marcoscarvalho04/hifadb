# Veredito — 34-replica-com-espera-longa

Base: diff `47946a6..e0b96ad` limitado a `.`. Os testes não foram executados nesta verificação (a execução de
`cargo test` foi negada pelo ambiente); o veredito dos critérios de código vem da leitura do diff e dos testes nele.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — não verificável
- **C9** — atendido
- **C10** — atendido

## Por quê

**C1.** `Ordem::Fluxo` com `ate` e sem entradas vai para `fluxos_esperando` (`porta/src/decisor.rs`), e
`responder_esperas` o responde quando `total > desde`, com `self.fluxo(&pedido)`, que traz o trecho a partir de
`desde`. O teste `c1_pedido_que_espera_volta_com_a_primeira_entrada_nova` (`porta/tests/fluxo_com_espera.rs`) exige uma
entrada, `total = desde + 1`, e duração entre 300 ms e 1,5 s com `esperar=3000`.

**C2.** Em `responder_esperas`, `vencido` (`agora >= ate`) devolve `self.fluxo(&pedido)`, que retorna lista vazia e o
`total` da partição. `c2_sem_entrada_nova_volta_vazio_no_prazo` confere `entradas == []`, `total == 1` e duração entre
400 ms e 1,5 s. O diff não mostra o laço do decisor; que ele acorde no prazo sem ordem nova é suposto pelo teste.

**C3.** `/fluxo` faz `numero(pedido, "esperar", 0)?.min(ESPERA_MAXIMA_DO_FLUXO_MS)`, com a constante em 5.000
(`porta/src/lib.rs`). `c3_esperar_acima_de_5_s_e_limitado` pede 60.000 e exige duração entre 5 s e 7 s.

**C4.** Sem `esperar`, o padrão é 0 e `ate` fica `None`; o ramo de espera exige `ate.is_some_and(...)`, então a resposta
sai na hora. Os leitores da malha passam `ate: None` (`porta/src/malha.rs`). `c4_sem_esperar_responde_na_hora` exige
menos de 300 ms.

**C5.** `responder_esperas(todas)` responde todos os pedidos de fluxo quando `todas` é verdadeiro. A chamada com
`true` ao parar está fora do diff, mas `c5_parar_responde_os_pedidos_abertos` abre um pedido com `esperar=5000`, para a
porta e exige que ele volte em menos de 3 s.

**C6.** `replicar` cria um puxador por partição (`thread::scope` + `puxar`), cada um com `esperar=1000`, de modo que o
pedido aberto de uma partição sem escrita não segura a cópia da outra. `c6_particao_sem_escrita_nao_atrasa_a_copia_das_outras`
monta decisor com `replicas_exigidas = 1` e réplica, escreve só no `banco` (o `marketplace` fica sem escrita) e exige
cada escrita aceita em menos de 500 ms, abaixo do prazo de 1 s do pedido aberto.

**C7.** `Ordem::Replicar` com `papel.decidindo` verdadeiro é recusada com "este processo decide agora". Na troca,
`decidindo` é posto em verdadeiro antes de `parar_de_puxar`. O teste de unidade
`c7_quem_decide_nao_aplica_fluxo_de_outro_decisor` (`porta/src/decisor.rs`) confere a recusa. O plano punha C7 em
`porta/tests/fluxo_com_espera.rs`; ele ficou no módulo de testes do decisor, o que não muda o critério.

**C8.** O critério é que `porta/tests/replica.rs` e `porta/tests/replica_entre_nos.rs` passem. Nenhum dos dois mudou no
diff, e a troca mudou de forma (puxadores por partição, `em_dia`, olhada do arrendamento só com todos em dia). Sem
executar os testes, não há como afirmar que passam.

**C9.** `docs/medicoes/2026-12-07-final.md`, gerado por `medicao_final`, traz "Uma réplica exigida | 1.23 ms | 3.07 ms":
mediana abaixo de 5 ms.

**C10.** `docs/medicoes/2026-12-06-nuvem-4.md`, seção "Antes e depois da espera longa (spec 34)", traz a escrita
mandada ao nó B, que exige a cópia na réplica de outra VM: antes (spec 33) 13.74 ms / 18.09 ms, depois (spec 34)
5.18 ms / 11.29 ms, mediana e p99 lado a lado.

## Execução como prova (ROTEIRO, decisão 5)

- **C8:** `cargo test --workspace --offline` no commit a3ad20d passou: 317 testes, nenhuma falha.
  - `porta/tests/replica.rs`: 12 passaram, com a troca por vencimento, nada confirmado perdido e a numeração
    contínua.
  - `porta/tests/replica_entre_nos.rs`: 11 passaram.
  - `porta/tests/arrendamento_gcs.rs`: 7 passaram.
  - `clippy -D warnings`: limpo.
- **Na nuvem:** a rodada `2026-12-06-nuvem-4.md` repetiu a troca entre máquinas com os puxadores novos, nas mesmas
  conferências da spec 33.
  - Do nó B parar de responder à primeira escrita aceita: 5,0 s.
  - Valores de antes do desligamento lidos pelo nó A: 3 de 3.
  - A primeira escrita depois da troca ficou na posição 2704, a seguinte à última antes (2703).
  - No fim, o estado do Terraform voltou vazio, com 17 recursos destruídos.
- **C2 e C5, o código fora do diff:**
  - O laço do decisor acorda a cada 5 ms sem ordem nova (`recv_timeout(Duration::from_millis(5))` em `rodar`) e
    chama `responder_esperas` a cada volta, com `todas = parar`. É por aí que o pedido aberto volta no prazo (C2) e ao
    parar (C5).
  - Os testes C2 e C5 de `porta/tests/fluxo_com_espera.rs` passaram, com o pedido voltando entre 400 ms e 1,5 s, e em
    menos de 3 s depois de parar.
