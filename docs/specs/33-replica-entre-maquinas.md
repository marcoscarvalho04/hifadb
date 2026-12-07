# 33-replica-entre-maquinas

## Intenção
A réplica de um nó passa a rodar em outra máquina e assume quando a máquina do nó cai. Para isso, o arrendamento sai
do volume local (decisão 4 da segunda etapa) e passa a um balde do GCS. A criação exclusiva de objeto no GCS faz o
papel da criação exclusiva de arquivo. A prova é uma rodada na nuvem: a VM do nó B é desligada no meio dela, e a
réplica, em outra VM, assume.

## Depende de
32-conexoes-entre-nos

## Critérios
- [ ] **C1** `[config]` — A configuração aceita `arrendamento.gcs` (`balde` e `prefixo`) no lugar de `arrendamento.diretorio`, e a porta recusa na partida uma configuração com os dois ou com nenhum.
- [ ] **C2** `[concorrencia]` — Entre duas candidatas que disputam a mesma época no GCS, só uma a toma.
- [ ] **C3** `[concorrencia]` — Um decisor que, ao renovar, acha no GCS uma época maior que a sua deixa de decidir.
- [ ] **C4** `[concorrencia]` — Se o objeto da época mudou de geração desde a última gravação do dono, a renovação o depõe.
- [ ] **C5** `[confiabilidade]` — Uma falha passageira ao renovar (erro de rede ou 5xx) não depõe o decisor: ele continua decidindo até a validade que já tinha, e a volta seguinte tenta de novo.
- [ ] **C6** `[confiabilidade]` — Com o GCS sem responder, a réplica não assume.
- [ ] **C7** `[seguranca]` — O token de acesso vem do servidor de metadados da VM e é reusado até 60 s antes de vencer.
- [ ] **C8** `[infra]` — `nuvem/rodar.py` sobe também a VM `no-b-replica` e um balde do GCS, e os nós B e réplica usam o arrendamento nesse balde.
- [ ] **C9** `[seguranca]` — A conta de serviço das VMs tem acesso só a esse balde, por um papel no balde e não no projeto.
- [ ] **C10** `[confiabilidade]` — Na rodada, com a VM `no-b` desligada pelo `rodar.py`, uma escrita para `banco/p1` mandada a `no-a` volta aceita.
- [ ] **C11** `[performance]` — O arquivo da rodada traz o tempo entre o nó B deixar de responder e a primeira escrita aceita depois disso.
- [ ] **C12** `[dados]` — Na rodada, `no-a` lê, depois da troca, o valor de cada escrita aceita antes do desligamento.
- [ ] **C13** `[dados]` — Na rodada, a primeira escrita aceita depois da troca tem a posição seguinte à da última aceita antes.
- [ ] **C14** `[performance]` — O arquivo da rodada traz a mediana e o p99 da escrita mandada ao nó B, que exige a cópia na réplica da outra máquina.
- [ ] **C15** `[infra]` — Terminada a rodada, inclusive quando ela falha, `terraform state list` volta vazio, com o balde incluído.

## Contrato técnico
- **Armazém das épocas.** `porta/src/arrendamento.rs` passa a falar com um armazém, que tem duas formas: o diretório
  (como hoje) e o GCS. A regra das épocas não muda (spec 23): criação exclusiva, renovação pelo dono, margem de um
  quinto da duração.
- **GCS pela API JSON:**
  - a época `n` é o objeto `<prefixo>/epoca-<n com 20 dígitos>.json`;
  - criar é enviar com `ifGenerationMatch=0`, e a resposta 412 quer dizer que outro já criou;
  - renovar é enviar com `ifGenerationMatch=<geração da última gravação do dono>`, e 412 quer dizer deposto;
  - a época mais alta sai da listagem com o prefixo. A leitura e a listagem do GCS são fortemente consistentes.
  - o GCS aceita uma gravação por segundo no mesmo objeto, e responde 429 acima disso. A renovação regrava a época a
    cada quarto da duração, então a duração mínima no GCS é de 4 s. A réplica olha a época a cada quarto da duração,
    e não a cada volta.
- **HTTPS** com `ureq` (só TLS, com rustls), aprovado pelo humano. A API e os metadados têm endereço configurável
  (`api`, `metadados`) só para os testes, que falam com um GCS falso no mesmo processo.
- **Relógios.** O vencimento gravado é o relógio de quem grava, comparado com o relógio de quem lê. A diferença entre
  as máquinas tem de ficar abaixo da margem (1,2 s com a duração de 6 s usada na nuvem). Nas VMs do GCP, o NTP do servidor de
  metadados a mantém em milissegundos.
- **Nuvem:**
  - o balde se chama `<projeto>-novo-db-arrendamento`, com `force_destroy`;
  - a conta das VMs recebe `roles/storage.objectAdmin` só nele;
  - as configurações de B e da réplica são as de `implantacao/config` (`no-b-com-replica.json` e `no-b-replica.json`),
    com o arrendamento trocado pelo balde no Terraform.
- **O desligamento.** A testadora marca na porta serial o momento de desligar B. O `rodar.py` lê a marca e desliga a
  VM com `gcloud compute instances stop`. Nenhuma entrada nas VMs é aberta para isso.

## Fora de escopo
- O arrendamento por maioria dos nós, sem serviço externo: o humano escolheu o GCS.
- Outros provedores (S3, etcd): o armazém tem duas formas, e uma terceira entra quando houver onde rodar.
- Trazer o nó B de volta como réplica da nova decisora: é operação manual (decisão 7 da segunda etapa).

## Plano
1. `porta/Cargo.toml`: `ureq`.
2. `porta/src/arrendamento.rs`: o armazém (diretório e GCS), o token dos metadados com cache, e a configuração com
   `diretorio` ou `gcs`. Os testes de C2–C7 ficam em `porta/tests/arrendamento_gcs.rs`, contra um GCS falso.
3. `porta/src/lib.rs`: uma falha ao renovar deixa de depor (C5), e a réplica usa o armazém.
4. `porta/examples/medicao_nos.rs`: `--troca b`, que escreve antes, marca a hora de desligar, espera a troca, confere
   e escreve a seção da troca no relatório.
5. `nuvem/`: o balde e o papel nele, a VM `no-b-replica`, as configurações com o balde, a testadora com a troca, e o
   `rodar.py` desligando `no-b` quando a marca aparece.
6. Rodar uma vez, guardar o arquivo em `docs/medicoes/` e conferir o estado vazio.

## Perguntas em aberto
