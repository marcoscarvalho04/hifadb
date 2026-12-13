# 62-memoria-captura

## Intenção
As sessões do Claude Code alimentam a memória sozinhas, pelos hooks. A captura nunca atrapalha a sessão e nunca grava
um segredo em claro.

## Depende de
61-memoria-ferramentas-mcp

## Critérios
- [ ] **C1** `[infra]` — `memoria hook` lê do stdin o JSON do hook e trata `SessionStart`, `UserPromptSubmit`,
  `PostToolUse`, `PreCompact`, `Stop` e `SessionEnd`.
- [ ] **C2** `[dominio]` — `SessionStart` cria a sessão ligada ao projeto do `cwd`. Um segundo `SessionStart` com o
  mesmo `session_id` (sessão retomada) não cria outra.
- [ ] **C3** `[dominio]` — `UserPromptSubmit` grava uma observação com o prompt.
- [ ] **C4** `[dominio]` — `PostToolUse` grava uma observação com o nome da ferramenta e um resumo da entrada
  (`file_path`, `command`, `pattern`), sem a saída da ferramenta.
- [ ] **C5** `[privacidade]` — O saneador troca por `[removido:<tipo>]` cada um destes, com um teste por padrão:
  - chaves privadas PEM;
  - tokens que começam com `sk-`, `ghp_`, `github_pat_`, `xoxb-`, `xoxp-`, `AKIA` ou `glpat-`;
  - JWTs;
  - o valor depois de `password=`, `secret=` ou `token=`.
- [ ] **C6** `[privacidade]` — O conteúdo de uma observação vai ao cofre, com a sessão como titular. O registro guarda
  só a referência.
- [ ] **C7** `[privacidade]` — Um prompt passa de 16 KiB e um resumo de ferramenta passa de 2 KiB cortados, com uma
  marca de corte.
- [ ] **C8** `[privacidade]` — Um `PostToolUse` sobre um caminho que casa com `ignorar` não gera observação. O padrão
  de `ignorar` é `.env*`, `*.pem`, `id_rsa*` e `secrets/`.
- [ ] **C9** `[confiabilidade]` — `memoria hook` sempre sai com código 0, em até 2 s de relógio, mesmo com o servidor
  fora, a entrada inválida ou o diretório ilegível.
- [ ] **C10** `[confiabilidade]` — Com o servidor indisponível, o evento vai para `<dir>/fila/`. Ele entra na memória,
  em ordem e sem duplicar, na próxima vez que o servidor sobe.
- [ ] **C11** `[dominio]` — `SessionEnd` encerra a sessão e grava a página `sessoes/<id>`, do tipo `sessao`, montada
  sem modelo de linguagem: o número de prompts, os arquivos editados, a contagem de comandos e o primeiro e o último
  prompt, cortados em 200 caracteres.
- [ ] **C12** `[confiabilidade]` — Com `MEMORIA_DESLIGADA=1` no ambiente, o hook não grava nada e sai com código 0.
- [ ] **C13** `[infra]` — `memoria instalar --hooks` acrescenta os hooks a `~/.claude/settings.json` sem mudar nenhuma
  outra chave, guarda antes uma cópia `settings.json.memoria-<data>` e, rodado duas vezes, não duplica nada.
- [ ] **C14** `[infra]` — `memoria desinstalar` tira de `~/.claude/settings.json` só o que `instalar` acrescentou.
- [ ] **C15** `[privacidade]` — O corpo e o título gravados por `memoria_escrever_pagina` passam pelo mesmo saneador.

## Contrato técnico
- **A entrada do hook** é a do Claude Code: `session_id`, `cwd`, `hook_event_name`, `transcript_path` e os campos de
  cada evento (`prompt`, `tool_name`, `tool_input`). Os arquivos editados são o `file_path` de `Edit`, `Write`,
  `MultiEdit` e `NotebookEdit`.
- **A chave de idempotência** de cada evento é `session_id` mais o hash do corpo do evento: reenviar da fila não
  duplica.
- **A fila** é um arquivo por evento, com nome ordenável (instante e sequência). A fila é drenada pelo servidor ao
  subir, antes de aceitar pedidos novos de hook.
- **O hook não espera** o servidor subir além do prazo. Se o servidor não responde em 1,5 s, o evento vai para a fila.
- **O saneador** fica num módulo próprio, sem dependência de expressões regulares: uma varredura por prefixos e
  formatos.
- **A instalação** escreve o `settings.json` de forma atômica (arquivo temporário e renomeação) e marca cada hook seu
  pelo comando, que contém o caminho do binário `memoria` seguido de `hook`.

## Fora de escopo
- Capturar a resposta do assistente: só prompts e uso de ferramentas entram.
- Indexar observações na busca: elas ficam no cofre, e a busca vê páginas (resumos e páginas escritas).
- Outros clientes além do Claude Code.

## Plano
1. `memoria/src/saneador.rs`, com os testes de cada padrão.
2. `memoria/src/hook.rs`: a leitura do evento, o prazo e a fila.
3. Domínio: os acontecimentos `sessao_iniciada`, `observacao_registrada` e `sessao_encerrada`, com o conteúdo no cofre
   (spec 54).
4. `memoria/src/resumo.rs`: o resumo da sessão sem modelo.
5. `memoria/src/instalar.rs`: `--hooks` e `desinstalar`.
6. `memoria/tests/captura.rs`: os eventos gravados de uma sessão real, anonimizados, como fixtures.

## Perguntas em aberto
