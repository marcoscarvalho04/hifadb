# 10-indices-em-memoria

## Intenção
Ler o histórico (`ler_em`) deixa de reler e reinterpretar índices do disco a cada chamada: os índices dos segmentos fechados usados há pouco ficam em memória, com limite, e um segmento cujas mudanças são todas posteriores ao instante pedido nem é consultado (ARQUITETURA 12, item 2 do que os números pedem).

## Depende de
09-escrita-em-lote

## Critérios
- [ ] **C1** `[dominio]` — Os testes existentes de `cargo test` passam, nos dois modos da conformidade.
- [ ] **C2** `[performance]` — Duas chamadas seguidas de `ler_em` que precisam do mesmo segmento fechado leem o índice dele do disco uma vez só, contado por `Particao::indices_lidos()`.
- [ ] **C3** `[performance]` — O índice de um segmento fechado agora mesmo entra em memória sem ser lido do disco: logo depois do fechamento, `ler_em` nele não aumenta `indices_lidos()`.
- [ ] **C4** `[performance]` — Um segmento cuja faixa de instantes já é conhecida e começa depois do instante pedido não tem o índice lido por `ler_em`.
- [ ] **C5** `[performance]` — `Opcoes::indices_em_memoria` limita quantos índices ficam em memória, com padrão 64.
- [ ] **C6** `[performance]` — Depois de `ler_em` precisar de mais segmentos distintos que o limite, `Particao::memoria().indices` não passa do limite.
- [ ] **C7** `[persistencia]` — Um índice que saiu da memória por limite é lido de novo do disco quando volta a ser preciso, e `ler_em` devolve o mesmo valor de antes.
- [ ] **C8** `[performance]` — Abrir uma partição com fotografia continua lendo no máximo um índice do disco.
- [ ] **C9** `[performance]` — No relatório de `examples/medir.rs`, a mediana de `ler_em` com 1 milhão de entradas fica abaixo de 50 ms.
- [ ] **C10** `[performance]` — `ARQUITETURA.md`, seção 12, mostra a medição nova de `ler_em`.

## Contrato técnico
- O cache é por partição e fica em `Segmentos`; a política de saída é a do uso menos recente.
- A faixa de instantes de um segmento (menor e maior instante entre as mudanças do índice) é aprendida quando o índice é carregado ou o segmento é fechado, e continua em memória depois de o índice sair do cache: ela custa dois números por segmento.
- `Particao::abrir` passa a receber `Opcoes` no lugar do limite de segmento.
- O formato dos arquivos não muda.

## Fora de escopo
- Faixas de instantes gravadas em disco ou na fotografia: depois de reabrir, a faixa de um segmento é aprendida no primeiro uso.
- Índice binário no lugar de JSON: a medição dirá se ainda é preciso.

## Plano
1. `nucleo/src/segmentos.rs`: cache com limite, faixas, contador de índices lidos; `fechar` põe o índice novo no cache.
2. `nucleo/src/ecossistema.rs` e `particao.rs`: `Opcoes::indices_em_memoria`, `Particao::abrir` com `Opcoes`, `indices_lidos()`, `Memoria::indices`.
3. `nucleo/tests/indices.rs`: C2–C8.
4. `nucleo/examples/medir.rs`, `docs/medicoes/`, `ARQUITETURA.md` (C9, C10).

## Perguntas em aberto
