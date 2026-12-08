# Veredito — 39-medir-agrupamento

Base: spec `docs/specs/39-medir-agrupamento.md` e o diff `6079a03..4e6b00f`. Execução em `4e6b00f`:
`cargo test -p porta --test agrupamento --test porta --test entre_nos` → agrupamento 9/9, entre_nos 12/12, porta 15/15.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido

## Porquê

- **C1**: `Agrupamento::json` devolve `aceitas`, `numa_particao`, `fracao` (`None` com zero aceitas) e `meta`
  (`META_DO_AGRUPAMENTO = 0.9`); o `/saude` recebe o bloco em `saude["agrupamento"]`. `c1_sem_escritas_a_fracao_e_nula`
  confere os quatro valores e passa.
- **C2**: `particoes_dos_pedidos` devolve lista vazia para um tipo sem pedidos, e `all` sobre lista vazia é verdadeiro,
  então soma a `aceitas` e a `numa_particao`. `c2_tipo_sem_pedidos_e_numa_particao` (abastecimento) confere (1, 1).
- **C3**: o pedido a `reserva_de_estoque` resolve para a partição do produto, diferente da do pedido, e a comparação
  falha. `c3_pedido_a_outra_particao_nao_e_numa_particao` confere (1, 0) com um produto escolhido em outra partição.
- **C4**: `c4_pedido_a_mesma_particao_e_numa_particao` primeiro afirma que `produto:9@pedido:1` cai na partição de
  `pedido:1` e depois confere (1, 1).
- **C5**: `Decisao::Recusada` não toca `aceitas`. `c5_recusada_nao_conta` provoca a recusa pelo invariante (422) e
  confere `aceitas` 0.
- **C6**: o braço `Decisao::Recusada(recusa) if recusa.regra == "particao_unica"` soma a
  `recusadas_por_particao_unica`. `c6_recusa_por_particao_unica_e_contada` usa um tipo `transferencia` com efeito
  sobre entidade de outra partição, confere `regra == "particao_unica"`, o contador em 1 e `aceitas` em 0.
- **C7**: a contagem só ocorre em `escrever` quando `quem` é `Quem::Participante`. `c7_escritas_do_encaminhador_nao_contam`
  espera o encaminhador gravar a reserva e a confirmação (estoque 4, `confirmado_por` preenchido) e confere `aceitas` 2,
  só as duas escritas do participante.
- **C8**: a escrita levada a outro nó chega como `Quem::No` e não é contada. `c8_escrita_levada_conta_so_onde_foi_escrita`
  monta dois nós, cada um com uma partição, escreve em `a` um abastecimento cujo dono é `b`, confirma que o estoque
  chegou a `b` e confere `aceitas` 1 em `a` e 0 em `b`.
- **C9**: `abaixo_da_meta` é `fracao.is_some_and(|f| f < 0.9)`. `c9_fracao_e_abaixo_da_meta` confere 0.5/verdadeiro
  (abastecimento + pedido a outra partição) e 1.0/falso (dois abastecimentos).
- **C10**: `porta/tests/porta.rs` (15) e `porta/tests/entre_nos.rs` (12) passam. A mudança em `entre_nos.rs` só move
  `un`, `permissao` e `dominio_da_loja` para `varios_nos/mod.rs`, já importado por ele.

## Observação sobre o contrato técnico (fora dos critérios)

O contrato diz que "pedido a outra fonte conta como outra partição". `particoes_dos_pedidos` descarta (via
`filter_map`) o pedido cuja fonte não tem total no mapa ou tem total 0, e o pedido sem a entidade do papel de origem;
nesses casos a escrita conta como numa partição só. Nenhum critério nem teste exercita pedido a outra fonte, então o
comportamento nesse caso não está coberto. A contagem na rota `/lote` também não é exercitada diretamente pelos testes;
pelo diff ela depende de `/lote` passar pela mesma função `escrever`, o que não foi verificado aqui.

## Execução como prova (ROTEIRO, decisão 5)

As duas ressalvas do veredito foram corrigidas depois dele:

- **Pedido a outra fonte e pedido de partição que não se sabe.** `particoes_dos_pedidos` passou a devolver `None` para
  o pedido cuja partição não se calcula, e a contagem só soma a `numa_particao` quando todo pedido é `Some` da partição
  da âncora. O contrato técnico da spec diz isso agora. Teste novo: `c3_pedido_a_outra_fonte_nao_e_numa_particao`.
- **`/lote`.** Teste novo: `c9_lote_conta_cada_escrita`, duas escritas por `/lote`, `aceitas` 2 e `fracao` 1.

Saída de `cargo test -p porta --test agrupamento`, com as correções:

```
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.32s
```
