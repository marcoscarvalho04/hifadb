# 15-acordos-entre-fontes

## Intenção
Uma operação que atravessa fontes vira um acordo testemunhado em Rust: o cartório lê os registros das partes, deriva a situação de cada acordo (em andamento, confirmado, desfeito, divergente) e a grava como estado da sua própria fonte, pede às partes a compensação declarada quando o acordo se desfaz, e nunca escreve no estado de ninguém (MODELO 12.4, 12.6, 12.8; MANIFESTO P24).

## Depende de
14-compromisso-interno

## Critérios
- [ ] **C1** `[dominio]` — O domínio declara modelos de acordo em `"acordos"`; um passo de tipo desconhecido falha ao carregar.
- [ ] **C2** `[dominio]` — Uma entrada aceita com chave `<acordo>/<passo>` do tipo declarado para o passo é testemunhada, e o acordo fica `em_andamento`.
- [ ] **C3** `[dominio]` — Com todos os passos testemunhados, `ler(<acordo>, "situacao_do_acordo")` devolve `confirmado`.
- [ ] **C4** `[dominio]` — Um passo testemunhado como recusado (`Cartorio::testemunhar_recusa`) deixa o acordo `desfeito`.
- [ ] **C5** `[dominio]` — Uma entrada de tipo declarado em `desfeito_por` de um passo, sobre a mesma entidade do passo, deixa o acordo `desfeito`.
- [ ] **C6** `[dominio]` — Um passo aceito depois de o acordo estar desfeito deixa o acordo `divergente`.
- [ ] **C7** `[seguranca]` — Toda entrada escrita pelo cartório é da fonte `cartorio` ou é um pedido de compensação com autor `fonte:cartorio`, decidido pelas regras do dono.
- [ ] **C8** `[dominio]` — A situação só é gravada quando muda: reprocessar o fluxo não grava situação repetida.
- [ ] **C9** `[dominio]` — `em_andamento_ha_mais_de(ms)` lista os acordos em andamento cujo primeiro passo é mais antigo que `ms` em relação ao último instante visto.
- [ ] **C10** `[dominio]` — Ao ficar desfeito, o cartório pede às partes os acontecimentos de `ao_desfazer` do modelo; o pedido do marketplace é compensado por um cancelamento.
- [ ] **C11** `[persistencia]` — Depois de reabrir o ecossistema e o cartório, os acordos e seus passos continuam conhecidos, e a situação segue derivada sem reler o registro desde o início.
- [ ] **C12** `[seguranca]` — Uma compensação que o dono não permite é recusada pelo dono, e a situação do acordo não muda por isso.

## Contrato técnico
- Declaração: `"acordos": {"<modelo>": {"passos": [{"nome", "tipo", "objeto": <papel>, "desfeito_por": [tipos]}], "ao_desfazer": [{"tipo", "papeis": {papel: "<passo>.<papel>"}, "dados": {...}, "proposito"}]}}`.
- A identidade de um acordo é `acordo:<modelo>:<id>`; o passo vem da chave de idempotência `<modelo>:<id>/<passo>` (MODELO 12.5).
- A situação é estado da fonte `cartorio` (relação `situacao_do_acordo`, tipo `testemunho`), acrescentados ao domínio ao carregar quando há `acordos`. O ecossistema precisa ter a fonte `cartorio`.
- `nucleo/src/cartorio.rs`, leitor `cartorio`; o estado dos acordos é gravado por troca atômica em `<diretório>/cartorio/acordos.json` antes de confirmar a posição do leitor.

## Fora de escopo
- Negociação e versionamento de modelos de acordo entre as partes (MODELO 15.2): o modelo é declarado no domínio.
- Conciliação com visão externa de uma parte fora do ecossistema: as partes aqui escrevem no mesmo ecossistema.

## Plano
1. `nucleo/src/dominio.rs`: `acordos`, validação, relação e tipo do cartório (C1).
2. `nucleo/src/cartorio.rs`: testemunho pelo fluxo, situação, compensação, estado gravado (C2–C12).
3. `nucleo/tests/cartorio.rs`, com o domínio da compra.

## Perguntas em aberto
