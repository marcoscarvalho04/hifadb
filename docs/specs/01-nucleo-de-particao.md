# 01-nucleo-de-particao

## Intenção
Um sistema consegue escrever um acontecimento numa partição soberana e ler o estado resultante na superfície, com regras determinísticas, recusa explicada, histórico e recuperação pelo registro (MANIFESTO P1, P2, P3, P12, P24, P25; MODELO 3–5, 9; ARQUITETURA 3–4).

## Depende de
nenhuma

## Critérios
- [ ] **C1** `[dominio]` — Dado `cartao:4411` com `limite_disponivel` = 5000 BRL, uma `reserva` aceita de 1800 BRL faz `ler(cartao:4411, limite_disponivel)` devolver 3200 BRL.
- [ ] **C2** `[dominio]` — Uma `reserva` que deixaria `limite_disponivel` negativo é recusada, e `ler(cartao:4411, limite_disponivel)` continua devolvendo o valor anterior.
- [ ] **C3** `[dominio]` — A recusa por invariante traz o nome da regra (`nunca_negativo`), a versão da regra e o valor que o estado assumiria.
- [ ] **C4** `[seguranca]` — Uma `reserva` cujo autor não está na permissão do tipo de acontecimento é recusada, e o registro da partição não ganha nenhuma entrada.
- [ ] **C5** `[seguranca]` — Uma `reserva` com propósito diferente de `autorizar_pagamento` é recusada, e o registro da partição não ganha nenhuma entrada.
- [ ] **C6** `[dominio]` — Uma escrita aceita acrescenta exatamente uma entrada ao registro da partição, contendo tipo, papéis, dados, autor, fonte, propósito e instante.
- [ ] **C7** `[dominio]` — Depois de uma `reserva` aceita no instante t, `ler_em(cartao:4411, limite_disponivel, t-1)` devolve o valor anterior a ela.
- [ ] **C8** `[dominio]` — Repetir uma escrita com a mesma chave de idempotência devolve a mesma decisão da primeira vez, sem alterar estado nem registro.
- [ ] **C9** `[dominio]` — `simular` devolve a decisão que a escrita teria, e o registro e o estado da partição ficam idênticos ao que eram antes.
- [ ] **C10** `[persistencia]` — Uma partição nova, criada apenas a partir do arquivo de registro de outra, devolve em `ler` os mesmos valores que a original.
- [ ] **C11** `[dominio]` — Depois de uma escrita aceita, `ligacoes_de(<acontecimento>)` contém uma ligação para cada papel declarado, apontando para a entidade do papel.
- [ ] **C12** `[dominio]` — Um tipo de acontecimento da fonte `marketplace` cujo efeito altera uma relação cuja dona é `banco` é recusado.
- [ ] **C13** `[dominio]` — Com duas partições na fonte `banco`, uma escrita roteada para a entidade de uma delas não acrescenta nenhuma entrada ao registro da outra.
- [ ] **C14** `[dominio]` — Um efeito que soma um valor `quantidade` a uma relação `dinheiro(BRL)` faz a escrita ser recusada por incompatibilidade de unidade.

## Contrato técnico
- Python 3.12, só biblioteca padrão no código; `pytest` só para os testes, via `uv`.
- Regras são **dados declarativos** (estruturas Python), não código arbitrário: permissão (autores, propósito), efeitos (`papel.relação op campo_dos_dados`, com `op` em `+=`, `-=`, `=`), invariantes na relação (`op` de comparação com constante). Isso garante determinismo e localidade (MODELO 9.4).
- Valores sempre com unidade (`Valor(quantia, unidade)`); dinheiro em centavos inteiros, nunca `float`.
- Relógio injetável (função que devolve o instante), para os testes controlarem o tempo.
- Registro de cada partição em arquivo JSONL, uma linha por acontecimento aceito, acrescentado e com `flush` antes da confirmação.
- Partições não compartilham estado. Elas só são acessadas pelo `Ecossistema`, que roteia por fonte e por hash estável da identidade da entidade âncora.

## Fora de escopo
- Compromissos, captura, expiração e acordo entre fontes: spec 02.
- Fluxo de mudanças, sentido de volta das ligações, avisos e consulta em profundidade: spec 03.
- Replicação, várias máquinas, cotas e fotografias: só depois de o modelo ser provado numa máquina.
- Parser de linguagem de regras: as regras são declaradas em Python por enquanto.
- Cofre e titularidade: não são necessários para provar o núcleo.

## Plano
1. `pyproject.toml`: projeto `ecossistema`, Python 3.12, `pytest` como dependência de desenvolvimento.
2. `src/ecossistema/modelo.py`: `Valor`, `Acontecimento`, `Afirmação`, `Relação`, `TipoDeAcontecimento`, `Efeito`, `Invariante`, `Permissão`, `Decisão`, `Recusa`.
3. `src/ecossistema/regras.py`: decisão pura `decidir(tipo, acontecimento, ler_estado) -> Decisão` na ordem permissão → dados → efeitos → invariantes (C2–C5, C12, C14).
4. `src/ecossistema/particao.py`: `Partição` com decisor, estado com histórico, registro JSONL, idempotência, simulação, ligações de ida, recuperação a partir do registro (C1, C6–C11).
5. `src/ecossistema/ecossistema.py`: `Ecossistema` com fontes, relações, tipos de acontecimento e roteamento para partições (C13).
6. `tests/test_nucleo.py`: um teste por critério, com o caso do cartão.

## Perguntas em aberto
