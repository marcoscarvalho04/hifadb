# 41-varias-regioes

## Intenção
Um nó sabe em que região está, e uma fonte com residência só fica em nós da região dela (ARQUITETURA 11). A réplica de
um nó pode ficar em outra região, com o arrendamento num balde multirregional. Uma rodada na nuvem mede o que a
distância muda: a escrita com cópia exigida, a troca de decisor e a leitura na réplica remota. É a etapa de várias
regiões com as respostas da ARQUITETURA (seção 15, questões 3 e 4): uma região de origem por fonte, e a troca de
decisor de sempre.

## Depende de
40-cotas-pela-porta

## Critérios
- [ ] **C1** `[observabilidade]` — Com `regiao` na configuração, `GET /saude` traz `regiao` com esse valor.
- [ ] **C2** `[dados]` — Um nó cujo mapa lhe dá uma partição de fonte com residência em outra região não sobe, e o erro nomeia a fonte e as duas regiões.
- [ ] **C3** `[dados]` — Uma réplica (`replica_de`) de um nó com partição de fonte com residência em outra região não sobe.
- [ ] **C4** `[dados]` — Um nó sem `regiao` com partição de fonte com residência não sobe.
- [ ] **C5** `[dados]` — Um nó na região da residência sobe e aceita escritas da fonte.
- [ ] **C6** `[dados]` — Uma fonte sem residência sobe em nó de qualquer região, e em nó sem `regiao`.
- [ ] **C7** `[dados]` — `POST /receber` de uma partição de fonte com residência em outra região responde 400, e o nó não abre a partição.
- [ ] **C8** `[observabilidade]` — `medicao_nos --leitura-remota <END>` mede, para escritas aceitas pelo dono, o tempo da leitura com `ate` na réplica em `<END>`, e escreve mediana e p99.
- [ ] **C9** `[infra]` — Com `zona_da_replica`, o Terraform põe a VM `no-b-replica` nessa zona, numa sub-rede da região dela, na mesma VPC.
- [ ] **C10** `[infra]` — Com `zona_da_replica`, o balde do arrendamento é multirregional (`local_do_balde`), e os nós se acham pelo nome interno completo, com a zona.
- [ ] **C11** `[infra]` — Sem `zona_da_replica`, a rodada de `rodar.py` sobe os mesmos recursos de antes, na mesma zona.
- [ ] **C12** `[desempenho]` — Uma rodada com a réplica em outra região grava em `docs/medicoes/` a escrita com cópia exigida, a troca de decisor e a leitura remota.
- [ ] **C13** `[custo]` — Depois da rodada, `terraform state list` está vazio, e `gcloud compute instances list` não lista nenhuma VM.
- [ ] **C14** `[compatibilidade]` — Os testes de `porta/tests/porta.rs`, `replica.rs`, `replica_entre_nos.rs` e `mover_particao.rs` passam.

## Contrato técnico
- **Configuração:** `regiao` (texto, opcional) diz a região do nó. `residencia` (fonte -> região, vazio se ausente)
  diz as fontes que só ficam na sua região. A conferência é na partida, sobre as partições locais do mapa vigente
  (para a réplica, as do nó que ela copia), e em `POST /receber`.
- **Nuvem:** variáveis `zona_da_replica` (vazia: a mesma zona) e `local_do_balde` (vazio: a região dos nós). Com a
  réplica em outra região, as configurações trocam `no-X:7000` por `no-X.<zona>.c.<projeto>.internal:7000`, porque o
  DNS interno por zona só resolve o nome curto na própria zona. `rodar.py` ganha `--zona-da-replica` e passa
  `local_do_balde=US` quando as duas regiões são dos EUA.
- **Leitura remota:** escritas de `emissao` em `banco/p1`, mandadas ao nó b; para cada uma, `GET /ler` na réplica com
  `ate=<id>`; mede-se só a leitura, com a testadora na região dos nós.

## Fora de escopo
- Mais de uma região de origem por fonte (ARQUITETURA 15, questão 4).
- Testadora na região da réplica: a leitura remota é medida de quem está na região de origem, e o número inclui a ida
  à outra região.
- Residência do cofre e das camadas frias: aqui só as partições.

## Plano
1. `porta/src/lib.rs`: `regiao` e `residencia` na configuração, a conferência na partida e em `/receber`, `regiao`
   no `/saude`; `porta/tests/comum.rs` com os campos novos; `porta/tests/regioes.rs` (C1–C7).
2. `porta/examples/medicao_nos.rs`: `--leitura-remota` (C8).
3. `nuvem/variaveis.tf`, `nuvem/main.tf`, `nuvem/testadora.yaml.tftpl`, `nuvem/rodar.py`: a réplica em outra zona, a
   sub-rede dela, o balde multirregional e os nomes completos (C9–C11).
4. A rodada: `python nuvem/rodar.py --sim --zona us-central1-a --zona-da-replica us-east1-b` (C12, C13).

## Perguntas em aberto
