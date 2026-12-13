# 67-memoria-avaliacao

## Intenção
Provar com números que a memória ajuda: as mesmas perguntas, com gabarito, ao Claude Code com e sem a memória.

## Depende de
65-memoria-sentido-no-binario, 66-memoria-consolidar

## Critérios
- [ ] **C1** `[dados]` — `exemplos/memoria/corpus/` traz o histórico de um projeto inventado: pelo menos 40 páginas e
  10 sessões, sem nenhum dado de trabalho real.
- [ ] **C2** `[dados]` — `exemplos/memoria/perguntas.json` traz pelo menos 20 perguntas com gabarito, cada uma
  respondível só pelo corpus.
- [ ] **C3** `[dados]` — Pelo menos metade das perguntas não usa nenhuma palavra significativa do título da página que
  as responde.
- [ ] **C4** `[infra]` — `avaliar.py` carrega o corpus num `MEMORIA_DIR` temporário e recusa rodar se o diretório for o
  `~/.memoria`.
- [ ] **C5** `[infra]` — Cada pergunta roda com `claude -p` em duas bases: com o MCP `memoria` e sem ele.
- [ ] **C6** `[infra]` — Com a feature `sentido` compilada, roda também a base `memoria+sentido`.
- [ ] **C7** `[dados]` — A correção é feita pelo gabarito (valor exato ou trecho obrigatório), sem modelo julgando.
- [ ] **C8** `[observabilidade]` — O relatório em `docs/medicoes/<data>-memoria.md` traz, por base e por pergunta, o
  acerto, as chamadas de ferramenta, os tokens e o custo.
- [ ] **C9** `[dados]` — A base com a memória acerta pelo menos 90% das perguntas.
- [ ] **C10** `[dados]` — A base sem a memória acerta no máximo 20%, o que mostra que as perguntas dependem do corpus.

## Contrato técnico
- **O corpus é carregado pelas mesmas ferramentas que o agente usa**, e não por baixo: páginas por
  `memoria_escrever_pagina` e sessões pelos eventos de hook gravados.
- **Cada pergunta roda em sessão nova**, com `MEMORIA_DESLIGADA=1` para que a avaliação não se capture. A base sem a
  memória roda com `--strict-mcp-config` e sem o servidor `memoria`.
- **O roteiro segue o padrão de `exemplos/camara/avaliar.py`:** rodadas gravadas, `--perguntas` e `--so-relatorio`.
- **Rodar custa uso da assinatura do Claude Code.** Uma rodada só começa com autorização do humano.

## Fora de escopo
- Comparar com o ai-memory de outro autor: a avaliação mede a memória contra a ausência dela.
- Avaliar com o Codex: entra depois, se a primeira rodada justificar.

## Plano
1. `exemplos/memoria/corpus/`: o projeto inventado (páginas e sessões).
2. `exemplos/memoria/perguntas.json` e a checagem de C3.
3. `exemplos/memoria/avaliar.py`: a carga, as bases, a correção e o relatório.
4. `tests/test_memoria_avaliacao.py`: C1 a C4 e C7, sem chamar modelo.
5. A rodada real, autorizada, e a medição.

## Perguntas em aberto
