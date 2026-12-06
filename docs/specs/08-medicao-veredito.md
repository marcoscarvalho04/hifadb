# 08-medicao — veredito

Base: `docs/specs/08-medicao.md` e `git diff def30a9..5c4895e -- .`. O programa não foi executado nesta verificação.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — não atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido

## Por quê

**C1.** `nucleo/examples/medir.rs` grava `docs/medicoes/{data}.md` (data AAAA-MM-DD em UTC) com `fs::write`, que é o último passo que pode falhar em `main`. Antes dele, todo erro é `unwrap`/`assert` e derruba o processo. O diff versiona `docs/medicoes/2026-12-06.md`, no formato exato que o programa gera. Por isso o relatório só existe se a execução terminou sem erro. A evidência é indireta: o comando não foi executado de novo nesta verificação.

**C2.** A tabela "Vazão de escrita sincronizada" tem as linhas 1, 2, 4 e 8 e as colunas "Escritas/s (total)" e "Escritas/s (por partição)". Em `vazao(n)`, cada partição roda numa thread própria (`thread::scope` + `spawn`) e num diretório próprio (`t{i}/banco/p0`).

**C3.** A tabela "Latência de `ler`" tem mediana e p99 para 10.000, 100.000 e 1.000.000 entradas. Os números vêm de 100.000 leituras sorteadas por um gerador determinístico (xorshift com semente fixa).

**C4.** A tabela existe, com mediana e p99 para os três tamanhos. O instante consultado é sempre `n/2`. Pelo `montar`, com n = 10.000 e `LIMITE_DE_SEGMENTO` = 10.000, o registro tem um único segmento fechado com as posições 1 a 10.000, e o segmento aberto fica vazio. O instante 5.000 cai dentro do último segmento fechado, e não antes dele. Nesse tamanho, a medição não é feita "num instante anterior ao último segmento fechado", embora o texto do relatório afirme que é. Com 100 mil e 1 milhão de entradas a condição vale: o último segmento fechado começa em 90.001 e em 990.001, e o meio fica antes disso. Se o critério for lido como "num instante já arquivado em segmento fechado", o caso de 10 mil também passa. Pela letra do critério, não passa.

**C5.** A tabela "Abertura da partição (recuperação)" tem os três tamanhos, os tempos sem e com fotografia e uma coluna "Aplicadas" para cada caso. O valor vem de `particao.aplicadas_na_recuperacao`. A primeira abertura, que reconstrói os índices, fica fora das tabelas, e o relatório declara isso.

**C6.** A coluna "Aplicadas" da abertura com fotografia é 0 em 10.000, 100.000 e 1.000.000.

**C7.** A seção "Ambiente" registra o sistema operacional (windows, x86_64), os núcleos disponíveis (16), o perfil de compilação (release) e as entradas por segmento (10.000).

**C8.** A seção "O que não foi medido" lista quatro itens, cada um com o motivo: travessia em profundidade, escrita com várias partições no mesmo ecossistema, replicação e várias máquinas, e a primeira abertura de registros montados.
