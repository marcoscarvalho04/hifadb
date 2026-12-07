# Vazão em máquinas separadas — 2026-12-07

Gerado por `python nuvem/rodar.py --arranjos` (spec 37), commit 9b40670, em `us-central1-a`. Cada arranjo sobe os seus nós (VMs spot `e2-standard-2`, disco pd-balanced, uma por nó) e a testadora, mede, e é derrubado antes do seguinte. As três partições do banco são as mesmas em todos os arranjos, e não há réplica.

## 1 nó(s) e2-standard-2, testadora e2-standard-4, em us-central1-a

1 nó(s) para as 3 partições do banco. 64 chamadores, cada um com a própria conexão e 100 escritas, cada escrita mandada ao nó dono da partição; 3 repetições seguidas.

| Repetição | Escritas aceitas | Escritas/s |
|---|---|---|
| 1 | 6400 | 5474 |
| 2 | 6400 | 5413 |
| 3 | 6400 | 5436 |

Mediana: **5436 escritas/s**.

## 2 nó(s) e2-standard-2, testadora e2-standard-4, em us-central1-a

2 nó(s) para as 3 partições do banco. 64 chamadores, cada um com a própria conexão e 100 escritas, cada escrita mandada ao nó dono da partição; 3 repetições seguidas.

| Repetição | Escritas aceitas | Escritas/s |
|---|---|---|
| 1 | 6400 | 7960 |
| 2 | 6400 | 8337 |
| 3 | 6400 | 8182 |

Mediana: **8182 escritas/s**.

## 3 nó(s) e2-standard-2, testadora e2-standard-4, em us-central1-a

3 nó(s) para as 3 partições do banco. 64 chamadores, cada um com a própria conexão e 100 escritas, cada escrita mandada ao nó dono da partição; 3 repetições seguidas.

| Repetição | Escritas aceitas | Escritas/s |
|---|---|---|
| 1 | 6400 | 10411 |
| 2 | 6400 | 9866 |
| 3 | 6400 | 10528 |

Mediana: **10411 escritas/s**.

## 3 nó(s) e2-standard-2, testadora e2-standard-8, em us-central1-a

3 nó(s) para as 3 partições do banco. 64 chamadores, cada um com a própria conexão e 100 escritas, cada escrita mandada ao nó dono da partição; 3 repetições seguidas.

| Repetição | Escritas aceitas | Escritas/s |
|---|---|---|
| 1 | 6400 | 7221 |
| 2 | 6400 | 7535 |
| 3 | 6400 | 7422 |

Mediana: **7422 escritas/s**.

## Leitura

| Arranjo | Mediana (escritas/s) | Razão sobre 1 nó |
|---|---|---|
| 1 nó | 5436 | 1,00 |
| 2 nós | 8182 | 1,51 |
| 3 nós | 10411 | 1,92 |
| 3 nós, testadora e2-standard-8 | 7422 | 1,37 |

- **A testadora não é o gargalo.** Com o dobro de núcleos, a vazão de três nós foi 29% menor (7422 contra 10411), e não maior.
  - Se a testadora limitasse, mais núcleos nela dariam mais vazão.
  - A diferença vem de cada arranjo subir VMs spot novas, com disco novo. As três repetições dentro de um arranjo variam menos de 7%; de um arranjo para outro, a mesma configuração pode variar mais que isso.
- **A vazão cresce com os nós, mas menos que em linha reta.** Três nós dão 1,92 vez a de um (com a mesma testadora), e dois dão 1,51.
  - Com três partições, um nó só decide as três num disco e num decisor; três nós dividem o sync.
  - Escrever no nó dono, sem levada, deixa a diferença no disco e na CPU de cada VM.
