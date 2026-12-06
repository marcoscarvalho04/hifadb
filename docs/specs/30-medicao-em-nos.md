# 30-medicao-em-nos

## Intenção
A segunda etapa ganha números (ROTEIRO, segunda etapa; ARQUITETURA 12). Mede-se quanto a vazão muda com as mesmas
partições em um, dois e três nós, e quanto custa uma escrita mandada a um nó que não é o dono. Os números vêm de um
programa que qualquer pessoa roda de novo. Ninguém escolhe o número.

## Depende de
29-replica-em-container

## Critérios
- [ ] **C1** `[arquitetura]` — `cargo run --release --example medicao_nos -p porta` grava `docs/medicoes/<data>-nos.md` sem intervenção.
- [ ] **C2** `[performance]` — O arquivo traz a vazão de 64 chamadores com as três partições do banco num nó só.
- [ ] **C3** `[performance]` — O arquivo traz a vazão de 64 chamadores com as três partições do banco em dois nós.
- [ ] **C4** `[performance]` — O arquivo traz a vazão de 64 chamadores com as três partições do banco em três nós.
- [ ] **C5** `[performance]` — O arquivo traz mediana e p99 de uma escrita isolada mandada ao nó dono da partição.
- [ ] **C6** `[performance]` — O arquivo traz mediana e p99 de uma escrita isolada mandada a um nó que não é o dono, e por isso levada a ele.
- [ ] **C7** `[performance]` — Com `--containers`, o arquivo traz a vazão de 64 chamadores contra os três nós em containers.
- [ ] **C8** `[performance]` — Com `--containers`, o arquivo traz mediana e p99 da escrita isolada mandada ao dono e da levada, nos containers.
- [ ] **C9** `[arquitetura]` — O arquivo diz o número de amostras de cada medida e o que os nós compartilham nesta máquina (núcleos e disco).
- [ ] **C10** `[arquitetura]` — A ARQUITETURA, seção 12, passa a trazer os números dos nós e o que eles pedem.

## Contrato técnico
- `porta/examples/medicao_nos.rs`. Ele usa os auxiliares dos testes (`porta/tests/comum.rs` e
  `porta/tests/varios_nos/mod.rs`) para subir os nós no mesmo processo. Os nós falam por TCP.
- Carga de vazão: 64 chamadores, cada um com a própria conexão, 100 escritas cada. Cada chamador escreve emissões de
  cartões de uma partição só, e as manda ao nó dono dela. Os chamadores se dividem igualmente entre as três partições.
- Escrita isolada: 300 amostras. Uma escrita por vez, numa conexão mantida, para um cartão de `banco/p1`, com três nós.
- Sem réplica, para medir só o que os nós mudam.
- Com `--containers`, o programa sobe `implantacao/docker-compose.yml`, mede e derruba tudo no fim. O mapa vem da
  configuração dos containers.

## Fora de escopo
- Máquinas de verdade, com discos separados. Aqui os nós dividem a máquina, e o arquivo diz isso.
- Otimizar o que a medição mostrar: o que os números pedem vira lista.

## Plano
1. `porta/examples/medicao_nos.rs`: as medidas C2 a C8 e a gravação do arquivo (C1, C9).
2. Rodar em release, com `--containers`, e guardar o arquivo em `docs/medicoes/`.
3. `ARQUITETURA.md`, seção 12: os números dos nós e o que eles pedem (C10).

## Perguntas em aberto
