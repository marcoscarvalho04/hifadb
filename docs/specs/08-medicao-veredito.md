# 08-medicao — veredito

Base: `docs/specs/08-medicao.md` e `git diff def30a9..39e125d -- nucleo/ docs/medicoes/ ARQUITETURA.md`. O programa não foi executado nesta verificação; o veredito se apoia no código de `nucleo/examples/medir.rs` e no relatório versionado `docs/medicoes/2026-12-06.md`.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido

## Porquê

**C1.** `nucleo/examples/medir.rs` existe, e `main` grava `../docs/medicoes/{data}.md` (relativo a `CARGO_MANIFEST_DIR`), com `data` em `AAAA-MM-DD` (UTC). A gravação é o último passo de `main`, depois de todas as medições, e qualquer falha antes dela aborta por `unwrap`/`assert`. Então a existência de `docs/medicoes/2026-12-06.md`, num formato idêntico ao que o código gera (`{:.1} µs`, milhares com ponto, mesmas seções), mostra que uma execução chegou ao fim. Ressalva: nesta verificação não reexecutei `cargo run --release --example medir`.

**C2.** A seção "Vazão de escrita sincronizada" tem linhas para 1, 2, 4 e 8 partições, com colunas "Escritas/s (total)" e "Escritas/s (por partição)". Em `vazao(n)`, cada partição é criada dentro do seu próprio `escopo.spawn`, num diretório `t{i}/banco/p0`, e escreve por 3 s fixos via `Particao::escrever`. Que essa escrita sincroniza com o disco é afirmação do relatório e do contrato; o diff não mostra `escrever`.

**C3.** A seção "Latência de `ler`" tem mediana e p99 para 10.000, 100.000 e 1.000.000 entradas, com 100.000 leituras sorteadas por `Sorteio`, um xorshift de semente fixa e, portanto, determinístico. `montar` cria registros com exatamente `n` entradas.

**C4.** A seção "Latência de `ler_em`" tem mediana e p99 para os três tamanhos. O instante é `n/2`. Com `LIMITE_DE_SEGMENTO = 5.000`, todos os tamanhos são múltiplos de 5.000, então `montar` fecha todos os segmentos e deixa o aberto vazio. O último segmento fechado começa em `n − 4.999`, posição posterior a `n/2` nos três casos (5.001 > 5.000 no menor). O `assert!(valor.is_some())` garante que a leitura achou um valor. Ressalva: com 30 amostras, `percentil(…, 0.99)` devolve o índice 29, isto é, o máximo. A coluna "p99" é, na prática, o pior caso de 30.

**C5.** A seção "Abertura da partição (recuperação)" traz, para os três tamanhos, o tempo sem fotografia, as aplicadas sem fotografia, o tempo com fotografia e as aplicadas com fotografia. Essas aplicadas vêm de `particao.aplicadas_na_recuperacao`. A abertura "sem fotografia" é medida antes de `fotografar()`, num diretório novo. Ela vem depois de uma abertura de aquecimento, que reconstrói os índices, e essa exclusão está declarada no relatório.

**C6.** Na coluna "Aplicadas" com fotografia, o relatório mostra 0 para 10.000, 100.000 e 1.000.000.

**C7.** A seção "Ambiente" registra o sistema operacional (`windows (x86_64)`), os núcleos disponíveis (16), o perfil de compilação (`release`, derivado de `cfg!(debug_assertions)`) e as entradas por segmento (5.000).

**C8.** A seção "O que não foi medido" lista quatro itens, cada um com o motivo: travessia em profundidade, escrita com várias partições no mesmo `Ecossistema`, replicação e várias máquinas, e a primeira abertura de registros montados.
