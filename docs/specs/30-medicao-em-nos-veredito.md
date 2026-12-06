# Veredito — 30-medicao-em-nos

Base: spec `docs/specs/30-medicao-em-nos.md` e o diff `5ddcaec..HEAD` (ARQUITETURA.md, docs/medicoes/2026-12-06-nos.md,
porta/examples/medicao_nos.rs). Nada foi executado; o juízo é pela leitura do código e do arquivo gravado.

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

**C1.** `porta/examples/medicao_nos.rs` existe no crate `porta`. O `main` mede, monta o texto e grava com `fs::write` em
`<CARGO_MANIFEST_DIR>/../docs/medicoes/<hoje()>-nos.md`, sem ler entrada nem pedir confirmação. `hoje()` calcula a data
pelo relógio (UTC). O arquivo `docs/medicoes/2026-12-06-nos.md` está no diff, e o cabeçalho diz que foi gerado por esse
comando. A execução não foi refeita aqui.

**C2.** O arranjo `um nó (p0, p1, p2)` sobe um nó com as três partições do banco. `vazao` dispara 64 threads
(`CHAMADORES`). O arquivo traz **18236** escritas/s, com 6400 aceitas.

**C3.** O arranjo `dois nós (p0 e p1 + p2)` traz **20337** escritas/s, com 6400 aceitas.

**C4.** O arranjo `três nós (p0 + p1 + p2)` traz **24182** escritas/s, com 6400 aceitas.

**C5.** `isoladas(donos[1])` faz 300 escritas, uma por vez, numa conexão mantida, para um cartão de `banco/p1` (que
`cartoes(1, 1)` escolhe), mandadas ao nó b, que é o dono. O arquivo traz mediana de 0.59 ms e p99 de 1.98 ms.

**C6.** `isoladas(donos[0])` manda as mesmas escritas ao nó a, que tem só `banco/p0` e o marketplace. Por isso a
escrita precisa ser levada ao nó b. O código não confere que ela foi levada: só exige status 200. O arquivo traz
mediana de 1.17 ms e p99 de 2.75 ms.

**C7.** Com `--containers`, `medir_containers` sobe `implantacao/docker-compose.yml` (`down -v`, depois
`up -d --build`). Tira os donos de `implantacao/config/no-a.json`, roda `vazao` com 64 chamadores contra as portas
7001 a 7003 e derruba tudo no fim (`compose down -v`). A seção "Nos containers" traz **8588** escritas/s, com 6400
aceitas.

**C8.** Nos containers, `isoladas` mede o dono de `banco/p1` e outro nó. O arquivo traz 2.32 ms e 4.22 ms para o dono,
e 2.83 ms e 5.46 ms para a escrita levada, com 300 amostras cada.

**C9.** As tabelas de escrita isolada (no mesmo processo e nos containers) têm uma coluna de 300 amostras. As medidas
de vazão dizem 64 chamadores × 100 escritas (6400 no total) e as escritas aceitas. O cabeçalho diz "16 núcleos" e
"Todos os nós dividem esses núcleos e um disco só". O número de núcleos vem de `available_parallelism`. A frase sobre
o disco é texto fixo no código, não medido.

**C10.** A seção 12 da `ARQUITETURA.md` ganhou um link para `docs/medicoes/2026-12-06-nos.md` e duas linhas na tabela:

- vazão nos três arranjos e nos containers;
- escrita levada contra escrita ao dono, com a diferença de 0,6 ms.

A lista do que os números pedem também mudou. O item 6 foi riscado, com a observação de que a vazão de três nós é
1,3 vez a de um. O item 7, novo, pede conexões mantidas entre nós. Os números da tabela batem com o arquivo
(24182/18236 ≈ 1,33; 1,17 − 0,59 ≈ 0,6 ms). Há duas divergências:

- a vazão dos containers aparece como "5.900 a 8.600/s", mas o arquivo gravado só traz 8588/s;
- atribuir os 0,6 ms à conexão HTTP nova é uma explicação, e a medição não a isola.

## Execução como prova (ROTEIRO, decisão 5)

O arquivo `docs/medicoes/2026-12-06-nos.md` saiu de `cargo run --release --example medicao_nos -p porta -- --containers`, rodado sem intervenção. O programa subiu e derrubou os containers sozinho.

Sobre as ressalvas do C10:
- a ARQUITETURA agora traz só o número do arquivo gravado (8.588/s). A rodada anterior (5.860/s) aparece como nota de variação;
- a explicação dos 0,6 ms aparece como suspeita, e não como medida.
