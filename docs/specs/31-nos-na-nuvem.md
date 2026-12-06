# 31-nos-na-nuvem

## Intenção
Os três nós saem desta máquina e passam a rodar em VMs spot do GCP, uma por nó, na mesma VPC. Uma quarta VM, a
testadora, confere o funcionamento e mede pelos endereços internos. Um comando sobe tudo, testa e derruba, e o
resultado fica num arquivo do repositório. Assim os números da spec 30 deixam de ser de nós que dividem um disco.

## Depende de
30-medicao-em-nos

## Critérios
- [ ] **C1** `[infra]` — `python nuvem/rodar.py` sobe a infraestrutura, testa e derruba sem outra intervenção além da confirmação do projeto.
- [ ] **C2** `[infra]` — Toda VM criada é spot.
- [ ] **C3** `[seguranca]` — Nenhuma VM tem IP externo.
- [ ] **C4** `[seguranca]` — A única entrada aberta é a porta 7000, e só para tráfego que vem da sub-rede dos nós. Não há SSH.
- [ ] **C5** `[infra]` — Os três nós rodam a imagem do `Dockerfile`, enviada ao Artifact Registry do projeto.
- [ ] **C6** `[dominio]` — Rodadas da VM testadora contra os endereços internos, as conferências C6 a C8 de `implantacao/cenario.py` passam: escrita por um nó que não é o dono, leitura por todos e o acordo entre nós.
- [ ] **C7** `[performance]` — `docs/medicoes/<data>-nuvem.md` traz a vazão de 64 chamadores contra os três nós, com o tipo de máquina e a zona.
- [ ] **C8** `[performance]` — O mesmo arquivo traz mediana e p99 da escrita isolada mandada ao dono e da levada a ele por outro nó.
- [ ] **C9** `[infra]` — Terminada a rodada, inclusive quando uma conferência falha, `terraform state list` volta vazio.

## Contrato técnico
- **Terraform** em `nuvem/`, com estado local. O projeto é uma variável, e o `rodar.py` a preenche com o projeto do
  gcloud. Ele mostra o projeto e espera confirmação antes do `apply`; `--sim` pula a pergunta.
- **Recursos:**
  - as APIs de Compute, Artifact Registry e IAM;
  - uma conta de serviço que só lê o repositório;
  - um repositório Docker;
  - uma VPC com uma sub-rede e acesso privado às APIs do Google;
  - uma regra de firewall;
  - quatro VMs Container-Optimized OS: `no-a`, `no-b`, `no-c` e `testadora`.
  
  Nada mais. O `destroy` não desliga as APIs.
- **Nós.**
  - Cada VM de nó roda o container da porta com `--network host`, por uma unidade systemd do cloud-init.
  - A configuração é a de `implantacao/config`, sem mudança: o DNS interno do GCP resolve `no-a`, `no-b` e `no-c` pelo
    nome curto.
  - Os dados ficam em `/var/lib/novo-db` da VM.
- **Testadora.**
  - A imagem é o alvo `testador` do `Dockerfile`, com `cenario.py`, a configuração e o binário `medicao_nos`.
  - Uma unidade systemd roda os testes assim que a imagem existe, e escreve a saída na porta serial entre marcas.
    O `rodar.py` lê essa saída com `gcloud compute instances get-serial-port-output`. Sem SSH, não há porta 22 aberta.
  - `cenario.py --nos a=URL,b=URL,c=URL --so-rede` roda só as conferências que não param containers (C6 a C8).
  - `medicao_nos --contra a=END,b=END,c=END --mapa <config> [--rotulo T]` mede contra nós que já estão no ar e
    escreve no stdout.
- **Máquinas:** `e2-standard-2` por padrão, em `us-central1-a`. As duas são variáveis.

## Fora de escopo
- A réplica entre máquinas. Ela precisa de um arrendamento fora de volume local; sugiro o GCS com criação exclusiva,
  na spec seguinte.
- Parar um nó durante o teste na nuvem: isso já foi provado nos containers (spec 27), e aqui exigiria entrar nos nós.
- Criar o projeto GCP: o projeto já existe.

## Plano
1. `implantacao/cenario.py`: `--nos` e `--so-rede`. `porta/examples/medicao_nos.rs`: `--contra`, `--mapa` e `--saida`.
2. `Dockerfile`: o alvo `testador`.
3. `nuvem/*.tf`: os recursos acima, e o cloud-init dos nós.
4. `nuvem/rodar.py`: `apply`, build e push das imagens, espera, testadora, gravação do arquivo e `destroy` num
   `finally`.
5. Rodar uma vez e guardar `docs/medicoes/<data>-nuvem.md`.

## Perguntas em aberto
