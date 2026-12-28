# 71-memoria-esperar-a-vizinhanca

## Intenção
A consolidação e o fechamento de sessões interrompidas leem pela travessia, que depende do leitor de vizinhança. Numa
máquina carregada, esse leitor fica atrás do registro por segundos, e as duas leituras perdem o que acabou de ser
gravado. Antes de ler, as duas esperam a vizinhança alcançar o registro, com um limite.

## Depende de
70-memoria-consolidar-a-cada-n

## O que já se sabe (lido no código e medido)
- A consolidação lê as observações da sessão com `atravessar_desde` (`consolidar.rs`, `observacoes_da_sessao`). Sem
  observação lida não há corte, e sem corte o `consolidado.json` não é gravado.
- A rodada automática (spec 70) dispara logo depois da escrita que contou a N-ésima observação: é exatamente quando a
  vizinhança ainda pode não ter alcançado o registro.
- O `SessionStart` fecha as sessões abertas do projeto com uma travessia de `sessao_iniciada` e `sessao_encerrada`
  (`hook.rs`, `interromper_abertas`). Uma sessão que a travessia ainda não vê não é fechada, e nenhum outro hook volta
  a procurá-la.
- `GET /saude` traz `atraso.vizinhanca`, as entradas do registro que o leitor de vizinhança ainda não leu.
- Medido em 2026-12-19, no Linux, com o processo preso a 2 núcleos (`taskset -c 0,1`): `consolidar.rs` C9
  (`c9_pagina_alheia_com_a_sessao_aberta`) falhou 1 vez em 3, também com o código anterior às mudanças do PR 2. No
  GitHub Actions (`ubuntu-latest`), falharam C9 de `consolidar.rs` e `c10_c13_esquecer_projeto_e_estado` de
  `esquecimento.rs`, os dois esperando algo que a travessia não via.
- O hook tem prazo de 1 s para falar com o servidor (`PRAZO_DO_SERVIDOR`), e o briefing do `SessionStart` usa o mesmo
  prazo depois do fechamento das sessões abertas.

## Critérios
- [ ] **C1** `[confiabilidade]` — `cliente::esperar_a_vizinhanca` consulta `/saude` até `atraso.vizinhanca` ser `0`
  ou o limite passar, e devolve se alcançou. Uma resposta sem `atraso.vizinhanca`, ou um erro, não conta como alcançado.
- [ ] **C2** `[confiabilidade]` — `memoria consolidar` espera a vizinhança por até 30 s antes de ler as observações. Se
  o limite passar, a rodada segue com o que a travessia tiver e avisa no stderr, como antes desta spec.
- [ ] **C3** `[desempenho]` — No `SessionStart`, o hook espera a vizinhança por no máximo metade do que sobra do prazo
  dele, e o briefing continua saindo dentro do prazo.
- [ ] **C4** `[confiabilidade]` — Com o processo de testes preso a 1 e a 2 núcleos, `cargo test -p memoria --test
  consolidar --test esquecimento` passa em todas as rodadas (medido: 4 rodadas com 2 núcleos e 1 com 1 núcleo).
- [ ] **C5** `[confiabilidade]` — `cargo test --workspace` passa no CI em `ubuntu-latest` e em `windows-latest`.
