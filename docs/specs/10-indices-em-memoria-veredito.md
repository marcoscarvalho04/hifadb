# Veredito — 10-indices-em-memoria

Base: `docs/specs/10-indices-em-memoria.md` e `git diff b204c17..4af0e59 -- .`. Nada foi executado; o veredito vem da leitura do diff.

- **C1** — não verificável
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

**C1.** O diff ajusta os testes existentes à nova assinatura (`tests/comum/mod.rs` e `tests/conformidade.rs` passam a usar `..Opcoes::default()`, incluindo o modo `SegmentosEFotografia`), mas não traz saída de `cargo test`. Para saber se a suíte passa nos dois modos, é preciso rodá-la.

**C2.** `Segmentos::ler_indice` consulta o `Cache` primeiro (`pegar`). Só numa falta ele lê do disco, soma 1 a `indices_lidos` e guarda o índice. `Particao::indices_lidos()` devolve esse contador. O teste `c2_segunda_leitura_do_mesmo_segmento_nao_vai_ao_disco` repete `ler_em(2)` depois de reabrir e espera que o contador não mude.

**C3.** No fechamento, `fechar` chama `cache.guardar(fechado.primeira, Rc::new(indice))` com o índice que acabou de montar, sem relê-lo do disco. O teste `c3_segmento_recem_fechado_ja_esta_em_memoria` lê nos segmentos 1–3 e 4–6 sem reabrir e espera que `indices_lidos` não mude.

**C4.** `guardar` registra a faixa (`Indice::faixa`, menor e maior instante) num mapa `faixas`, que nunca é limpo quando um índice sai do cache. No laço de `ler_em`, um segmento é pulado antes de `ler_indice` quando a faixa é conhecida e é vazia ou tem `menor > instante`. O teste `c4_...` usa cache de 1 e espera que a segunda leitura em `ler_em(2)` não leia nenhum índice.

**C5.** `Opcoes` ganhou o campo `indices_em_memoria`, com padrão 64 em `Default`. `Particao::abrir` o repassa a `Segmentos::abrir`, onde vira `Cache::limite`. O teste `c5_...` confere o padrão.

**C6.** Antes de inserir, `guardar` remove o índice de uso menos recente enquanto `indices.len() >= limite`, e com limite 0 não insere nada. Os índices lidos na abertura também passam por `guardar`. `Memoria::indices` vem de `indices_em_memoria()`, que é `cache.indices.len()`. O teste `c6_...` usa limite 2 e lê três segmentos.

**C7.** Um índice que saiu do cache cai de novo no caminho de falta de `ler_indice`: é lido do disco e o contador sobe. O teste `c7_...` usa cache de 1, faz o índice de 4–6 sair e confere que `ler_em(5)` devolve o mesmo valor (1005), com `indices_lidos` subindo exatamente 1.

**C8.** Na abertura, `Segmentos::abrir` só lê o índice do segmento que não tem um seguinte com índice no disco. O comportamento antigo continua, e agora `indices_lidos` começa com a quantidade desses índices. O teste `c8_...` fotografa, reabre e espera `indices_lidos() <= 1`.

**C9.** O relatório `docs/medicoes/2026-12-06.md`, gerado com o texto novo de `medir.rs` (que cita a spec 10), mostra uma mediana de `ler_em` de 6,0 µs com 1.000.000 de entradas. O limite era 50 ms.

**C10.** Na tabela da seção 12 do `ARQUITETURA.md`, a linha de `ler_em` passou a dizer "6 µs de mediana com 1 milhão de entradas, com os índices em memória; a primeira leitura, do disco, 0,76 s". O item 2 de "O que os números pedem" aparece riscado como feito na spec 10.

## Execução como prova (ROTEIRO, decisão 5)

C1 fechado pela saída real de `cargo test` em `nucleo/`: 48 testes, 48 passam (conformidade 15 nos dois modos,
fotografia 12, índices 7, lote 11, segmentos 3); `uv run pytest`: 72 de 72.
