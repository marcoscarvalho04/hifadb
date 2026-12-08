# Veredito — 41-varias-regioes

Base: a spec e o diff `16be9a5..03e6f5f`. Nenhum teste foi rodado. Os critérios de código foram julgados pelo código
e pelos testes que o diff traz.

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
- **C11** — atendido
- **C12** — atendido
- **C13** — não verificável
- **C14** — não verificável

## Porquê

**C1.** `responder` põe `saude["regiao"]` quando `contexto.residencia.regiao` existe. Esse campo vem de
`configuracao.regiao` (`porta/src/lib.rs`). O teste `c1_saude_traz_a_regiao` confere o valor.

**C2.** `Porta::iniciar` passa `Residencia::conferir` em cada partição de `mapa.atual().locais()` e para com
`InvalidInput` quando alguma falha. A mensagem nomeia a fonte, a região exigida e a região do nó. O teste `c2_...`
procura as três partes no erro.

**C3.** A mesma conferência roda na partida da réplica, porque `replica_de` não a pula. O teste `c3_...` sobe uma
réplica em `us-east1` com `banco` residente em `us-central1`, e a partida é recusada.

**C4.** Quando `regiao` é `None`, `self.regiao.as_ref() == Some(exigida)` dá falso, e a conferência falha com
"nenhuma região declarada". O teste `c4_...` cobre esse caso.

**C5.** Um nó com a mesma região da residência passa na conferência. O teste `c5_...` espera 200 em `/escrever`.

**C6.** `conferir` devolve `Ok` quando a fonte não está em `residencia`. O teste `c6_...` sobe um nó em
`europe-west1` e outro sem `regiao`, com residência só para `cofre`, e espera 200 numa escrita de `banco` nos dois.

**C7.** `receber` chama `conferir` logo depois de `ler_particao_de` e devolve `(400, ...)` antes de abrir ou puxar
a partição. O teste `c7_...` espera 400 e confere que `loja` não aparece nas partições do `/saude` de b.

**C8.** `leitura_remota` em `medicao_nos.rs` manda 100 escritas ao nó b (`b=` de `--contra`) e exige 200 de cada
uma. Para cada escrita aceita, faz `GET /ler` com `ate=<id>` na réplica de `--leitura-remota` e cronometra só a
leitura. Depois escreve a mediana e o p99 numa tabela.

**C9.** `zone = lookup(local.zona_de, ...)` põe `no-b-replica` em `local.zona_da_replica`. Quando a região é outra,
a VM vai para `google_compute_subnetwork.replica`, que fica em `region = local.regiao_da_replica` com
`network = google_compute_network.rede.id`, a mesma VPC. O firewall aceita também a faixa dessa sub-rede. Ponto
fraco, que não muda o veredito da rodada pedida: com `zona_da_replica` em outra zona da mesma região, a expressão
da sub-rede escolhe `google_compute_subnetwork.replica[0]`, que não existe porque `count = 0`.

**C10.** O balde usa `location = var.local_do_balde` quando a variável vem preenchida, e `rodar.py` passa `US` para
duas regiões dos EUA. `endereco_de` troca `no-X:7000` por `no-X.<zona>.c.<projeto>.internal:7000`, e
`configuracao` aplica essa troca nos quatro JSON, em `contra` e no endereço de `--leitura-remota`. Isso só acontece
quando `outra_regiao` é verdadeiro, como diz o contrato técnico ("Com a réplica em outra região"). O texto literal
do critério ("Com `zona_da_replica`") também cobriria outra zona na mesma região, e nesse caso os nomes continuam
curtos e o balde continua regional.

**C11.** Sem `zona_da_replica`: `zona_da_replica` vale `var.zona`, `outra_regiao` é falso, a sub-rede da réplica
fica com `count = 0`, os endereços continuam curtos, o balde fica em `var.regiao` e todas as VMs ficam em
`var.zona`. O conjunto de recursos é o mesmo de antes. Mudou só o conteúdo dos metadados: entrou o campo `regiao`
nas configurações dos nós e `--leitura-remota` na medição. O caminho com `arranjo` não mudou.

**C12.** `docs/medicoes/2026-12-07-nuvem.md` registra a rodada com a réplica em `us-east1-b` e o balde em `US`. Lá
estão a escrita com cópia exigida (40,63 ms de mediana e 43,13 ms de p99), a leitura remota (34,33 ms e 34,59 ms) e
a troca de decisor (7,0 s, 3 de 3 valores, numeração seguida). Uma incoerência que não muda o veredito: o título do
arquivo diz 2026-12-08 e o nome diz 2026-12-07.

**C13.** O diff não traz a saída de `terraform state list` nem a de `gcloud compute instances list` depois da
rodada. O arquivo de medição só afirma que as VMs foram "derrubadas no fim".

**C14.** Os testes não foram rodados, e o diff não traz o resultado deles. A única mudança nos arquivos
compartilhados é `comum.rs`, que ganhou `regiao: None` e `residencia: BTreeMap::new()`. Isso mantém a construção
da configuração completa, mas não prova que os quatro arquivos de teste passam.

## Execução como prova (ROTEIRO, decisão 5)

- **C13** — a rodada `python nuvem/rodar.py --sim --zona us-central1-a --zona-da-replica us-east1-b` (commit 6edbc9e)
  terminou com:
  ```
  Destroy complete! Resources: 18 destroyed.
  gravado em C:\marcos-code\novo-db-ideia\docs\medicoes\2026-12-07-nuvem.md
  $ terraform state list
  estado vazio: nada ficou no ar
  ```
  Conferido depois, à mão: `terraform state list` com 0 linhas, `gcloud compute instances list` sem nenhuma VM, e
  nenhum balde `novo-db` em `gcloud storage buckets list`.
- **C14** — a suíte completa, `cargo test --workspace`: 374 testes, 0 falhas. Antes,
  `cargo test -p porta --test regioes --test porta --test replica --test replica_entre_nos --test mover_particao`
  deu 7, 15, 11, 12 e 11 testes, todos passando.
- **C9, a ressalva** — corrigida depois do veredito. Com a réplica em outra zona da mesma região, `main.tf` escolhia a
  sub-rede `replica[0]`, que não existe; agora só a réplica em outra região usa a sub-rede dela. O nome completo
  passou a valer para qualquer outra zona, e não só para outra região: o DNS interno por zona não resolve o nome curto
  fora da própria zona. O contrato técnico da spec diz isso agora. Três `terraform plan`, sem aplicar:
  ```
  zona_da_replica=''               Plan: 17 to add   5 em us-central1-a                      nomes completos: 0
  zona_da_replica='us-central1-b'  Plan: 17 to add   4 em us-central1-a, 1 em us-central1-b  nomes completos: 2
  zona_da_replica='us-east1-b'     Plan: 18 to add   4 em us-central1-a, 1 em us-east1-b     nomes completos: 2
  ```
- **C12, a data** — o título do arquivo vem da data UTC da testadora (já 8 de dezembro), e o nome do arquivo vem da
  data local de quem roda `rodar.py` (ainda 7). O conteúdo é o desta rodada.
