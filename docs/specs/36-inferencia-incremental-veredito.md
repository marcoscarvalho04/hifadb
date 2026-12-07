# Veredito — 36-inferencia-incremental

Base: spec `docs/specs/36-inferencia-incremental.md` e `git diff b79b988..d36da4e -- .`. Nada foi executado: o pedido
para rodar os testes foi negado neste ambiente, então o veredito se apoia no código, nos testes e na medição registrada
no diff.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — não verificável

## Porquê

**C1.** `docs/medicoes/2026-12-07-final-3.md`, gerado por `medicao_final`, registra que uma entidade nova vira
entendimento, com 100.000 indexadas, em 3120.1 µs de mediana (rodada 2), com 3168.8 µs e 3144.2 µs nas outras duas
rodadas. Todas ficam abaixo de 10 ms. Antes eram 77191.5 µs. A medição diz ter sido feita no commit 7af62f8, dentro do
intervalo. Não refiz a medição.

**C2.** No novo `gravar`, um trecho só anexa ao diário a `Mudanca` dos itens sujos e regrava o estado apenas quando
`tamanho_do_diario > max(tamanho do estado.json, 1 MiB)`. O teste `spec36_c2_entidade_nova_acrescenta_pouco_ao_diretorio`
indexa 100.000 entidades e depois trata uma nova. Ele confere que o novo entendimento existe, que os bytes de
`estado.json` não mudaram e que o diário cresceu entre 0 e 4 KiB, sem chegar a 4 KiB.

**C3.** O estado é marcado como sujo onde os fatos mudam (`tratar`), onde os entendimentos mudam (compensação ou
promoção, `reavaliar`, inferência nova) e onde há esquecimento (fatos e esquecidos, mais os entendimentos descartados).
Ao abrir, o código lê `estado.json` e aplica o diário em ordem. O teste `spec36_c3_reaberto_tem_o_mesmo_estado` passa
por vários trechos (pares por CPF, endereço que casa e depois muda, promoção, compensação). Depois confere que os
`entendimentos_de` e o `mesma_que` são os mesmos antes e depois de `reabrir`.

**C4.** `aplicar_diario` para na primeira linha que não termina em `\n` ou que não é uma `Mudanca` válida, e corta o
arquivo até o último byte íntegro (`set_len` seguido de `sync_all`). A ordem do trecho é: `escrever_lote`, depois
`gravar` (com `sync_data`) e só então `Ok(lidas)`. O teste `spec36_c4_linha_cortada_e_descartada_e_o_trecho_volta`
anexa uma linha cortada sem confirmar a posição e reabre. Ele confere que o diário volta a terminar em `\n`, processa o
trecho de novo e compara com uma execução de referência sem corte.

**C5.** A condição de regravação segue o contrato, e `regravar_estado` grava `estado.json` de forma atômica antes de
truncar o diário. O teste `spec36_c5_diario_grande_e_regravado_no_estado` usa um trecho de 20.000 entidades. Ele confere
que `estado.json` passa de 1 MiB e que o diário fica com 0 bytes. Depois trata mais um trecho, reabre e confere que o
estado é o mesmo.

**C6.** Cada linha traz o valor final do que mudou: fatos com insert ou remove, entendimentos inteiros com insert,
esquecidos com união. Reaplicar em ordem linhas que já estão no estado deixa cada chave com o valor da última linha que
a tocou, que é o valor gravado. O teste `spec36_c6_parar_entre_regravar_e_esvaziar_da_o_mesmo_estado` regrava o estado,
devolve as linhas antigas ao diário, reabre e compara.

**C7.** A estrutura `Estado` e o formato de `estado.json` não mudaram, e a ausência do diário é tratada como diário
vazio (`File::open` falha e devolve `Ok(0)`). O teste `spec36_c7_diretorio_so_com_estado_json_abre_igual` regrava o
estado, apaga `diario.jsonl`, reabre e compara.

**C8.** O critério pede que os testes de `nucleo/tests/inferencia.rs` e `cofre/tests/cofre.rs` passem. Não foi possível
executá-los, porque a execução foi negada, e o diff não traz nenhum registro de execução. Isso não dá para decidir só
lendo o código. O plano também previa os testes de C2 a C7 em `nucleo/tests/inferencia_incremental.rs`, mas eles foram
postos em `nucleo/tests/inferencia.rs`, e por isso também dependem deste critério.

## Execução como prova (ROTEIRO, decisão 5)

- **C8:**
  - `cargo test -p nucleo --test inferencia` deu 24 de 24: os 18 da spec 19 e os 6 da spec 36 (C2–C7).
  - `cargo test -p cofre` deu 17 de 17, com os testes de esquecimento, que passam pelo `descartar` do inferidor.
  - A suíte inteira, no commit f535fef, deu 329 testes, nenhuma falha, e `clippy -D warnings` limpo.
- **C2–C7, o que os testes pegam no código de antes:** em b79b988, eles não compilam, porque `regravar_estado` e o
  diário não existem. O C2 foi reescrito antes do veredito para conferir que `estado.json` não muda. Na primeira
  versão, ele media o crescimento do diretório, e isso não distingue regravar de anexar.
- **O plano** previa os testes em `nucleo/tests/inferencia_incremental.rs`. Eles ficaram em `nucleo/tests/inferencia.rs`,
  com o prefixo `spec36_`, para usar o `Mundo` da spec 19 sem copiá-lo.
