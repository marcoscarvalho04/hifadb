# 24-medicao-final

## Intenção
Cada meta de desenho da ARQUITETURA (seção 12) passa a ter um número medido, gerado por um programa que qualquer pessoa roda de novo. Entram também as peças que o roteiro trouxe (réplica, troca de decisor, colunar, camadas). Uma meta que o núcleo não cumpre é registrada como não atingida, com o motivo. Ninguém escolhe o número.

## Depende de
23-replica-e-troca-de-decisor

## Critérios
- [ ] **C1** `[arquitetura]` — `cargo run --release --example medicao_final -p porta` grava `docs/medicoes/<data>-final.md` sem intervenção.
- [ ] **C2** `[performance]` — O arquivo traz mediana e p99 de uma escrita isolada pela porta sem réplica.
- [ ] **C3** `[performance]` — O arquivo traz mediana e p99 de uma escrita isolada pela porta com uma réplica exigida.
- [ ] **C4** `[performance]` — O arquivo traz a vazão de 64 chamadores concorrentes com uma réplica exigida.
- [ ] **C5** `[performance]` — O arquivo traz mediana e p99 do tempo entre a resposta de uma escrita e a chegada do aviso a um inscrito que espera com `/avisos?esperar`.
- [ ] **C6** `[performance]` — O arquivo traz mediana e p99 do tempo para o leitor de vizinhança tornar atravessável o sentido de volta de uma escrita nova.
- [ ] **C7** `[performance]` — O arquivo traz, com 100.000 entidades já indexadas, o tempo para uma entidade nova que casa por identificador virar entendimento.
- [ ] **C8** `[performance]` — O arquivo traz a porcentagem de acontecimentos decididos numa partição só, num fluxo de pedidos que cruza produto, pedido e conta.
- [ ] **C9** `[performance]` — O arquivo traz o tempo sem escrita durante uma troca de decisor: do decisor parado até a primeira escrita aceita na réplica.
- [ ] **C10** `[performance]` — O arquivo traz o tempo de `agregar` sobre uma relação com 100.000 linhas na projeção colunar.
- [ ] **C11** `[performance]` — O arquivo traz a mediana da leitura de uma entrada fria e de uma morna.
- [ ] **C12** `[arquitetura]` — Na tabela da seção 12 da ARQUITETURA, nenhuma célula "Medido" fica vazia.
- [ ] **C13** `[arquitetura]` — Cada meta não atingida aparece como não atingida, com o motivo, na tabela ou na lista "O que os números pedem".

## Contrato técnico
- `porta/examples/medicao_final.rs`. Usa a porta por HTTP quando a meta é de quem chama (C2–C5, C9), e o núcleo direto quando a meta é de um componente (C6–C8, C10, C11).
- Latências vêm de pelo menos 200 amostras, menos na troca de decisor (5 trocas). O arquivo diz o número de amostras de cada medida.
- Arrendamento da troca: 1.000 ms, o valor que a medição declara.
- A inferência semântica não é medida: ela fica com agentes externos (ROTEIRO, decisão 4). A célula dela diz isso.

## Fora de escopo
- Várias máquinas e discos: a medição é desta máquina, e o arquivo diz qual.
- Otimizar o que a medição mostrar: o que os números pedem vira lista, não código nesta spec.

## Plano
1. `porta/examples/medicao_final.rs`: as medidas C2–C11 e a gravação do arquivo (C1).
2. Rodar em release e guardar o arquivo em `docs/medicoes/`.
3. `ARQUITETURA.md`, seção 12: preencher "Medido" e refazer "O que os números pedem" (C12, C13).

## Perguntas em aberto
