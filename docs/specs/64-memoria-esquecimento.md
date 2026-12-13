# 64-memoria-esquecimento

## Intenção
A memória não cresce sem fim. O que não é usado esfria e sai do caminho, o que vence some das respostas, e o que não
deveria ter sido guardado pode ficar ilegível de verdade.

## Depende de
63-memoria-briefing-e-handoff

## Critérios
- [ ] **C1** `[dominio]` — Cada `memoria_ler_pagina` soma 1 aos `acessos` da página e registra o instante do acesso.
- [ ] **C2** `[dominio]` — Uma página com `expira` no passado não aparece em `memoria_buscar`, `memoria_recentes` nem no
  briefing.
- [ ] **C3** `[dominio]` — `memoria varrer` arquiva as páginas de tipo `sessao` sem acesso há mais de 30 dias e as de
  tipo `nota` sem acesso há mais de 90 (configuráveis).
- [ ] **C4** `[dominio]` — A varredura nunca arquiva páginas de tipo `regra`, `decisao`, `procedimento` ou `armadilha`,
  nem páginas fixadas.
- [ ] **C5** `[dominio]` — Uma nota criada há mais de 90 dias, mas acessada nos últimos 90, não é arquivada.
- [ ] **C6** `[dominio]` — Uma página arquivada não aparece em `memoria_buscar`, `memoria_recentes` nem no briefing.
- [ ] **C7** `[dominio]` — `memoria_ler_pagina` pelo caminho devolve a página arquivada, marcada como arquivada.
- [ ] **C8** `[dominio]` — `memoria_restaurar` devolve uma página arquivada às respostas.
- [ ] **C9** `[privacidade]` — Depois de `memoria esquecer --sessao <id>`, nenhuma leitura devolve o conteúdo das
  observações daquela sessão. A resposta diz quantas observações foram afetadas.
- [ ] **C10** `[privacidade]` — `memoria esquecer --projeto <id>` esquece todas as sessões do projeto e arquiva as
  páginas dele.
- [ ] **C11** `[privacidade]` — Depois de esquecer uma sessão, o texto de nenhuma das suas observações aparece em claro
  em nenhum arquivo do diretório, numa busca pelos bytes.
- [ ] **C12** `[confiabilidade]` — A varredura roda ao subir o servidor e, com ele no ar, a cada 24 h.
- [ ] **C13** `[observabilidade]` — `memoria estado` mostra quantas páginas estão arquivadas e quantas sessões foram
  esquecidas.

## Contrato técnico
- **Arquivar é um acontecimento** (`pagina_arquivada`, `pagina_restaurada`). Nada se apaga do registro: a página
  arquivada continua no histórico e no `por-que`.
- **Esquecer é o esquecimento do titular** (spec 53): a chave da sessão no cofre é destruída, e o conteúdo fica
  ilegível em todos os lugares ao mesmo tempo.
- **O vencimento de `expira`** usa `prazo_campo` e `ao_vencer`, com `ao_vencer` igual a `pagina_arquivada`.
- **O acesso por leitura** é uma escrita a mais. As escritas de acesso de uma mesma página são juntadas em lote, e não
  vão a cada busca: só `memoria_ler_pagina` conta como acesso.

## Fora de escopo
- Apagar de verdade o corpo de uma página: o registro é imutável. As páginas passam pelo saneador antes de serem
  gravadas (spec 62, C15).
- Juntar páginas quase iguais e apontar contradições: fica para depois da avaliação.

## Plano
1. Domínio: `pagina_acessada`, `pagina_arquivada` e `pagina_restaurada`, e o prazo de `expira`.
2. `memoria/src/varredura.rs`: as regras de C3 a C5 e o agendamento.
3. Filtro de arquivadas e vencidas em `buscar`, `recentes` e no briefing.
4. `memoria esquecer`, sobre `/esquecer` da porta.
5. `memoria/tests/esquecimento.rs`, com o tempo do mundo controlado nos acontecimentos.

## Perguntas em aberto
