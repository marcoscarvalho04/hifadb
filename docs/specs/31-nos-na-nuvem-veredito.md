# Veredito — 31-nos-na-nuvem

Base: diff `dcf0c23..HEAD` limitado a `.`.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido

## Porquê

**C1.** `nuvem/rodar.py` pega o projeto do gcloud, mostra projeto, zona e VMs e espera `s` (o `--sim` pula a pergunta).
Depois roda `terraform init`/`apply -auto-approve`, faz o build e o push das duas imagens, consulta a porta serial da
testadora até a marca `=== novo-db: fim ===` (com prazo de 30 min), grava o arquivo e roda `terraform destroy` no
`finally`. Não há outra pergunta no caminho. `docs/medicoes/2026-12-06-nuvem.md` diz que foi "Gerado por
`python nuvem/rodar.py` ... commit e4df125", o que indica que a rodada chegou ao fim.

**C2.** As duas definições de `google_compute_instance` (`no`, com `for_each` a/b/c, e `testadora`) têm
`provisioning_model = "SPOT"` e `preemptible = true`. Não há outra VM no Terraform.

**C3.** Nenhum `network_interface` tem bloco `access_config`, então nenhuma VM recebe IP externo.

**C4.** A única regra é `google_compute_firewall.porta`: INGRESS, `tcp` na porta `7000`, com `source_ranges` igual ao
CIDR da sub-rede (`10.10.0.0/24`). A VPC é própria (`auto_create_subnetworks = false`) e não tem regras padrão, então
não há regra para a 22. O `iptables` no cloud-init dos nós também abre só a 7000. A saída da testadora sai pela
porta serial, e não por SSH.

**C5.** O `rodar.py` faz `docker build` do `Dockerfile` (o alvo padrão, que é o último estágio, a porta) com a tag
`<regiao>-docker.pkg.dev/<projeto>/novo-db-testes/porta:<commit>` e faz o push para o repositório
`google_artifact_registry_repository.imagens` do projeto. Em `no.yaml.tftpl`, cada nó roda essa imagem
(`local.porta`) com `docker run --network host`.

**C6.** `docs/medicoes/2026-12-06-nuvem.md` traz "64 chamadores ... **12067 escritas/s**", com as escritas mandadas
aos três nós (`--contra a=no-a,b=no-b,c=no-c`). O tipo de máquina e a zona estão no texto: "e2-standard-2 em
us-central1-a".

**C7.** A tabela do mesmo arquivo dá mediana e p99 dos dois casos: mandada ao dono, 1.86 ms e 2.60 ms; levada por
outro nó, 4.96 ms e 8.88 ms.

**C8.** O `terraform destroy` fica no `finally`, logo roda nos dois caminhos de falha da medição: quando ela sai com
código diferente de 0 (`return 1` dentro do `try`) e quando passa o prazo, assim como em qualquer exceção depois do
`terraform init`. Depois o script roda `terraform state list` e devolve 1 se a lista não vier vazia. Duas ressalvas:
o `--manter` pula o destroy, mas é opção explícita e não o padrão; e o diff não traz o registro de uma rodada em que a
medição tenha falhado. O caminho de falha foi conferido lendo o código, não rodando. A frase "derrubadas no fim" do
arquivo de medição é escrita antes do destroy e não prova que o estado ficou vazio.

## Execução como prova (ROTEIRO, decisão 5)

Foram quatro rodadas de `python nuvem/rodar.py --sim` no projeto `mei-tranquilo-501616`. Todas terminaram com `Destroy complete! Resources: 13 destroyed.` e `estado vazio: nada ficou no ar`.

O C8, o critério menos provado, foi exercitado justamente pelas rodadas que falharam:
- **Rodada 1:** a medição saiu sem conteúdo, e o script terminou com código 1, depois do destroy e com o estado vazio.
- **Rodada 2:** a medição falhou com `10.10.0.2:7000 não subiu`, e o script terminou com código 1, também depois do destroy e com o estado vazio. A causa era o firewall do Container-Optimized OS, que só aceita SSH; a correção está em `a9ff2d5`.
- **Rodada 3:** a medição passou, mas os acentos se perderam na porta serial. O arquivo foi descartado.
- **Rodada 4** (commit `e4df125`): o arquivo saiu íntegro e o script terminou com código 0.

Trecho final da rodada 4:

```
$ terraform state list
estado vazio: nada ficou no ar
saiu com 0
```
