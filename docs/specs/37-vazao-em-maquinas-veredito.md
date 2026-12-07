# Veredito — 37-vazao-em-maquinas

Base: spec `docs/specs/37-vazao-em-maquinas.md` e `git diff d36da4e..6d8178a -- .`. Nada foi executado. O veredito se
apoia no código e na medição registrada no diff (`docs/medicoes/2026-12-07-nuvem-vazao.md`).

- **C1** — atendido
- **C2** — não verificável
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido

## Porquê

**C1.** Para cada item de `--arranjos`, `rodar.py` chama `Rodada.ciclo`, que faz `terraform apply` com
`-var arranjo=N` e põe `terraform destroy` num `finally`, com uma segunda tentativa. Assim, cada arranjo é derrubado
antes do próximo começar. No `main.tf`, com `arranjo != 0`, `local.nos` passa a ser `nos_do_arranjo`, que tem só as
chaves de `local.mapas[N]` (`no-a`; `no-a` e `no-b`; ou `no-a`, `no-b` e `no-c`). A réplica fica fora desse mapa. A
medição registrada traz uma seção para cada arranjo, de 1, 2 e 3 nós, mais o de 3 nós com `e2-standard-8`. O cabeçalho
diz que o arquivo foi "gerado por `python nuvem/rodar.py --arranjos`". Não conferi o log da rodada, só o arquivo que ela
gravou.

**C2.** O código depende de três pontos. O `destroy` de cada ciclo está num `finally`, então também roda quando o
`apply` ou a medição falham. Um arranjo cuja medição falha devolve `None`, e o laço segue para o próximo. No `finally`
de `main`, `terraform state list` é chamado e o que restou é impresso. Mas o critério pede um resultado de execução: o
estado vazio no fim, inclusive com um arranjo que falhou. O diff não traz a saída de `state list` da rodada, e nenhum
arranjo falhou na medição registrada. Também não há registro de que o caminho de falha tenha sido exercitado. Se as duas
tentativas de `destroy` falharem, a exceção sai do ciclo, o estado não fica vazio, e só a mensagem "AINDA NO ESTADO"
mostra isso.

**C3.** Sem `--arranjos`, `main` chama `ciclo(0, "", NOS_DA_TROCA)`. Com `arranjo = 0`, o Terraform volta ao mapa
`nos` de antes, com a réplica de B e o arrendamento. A medição volta a ser `--troca b`, com
`contra = "a=no-a:7000,b=no-b:7000,c=no-c:7000"`. A testadora recebe `no-a.json` de `implantacao/config` e o rótulo
original. Em `coalesce("", tipo_de_maquina)`, o primeiro valor é vazio, então a testadora fica com a máquina dos nós,
como antes. O `ciclo` ainda faz o `stop` de `no-b` quando vê `DESLIGUE`, e o arquivo continua sendo `…-nuvem.md`, com o
mesmo texto. A única diferença de comportamento é a segunda tentativa de `destroy`. Essa rodada não foi executada no
diff. A equivalência vem só da leitura, e isso inclui `local.nos_do_arranjo["no-a"]`, que fica no ramo não escolhido de
`mapa_da_testadora` quando `nos_do_arranjo` é `{}`.

**C4.** Em `local.mapas`, cada um dos três arranjos põe `banco/p0`, `banco/p1` e `banco/p2` num único nó: no 1, tudo
fica em `a`; no 2, `p0` e `p1` ficam em `a`, e `p2` em `b`; no 3, há uma partição em cada nó. A configuração de cada nó
é `no-a.json` com só `nos.este` e `nos.mapa` trocados, e todos os nós do arranjo usam o mesmo `mapa`. A testadora recebe
`nos_do_arranjo["no-a"]`, gravado em `/etc/novo-db/mapa.json` e passado em `--mapa`, ou seja, o mesmo mapa. Não li
`implantacao/config`. Por isso, não conferi se o mapa de 3 nós é exatamente "o mapa de hoje".

**C5.** Para cada arranjo, `escrever_vazoes` grava uma tabela com N repetições, que nas VMs foi N = 3 (`--vazao 3`),
seguida da mediana. O arquivo registrado traz, para cada um dos quatro arranjos, 3 repetições de 6400 escritas aceitas
com "64 chamadores" e a mediana: 5436, 8182, 10411 e 7422 escritas/s.

**C6.** O arquivo traz o arranjo de 3 nós medido também com a testadora `e2-standard-8`, que tem o dobro dos núcleos da
`e2-standard-4`. A diferença está registrada na tabela de leitura (7422 contra 10411, ou 1,37 contra 1,92) e no texto
("29% menor"). Mais núcleos na testadora não aumentaram a vazão, e isso sustenta que ela não é o gargalo. O próprio
arquivo, porém, diz que entre arranjos a mesma configuração pode variar mais que 7%. Portanto, a comparação também
carrega essa variação entre VMs novas.

**C7.** O item 6 da ARQUITETURA passa a dizer "três nós dão 1,92 vez a vazão de um (10411 contra 5436 escritas/s)" e
traz o link `docs/medicoes/2026-12-07-nuvem-vazao.md`. O trecho do diff aparece na lista "O que os números pedem"; não
conferi o número da seção além do contexto que o diff mostra.

**C8.** Em `medir_contra`, `levada` passou a ser `Option`: ela é `donos.iter().find(|e| **e != dono_de_p1)`. Com um nó
só, todos os donos são o mesmo endereço, então `levada` é `None` e a escrita levada não é medida. A escrita isolada no
dono e a vazão continuam sendo medidas. `escrever_externos` só escreve a linha da levada quando ela existe. `donos[1]`
continua válido, porque `donos` tem uma entrada por partição. Isso vem da leitura: o diff não registra uma execução
desse caminho, já que a rodada na nuvem usou `--vazao`.

## Execução como prova (ROTEIRO, decisão 5)

- **C2** — atendido por execução, inclusive o caminho de falha. A primeira rodada, `--arranjos 1,2,3,3:e2-standard-8` no commit cd0b477, falhou no arranjo de 2 nós.
  - O `docker build` quebrou porque a árvore de trabalho estava no meio da spec 38.
  - O ciclo derrubou o arranjo (14 recursos destruídos, depois 15) e a rodada terminou com "estado vazio: nada ficou no ar".
  - A rodada refeita com a árvore limpa (commit 9b40670) também terminou com "estado vazio".
  - Nas duas, `terraform state list` à mão saiu vazio, e `gcloud compute instances list` listou 0 instâncias.
- **C1, C4, C5, C6** — a rodada refeita rodou os quatro arranjos, cada um subido, medido e derrubado antes do seguinte. O resultado está em `docs/medicoes/2026-12-07-nuvem-vazao.md`.
- **C8** — exercitado localmente, antes do commit cd0b477, com uma porta de um nó só.
  - `medicao_nos --contra` mediu a vazão e a escrita no dono, sem a escrita levada.
  - `--vazao 2` deu 19234 escritas/s.
- **C3** — não executado nesta spec: a rodada sem `--arranjos` sobe a réplica e a troca de decisor da spec 33. A leitura do veredito o dá como atendido.
