# 66-memoria-consolidar

## Intenção
As sessões viram conhecimento durável: decisões, armadilhas e procedimentos escritos pelo Claude Code ou pelo Codex
que já estão na máquina, sem chave de API.

## Depende de
63-memoria-briefing-e-handoff

## Critérios
- [ ] **C1** `[dominio]` — `memoria consolidar --sessao <id>` monta o pedido com o resumo e as observações da sessão e
  chama o executor configurado.
- [ ] **C2** `[infra]` — O executor é `claude` (`claude -p --output-format json`) por padrão, ou `codex`
  (`codex exec`) quando `consolidar.executor` diz isso.
- [ ] **C3** `[confiabilidade]` — Sem o executor no PATH, o comando termina com um erro que diz qual executor faltou, e
  nada é gravado.
- [ ] **C4** `[confiabilidade]` — O executor roda com `MEMORIA_DESLIGADA=1` no ambiente, e a sessão dele não é
  capturada pelos hooks.
- [ ] **C5** `[confiabilidade]` — Uma resposta fora do formato `{"paginas": [{"caminho", "titulo", "corpo", "tipo"}]}`
  não grava nada. O erro mostra o começo do que foi recebido, e a sessão continua pendente.
- [ ] **C6** `[seguranca]` — Uma página de tipo `regra` vinda do executor não é gravada como regra: vira `nota`, com o
  título prefixado por "Proposta de regra:".
- [ ] **C7** `[dominio]` — As páginas do consolidador têm como autor `consolidador:<executor>`, e `memoria_por_que`
  mostra a sessão de origem.
- [ ] **C8** `[dominio]` — Consolidar a mesma sessão duas vezes não cria páginas repetidas. Uma página só ganha versão
  nova quando o corpo muda.
- [ ] **C9** `[privacidade]` — O texto enviado ao executor passa de novo pelo saneador.
- [ ] **C10** `[confiabilidade]` — O executor tem um tempo limite (padrão 300 s). Quando ele estoura, o processo é
  encerrado e nada é gravado.
- [ ] **C11** `[dominio]` — Com `consolidar.automatico = true`, cada `SessionEnd` dispara a consolidação em segundo
  plano, e o hook continua saindo em até 2 s. O padrão é `false`.
- [ ] **C12** `[dominio]` — `memoria consolidar --pendentes` consolida, uma de cada vez, as sessões encerradas que
  ainda não foram consolidadas.
- [ ] **C13** `[observabilidade]` — `memoria estado` mostra quantas sessões estão pendentes de consolidação e a última
  falha.

## Contrato técnico
- **O texto do pedido** fica em `memoria/consolidar.md`, embutido no binário. Ele pede só JSON e lista os tipos
  aceitos (`decisao`, `armadilha`, `procedimento` e `nota`).
- **Os testes não chamam modelo nenhum:** usam um executor falso, um script no PATH do teste que devolve respostas
  fixas, válidas e inválidas.
- **O executor manda o texto ao provedor dele**, como a própria sessão do Claude Code já fez. O humano aceitou esse
  caminho (resposta 4, 2026-12-13). Nada mais sai da máquina.

## Fora de escopo
- Chamar a API da Anthropic ou da OpenAI diretamente: o caminho é o executor de linha de comando.
- Reescrever páginas escritas à mão: o consolidador só cria e atualiza as próprias.

## Plano
1. `memoria/src/consolidar.rs`: a montagem do pedido, a chamada com tempo limite e a validação da resposta.
2. Domínio: `sessao_consolidada` e o autor do consolidador.
3. O disparo automático no `SessionEnd`, em processo destacado.
4. `memoria/tests/consolidar.rs`, com o executor falso.

## Perguntas em aberto
