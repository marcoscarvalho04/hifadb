# 06-suite-de-conformidade

## Intenção
O comportamento do núcleo passa a ser descrito em arquivos de domínio e de cenário, independentes de linguagem, que qualquer implementação (a de referência em Python e a de Rust) precisa satisfazer.

## Depende de
01-nucleo-de-particao
02-compromisso-e-acordo
05-valores-compostos

## Critérios
- [ ] **C1** `[dominio]` — `registrar_dominio` da compra lê `conformidade/dominios/compra.json`, e `compromisso.py` não constrói nenhuma `Relacao` nem `TipoDeAcontecimento`.
- [ ] **C2** `[dominio]` — Cada arquivo em `conformidade/cenarios/` vira um teste próprio no pytest, identificado pelo nome do arquivo.
- [ ] **C3** `[dominio]` — Um cenário cuja expectativa diverge do obtido falha com uma mensagem que contém o nome do cenário, o índice do passo, o esperado e o obtido.
- [ ] **C4** `[dominio]` — Todo identificador listado em `conformidade/cobertura.json` aparece no campo `cobre` de pelo menos um passo de cenário.
- [ ] **C5** `[dominio]` — `conformidade/cobertura.json` lista os critérios de núcleo: 01.C1–C14, 02.C1–C6, 02.C10, 05.C1–C13, e 07.C5–C6 (incluídos pela spec 07).
- [ ] **C6** `[persistencia]` — Um passo `reiniciar` descarta o ecossistema em memória e cria outro só a partir dos arquivos do diretório do cenário.
- [ ] **C7** `[persistencia]` — Rodar o mesmo cenário duas vezes produz registros com as mesmas entradas, ids e instantes inclusive.
- [ ] **C8** `[dominio]` — `conformidade/LEIAME.md` descreve os passos, o relógio do cenário e a regra de divisão em partições.

## Contrato técnico
- Domínios e cenários são JSON. Valores usam o formato de `docs/formato-do-registro.md`.
- Relógio do cenário: começa em 0; cada leitura soma 1; o passo `avancar` soma n. O relógio é lido uma vez por escrita aceita e uma vez por chamada de `processar_prazos` (ver `conformidade/LEIAME.md`).
- Divisão em partições: CRC-32 (IEEE) dos bytes UTF-8 da chave de agrupamento (trecho depois do último `@`), módulo o número de partições da fonte.
- Expectativa de decisão: `aceita` e, na recusa, `regra` e `versao` comparados exatamente; `detalhes` comparados como subconjunto. Expectativa de entrada do registro também é subconjunto.
- Fica de fora o que não é núcleo: cartório, marketplace, leitores do fluxo, consulta em profundidade. Eles continuam testados só em Python.

## Fora de escopo
- O executor em Rust: vem com o núcleo em Rust, lendo os mesmos arquivos.
- Comparar registros byte a byte entre implementações: a ordem de chaves e os espaços do JSON não fazem parte do contrato.

## Plano
1. `src/ecossistema/dominio.py`: carga de domínio a partir de JSON.
2. `conformidade/dominios/`: `nucleo.json`, `compra.json`, `cadastro.json`; `compromisso.py` passa a carregar `compra.json` (C1).
3. `tests/conformidade.py` e `tests/test_conformidade.py`: executor e um teste por cenário (C2, C3, C6, C7).
4. `conformidade/cenarios/`: cenários das specs 01, 02 e 05; `conformidade/cobertura.json` (C4, C5).
5. `conformidade/LEIAME.md` (C8).

## Perguntas em aberto
