# 63-memoria-briefing-e-handoff

## Intenção
Toda sessão nova do Claude Code começa sabendo o que importa no projeto e o que a sessão anterior deixou pendente.

## Depende de
62-memoria-captura

## Critérios
- [ ] **C1** `[contrato-hook]` — No `SessionStart`, `memoria hook` escreve no stdout um JSON com
  `hookSpecificOutput.hookEventName` igual a `"SessionStart"` e o briefing em `hookSpecificOutput.additionalContext`.
- [ ] **C2** `[dominio]` — O briefing traz as páginas fixadas do projeto e de `_global`.
- [ ] **C3** `[dominio]` — O briefing traz as páginas de tipo `regra` e `decisao` do projeto, das mais recentes para as
  mais antigas.
- [ ] **C4** `[dominio]` — O briefing traz o resumo das 3 últimas sessões encerradas do projeto.
- [ ] **C5** `[dominio]` — O briefing traz os handoffs abertos do projeto, cada um com id e texto.
- [ ] **C6** `[performance]` — O briefing tem no máximo `briefing_caracteres` caracteres (padrão 8.000). O que não cabe
  sai da menor prioridade para a maior, e uma linha final diz quantos itens ficaram de fora.
- [ ] **C7** `[seguranca]` — O briefing vem dentro de uma marcação que o declara histórico e não instrução.
- [ ] **C8** `[performance]` — Com o servidor no ar e 1.000 páginas no projeto, o hook de `SessionStart` responde em
  menos de 1 s.
- [ ] **C9** `[dominio]` — `memoria_handoff_abrir` cria um handoff com texto e prazo (padrão: 7 dias) e devolve o id.
- [ ] **C10** `[dominio]` — `memoria_handoff_aceitar` com um id aberto devolve o texto e fecha o handoff.
- [ ] **C11** `[dominio]` — Uma segunda aceitação do mesmo handoff é recusada pelo núcleo, pela invariante de
  `aberto`.
- [ ] **C12** `[dominio]` — Um handoff vencido não aparece no briefing nem em `memoria_handoff_listar`.
- [ ] **C13** `[dominio]` — `memoria_handoff_listar` lista os handoffs abertos do projeto.
- [ ] **C14** `[dominio]` — Uma sessão que ficou aberta sem `SessionEnd` é encerrada como `interrompida`, com resumo,
  no próximo `SessionStart` do mesmo projeto.
- [ ] **C15** `[confiabilidade]` — Com `MEMORIA_DESLIGADA=1`, o `SessionStart` não escreve nada no stdout.

## Contrato técnico
- **A ordem de prioridade do briefing** é esta: handoffs abertos, páginas fixadas, regras, decisões e, por último, as
  sessões recentes. O corte começa pelo fim da lista.
- **"Aceitar uma vez só" é o núcleo quem garante.** `handoff_aberto` faz `aberto += 1`, `handoff_aceito` faz
  `aberto -= 1`, e a relação tem a invariante `>= 0`. A segunda aceitação é uma recusa do decisor, não uma checagem no
  cliente.
- **O vencimento** usa `prazo_campo` e `ao_vencer` do domínio: o acontecimento `handoff_vencido` zera `aberto`.
- **O briefing é montado no servidor** por uma rota da memória, para que o hook faça um pedido só.

## Fora de escopo
- Handoff entre projetos diferentes.
- Briefing escrito por modelo de linguagem: o briefing é montado por regras.

## Plano
1. Domínio: `handoff_aberto`, `handoff_aceito` e `handoff_vencido`, com a invariante e o prazo.
2. `memoria/src/briefing.rs`: a seleção, a prioridade e o corte.
3. `memoria/src/hook.rs`: a saída do `SessionStart` e o encerramento das sessões interrompidas.
4. `memoria/src/ferramentas.rs`: as três ferramentas de handoff.
5. `memoria/tests/briefing.rs` e `memoria/tests/handoff.rs`.

## Perguntas em aberto
