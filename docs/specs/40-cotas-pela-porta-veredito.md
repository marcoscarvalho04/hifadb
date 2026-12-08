# Veredito — 40-cotas-pela-porta

Base: a spec e o diff `5c57138..24e979c`, e nada além deles. Os testes não foram executados: os veredictos de C1–C14
vêm da leitura do código e dos testes de `porta/tests/cotas.rs`.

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
- **C11** — atendido
- **C12** — atendido
- **C13** — atendido
- **C14** — atendido
- **C15** — não verificável

## Porquê

- **C1** — O ramo `("POST", "/cotas")` chama `quem.concedido(PROPOSITO_DAS_COTAS)?` antes de interpretar a ação e de
  mandar a ordem ao decisor, então a recusa sai sem mexer em nenhuma cota. `c1_sem_o_proposito_e_403` usa o token
  `t-estoque`, espera 403 e confere os saldos `[10, None]`.
- **C2** — `MexerCotas(Dividir)` chama `cotas::dividir`. `LerCotas` devolve cada nome de `cotas::nomes` com o valor dele,
  mais o `cotas::total`. `c2_dividir_conserva_o_total` espera os saldos pelo encaminhador, depois confere que os nomes
  são `nomes_em(PRODUTO, 2, 2)` e que o `total` é 10.
- **C3** — `Juntar` chama `cotas::juntar`. `c3_juntar_devolve_tudo_a_entidade` espera os saldos `[10, 0]`.
- **C4** — `Repor(minimo)` vem de `minimo` na consulta e chama `cotas::repor`. O teste deixa a cota 0 em 1 e a cota 1
  em 5, repõe com `minimo=3` e espera `[3, 3]` com o `total` em 6, o valor de antes.
- **C5** — `nas_cotas` manda a escrita a `cotas::escrever` quando a âncora tem efeito numa relação com cotas e outra
  cota tem saldo. O teste parte de `[1, 5]`, faz uma retirada de 3 (mais que a cota 0, menos que a cota 1), recebe 200
  e confere `[1, 2]`.
- **C6** — Partindo de `[5, 5]`, uma retirada de 6 dá 422 com `regra = estoque_nunca_negativo`, e os saldos continuam
  em `[5, 5]`.
- **C7** — A retirada com a chave `retirada-1`, aceita pela cota 1, é repetida. A segunda resposta traz o mesmo `id`, e
  os saldos continuam em `[1, 2]`.
- **C8** — Uma entidade sem outra cota com saldo não está dividida (`nas_cotas` devolve `None`) e segue no lote. O teste
  faz quatro retiradas sem dividir e confere `[6, None]`: a outra cota não foi tocada.
- **C9** — `onde_estao_as_cotas` responde 400 quando a relação não tem `cotas`. O teste usa `vendas` e espera 400.
- **C10** — `onde_estao_as_cotas` confere `mapa.local` para cada nome de `nomes_em` e responde 409 se algum estiver em
  outro nó, antes de qualquer ordem ao decisor. O decisor ainda confere de novo em `cotas_daqui`. O teste põe a cota 1
  no nó b, espera 409 e confere que a entidade continua em 10.
- **C11** — `em_outro_no` leva o pedido ao dono da partição da entidade. O teste manda `dividir` ao nó b, que não tem
  partição nenhuma, recebe 200 e espera `[5, 5]` no nó a.
- **C12** — `Quentes::contar` roda só para escritas de participantes e conta as decisões aceitas por (entidade da
  âncora, relação com cotas), em janelas de 1 s. O `/saude` traz `cotas.quentes` com `entidade`, `relacao` e
  `escritas_por_segundo` da última janela fechada que tem contagem `>= limiar`. O `limiar_de_cotas` vem da configuração
  e vale 500 se faltar. O teste usa limiar 5, faz 12 escritas, espera a entrada aparecer e confere que a taxa é `>= 5`.
- **C13** — O filtro `*n >= self.limiar` deixa de fora a entidade abaixo do limiar. O teste faz 2 escritas com limiar 5
  e lê o `/saude` por 2,5 s sem que o produto apareça.
- **C14** — `cotas::da_ancora` exige `r.cotas.is_some()`, então uma relação sem cotas nunca é contada. O teste faz 12
  escritas de `venda` (relação `vendas`, sem cotas) com limiar 5 e o produto nunca aparece.
- **C15** — O critério pede que `porta.rs`, `entre_nos.rs` e `agrupamento.rs` passem. Saber isso pede executar os
  testes, e o diff só mostra a mudança de compatibilidade em `porta/tests/comum.rs` (o campo `limiar_de_cotas: 500`).

## Execução como prova (ROTEIRO, decisão 5)

- **C15** — executado no HEAD da spec, com os ajustes abaixo:
  `cargo test -p porta --test cotas --test agrupamento --test porta --test entre_nos`, três vezes seguidas:
  ```
  test result: ok. 11 passed; 0 failed   (agrupamento)
  test result: ok. 14 passed; 0 failed   (cotas)
  test result: ok. 12 passed; 0 failed   (entre_nos)
  test result: ok. 15 passed; 0 failed   (porta)
  ```
  Numa rodada anterior, com a mesma combinação, `entre_nos` falhou em `c1_no_mudo_nao_segura_as_escritas_locais` e
  `c12_compensacao_chega_ao_dono_em_outro_no` (40 s). A falha não se repetiu em nove rodadas seguintes, nem na base
  (5c57138) nem no HEAD; fica registrada como intermitente, sem causa confirmada.
- **Suíte completa** antes dos ajustes: 367 testes, 0 falhas; `cargo fmt` e `clippy -D warnings` limpos.
- **Bug achado nos testes, antes do veredito:** o recebimento do repasse, escrito pelo encaminhador, passava pela
  escrita com cotas e caía em outra cota. `cotas::da_ancora` deixa de fora o repasse e o recebimento da relação.
- **Vazão local** (`medicao_final`, execuções intercaladas, escritas/s). Contra a base 5c57138, as seis primeiras
  deram mediana de 12.302 depois e 13.219 antes. Para tirar o custo onde não há cotas, o decisor só procura cotas se
  o domínio declara alguma, e a contagem das quentes só toma o lock com escrita em relação com cotas. Depois disso:
  - antes (5c57138): 12471, 11357, 12604 — mediana 12471;
  - depois: 12688, 12799, 13106 — mediana 12799.
  A diferença fica dentro do ruído desta máquina.
