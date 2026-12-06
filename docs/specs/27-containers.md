# 27-containers

## Intenção
Cada nó roda no seu próprio container, com um disco (volume) só dele. A porta vira uma imagem que qualquer pessoa
constrói a partir do repositório. Três nós sobem com um comando, e um cenário rodado de fora, pela rede, prova que o
ecossistema dividido se comporta como um só e que um nó parado não para os outros (ARQUITETURA 14; ROTEIRO, segunda
etapa).

## Depende de
26-pedidos-entre-nos

## Critérios
- [ ] **C1** `[arquitetura]` — `docker build` na raiz do repositório produz a imagem da porta sem usar o Rust da máquina.
- [ ] **C2** `[seguranca]` — O processo da imagem roda com um usuário que não é root.
- [ ] **C3** `[performance]` — A imagem tem menos de 150 MB.
- [ ] **C4** `[arquitetura]` — O `docker-compose.yml` declara três nós que usam a mesma imagem, e cada um monta em `/dados` um volume só dele.
- [ ] **C5** `[arquitetura]` — Pela porta publicada, o `/saude` de cada nó lista só as partições que o mapa lhe dá.
- [ ] **C6** `[dominio]` — Uma escrita mandada a um container que não é o dono da partição volta aceita, com um id daquela partição.
- [ ] **C7** `[dominio]` — Cada um dos três containers devolve, em `/ler`, o valor escrito em qualquer partição.
- [ ] **C8** `[dominio]` — Um acordo cujos passos são gravados em containers diferentes chega à situação `confirmado`.
- [ ] **C9** `[dominio]` — Com o container do nó b parado, uma escrita para uma partição dele volta 503, e a resposta nomeia o nó b.
- [ ] **C10** `[dominio]` — Com o container do nó b parado, uma escrita para uma partição do nó a volta aceita.
- [ ] **C11** `[persistencia]` — O container do nó b, removido e criado de novo com o mesmo volume, devolve o valor escrito antes.
- [ ] **C12** `[arquitetura]` — `docker compose stop` de um nó termina em menos de 5 s.

## Contrato técnico
- **Imagem.** O `Dockerfile` fica na raiz e tem dois estágios:
  - a construção usa `rust:1-slim-bookworm`, com o cache do registro de crates e do `target`;
  - a execução usa `debian:bookworm-slim`, com o usuário `porta` (uid 10001), o volume `/dados` e a porta 7000.
  - O comando é `porta <configuração>`.
  - O `build.rs` do núcleo lê `conformidade/`, que entra no contexto de construção.
- **Implantação.** Tudo fica em `implantacao/`:
  - `docker-compose.yml` declara os nós `no-a`, `no-b` e `no-c`, publicados em 7001, 7002 e 7003, com `init: true`
    para o sinal de parada chegar ao processo;
  - `config/no-<x>.json` é a configuração de cada nó, igual entre os três a não ser por `nos.este`;
  - `config/dominio.json` é o domínio da compra, com o acordo e o cartório.
- **Mapa.** O banco tem três partições, uma por nó. O cartório fica no nó a, e o marketplace no nó c.
- **Cenário.** `python implantacao/cenario.py` sobe tudo do zero (volumes novos) e confere C1–C12 pela rede publicada.
  Termina com 0 só se todas as conferências passam. Com `--manter`, deixa os containers no ar.
- Os tokens das configurações são de demonstração. Numa implantação real, cada configuração vem de um segredo.

## Fora de escopo
- Máquinas físicas diferentes e discos diferentes: os containers dividem a máquina e o disco do Docker. A separação
  provada aqui é de processo, rede e volume.
- Orquestrador (Kubernetes ou similar), descoberta de nós e mapa mudando com o ecossistema no ar.
- Réplica e troca de decisor em containers: spec 29.

## Plano
1. `Dockerfile` e `.dockerignore` (C1–C3).
2. `implantacao/docker-compose.yml` e `implantacao/config/` (C4, C12).
3. `implantacao/cenario.py` (C5–C11, e confere C1–C4 e C12).

## Perguntas em aberto
