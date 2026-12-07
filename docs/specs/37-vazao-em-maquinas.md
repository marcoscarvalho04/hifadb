# 37-vazao-em-maquinas

## Intenção
Saber se a vazão de escrita cresce com o número de nós quando cada nó tem a sua máquina e o seu disco. Medem-se as
mesmas três partições do banco em um, dois e três nós, em VMs separadas do GCP. É o item 6 da ARQUITETURA (seção 12):
nesta máquina, os nós dividem o disco, e três nós fazem 1,3 vez a vazão de um (`docs/medicoes/2026-12-06-nos.md`).

## Depende de
36-inferencia-incremental

## Critérios
- [ ] **C1** `[operação]` — `python nuvem/rodar.py --sim --arranjos 1,2,3` sobe, para cada arranjo, só os nós dele e a testadora, mede, e derruba tudo antes do arranjo seguinte.
- [ ] **C2** `[operação]` — No fim da rodada, `terraform state list` está vazio, mesmo quando um arranjo falha.
- [ ] **C3** `[operação]` — Sem `--arranjos`, a rodada é a da spec 33, com a réplica de B e a troca de decisor.
- [ ] **C4** `[dados]` — Em cada arranjo, as partições `banco/p0`, `banco/p1` e `banco/p2` têm um dono só, e o mapa da testadora é o mesmo dos nós.
- [ ] **C5** `[performance]` — O arquivo da rodada traz, para cada arranjo, a vazão de 3 repetições com 64 chamadores e a mediana delas.
- [ ] **C6** `[performance]` — A testadora não é o gargalo: o arquivo traz a vazão de um arranjo de três nós medida também de uma testadora com o dobro de núcleos, e a diferença entre as duas fica registrada.
- [ ] **C7** `[documentação]` — A ARQUITETURA (seção 12, item 6) registra a razão entre a vazão de três nós e a de um, com o link para o arquivo.
- [ ] **C8** `[compatibilidade]` — `medicao_nos --contra` com um nó só mede a vazão e a escrita isolada no dono, sem a escrita levada (que pede um segundo nó).

## Contrato técnico
- **Os arranjos** usam as partições da `implantacao/config`:
  - 1 nó: `a` com tudo;
  - 2 nós: `a` com `banco/p0`, `banco/p1` e `cartorio/p0`, e `b` com `banco/p2` e `marketplace/p0`;
  - 3 nós: o mapa de hoje, sem a réplica de B.
- **As configurações** dos nós são geradas no Terraform a partir de `implantacao/config/no-a.json`, trocando só
  `nos.este` e `nos.mapa`. A testadora recebe o mesmo mapa por arquivo.
- **Tudo é spot** e de `e2-standard-2`, como nas specs 31 e 33. A testadora dos arranjos é `e2-standard-4`; a do C6,
  `e2-standard-8`.

## Fora de escopo
- Réplica nos arranjos: a cópia exigida mede outra coisa (spec 34).
- Mais de três nós e outras partições: o domínio de demonstração tem três partições do banco.

## Plano
1. `porta/examples/medicao_nos.rs`: `--vazao N` (só a vazão, N repetições) e a escrita levada opcional com um nó.
2. `nuvem/main.tf`, `nuvem/variaveis.tf` e `nuvem/testadora.yaml.tftpl`: `arranjo`, os mapas gerados e a testadora
   parametrizada.
3. `nuvem/rodar.py`: `--arranjos`, um ciclo de subir, medir e derrubar por arranjo, e um arquivo só no fim.
4. Rodar na nuvem e registrar na ARQUITETURA.

## Perguntas em aberto
