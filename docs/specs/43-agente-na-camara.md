# 43-agente-na-camara

## Intenção
Um agente real (Claude Sonnet 5.5) responde perguntas sobre os dados da Câmara de 2024 duas vezes: usando o
ecossistema pela porta (`/ler`, `/por-que`, `/atravessar`) e usando os mesmos dados num SQLite. O acerto, as chamadas, os
tokens e o tempo de cada um, contra um gabarito, mostram se o ecossistema ajuda um agente a recuperar informação.

## Depende de
42-carga-da-camara

## Critérios
- [ ] **C1** `[avaliacao]` — `exemplos/camara/perguntas.py` gera `exemplos/camara/perguntas.json` com 20 perguntas, cada
  uma com categoria, a marca de se o texto traz o identificador da entidade, e o gabarito calculado por uma consulta SQL
  que fica escrita junto da pergunta.
- [ ] **C2** `[avaliacao]` — Metade das perguntas traz no texto o identificador da entidade de partida (`deputado:<id>`,
  `votacao:<id>`); a outra metade só nomes, como uma pessoa perguntaria.
- [ ] **C3** `[agente]` — Contra o ecossistema, o agente tem só as ferramentas `ler`, `por_que` e `atravessar`, que chamam
  a porta com o token `t-agente-camara`.
- [ ] **C4** `[agente]` — Contra o SQLite, o agente tem só `esquema` e `consultar_sql`, e a conexão é só de leitura: uma
  escrita pedida pelo agente volta como erro e não muda o arquivo.
- [ ] **C5** `[agente]` — As duas bases usam o mesmo modelo (`claude-sonnet-5-5`), o mesmo esforço, a mesma descrição do
  domínio e dos nomes das entidades, a mesma ferramenta de resposta e os mesmos limites.
- [ ] **C6** `[agente]` — O resultado de uma ferramenta acima de 20.000 caracteres chega ao agente cortado, com o aviso
  de quantos caracteres ficaram de fora.
- [ ] **C7** `[agente]` — Um erro da porta ou do SQLite volta ao agente como resultado de erro, e o laço continua.
- [ ] **C8** `[agente]` — Uma pergunta termina quando o agente chama `responder`, ou ao fim de 25 chamadas de ferramenta,
  contada então como errada.
- [ ] **C9** `[avaliacao]` — A correção é determinística: compara as entidades e o valor de `responder` com o gabarito,
  sem outro modelo julgando.
- [ ] **C10** `[avaliacao]` — Cada execução de uma pergunta grava em `dados/camara/rodadas/<rodada>/` a transcrição, as
  chamadas, os tokens de entrada e saída e o tempo.
- [ ] **C11** `[avaliacao]` — `exemplos/camara/avaliar.py` roda as perguntas nas duas bases, e aceita escolher perguntas
  e base.
- [ ] **C12** `[medicao]` — `docs/medicoes/<data>-agente.md` traz, por base, o acerto, as chamadas, os tokens, o tempo e
  o custo estimado; e o acerto por categoria e por presença do identificador.
- [ ] **C13** `[agente]` — Com um cliente falso no lugar da API, o laço roda uma pergunta de ponta a ponta nas duas bases,
  contra um nó real carregado com o recorte de `tests/dados/camara/`.

## Contrato técnico
- SDK `anthropic` (grupo `agente` do `pyproject.toml`), laço manual sobre `messages.create`: a avaliação precisa medir
  cada chamada. Raciocínio adaptativo (o padrão do Sonnet 5.5 sem `thinking`), esforço `medium`, `fallbacks: "default"` (beta `server-side-fallback-2026-07-01`).
- `responder(entidades: lista de identificadores, valor: texto)`. Valor numérico compara por número (dinheiro em
  reais, como as perguntas pedem; contagem); data compara por `AAAA-MM-DD`; texto, sem acento e sem caixa.
- O identificador no SQLite é o mesmo do ecossistema sem o prefixo (`220633` ⇔ `deputado:220633`); a resposta é sempre
  com o prefixo.

## Fora de escopo
- Mudar o ecossistema pelo que a avaliação mostrar: o resultado vira a próxima spec, se pedir.
- Outros modelos e repetições para variância: uma rodada por base nesta spec.
- Busca textual ou por nome na porta: a avaliação mede o ecossistema como está.

## Plano
1. `exemplos/camara/perguntas.py` e `perguntas.json`.
2. `exemplos/camara/ferramentas.py`: as duas bases, com corte e erros.
3. `exemplos/camara/agente.py`: o laço, a correção, a gravação.
4. `exemplos/camara/avaliar.py` e o relatório.
5. `tests/test_agente_camara.py` com o cliente falso.
6. Rodada real e medição.

## Perguntas em aberto
