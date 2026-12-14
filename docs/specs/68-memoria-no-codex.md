# 68-memoria-no-codex

## Intenção
A memória também se instala no Codex, por um parâmetro do `instalar`, e se desinstala só dele: sai apenas o que a
memória pôs no Codex, e todo o resto da configuração do Codex e do Claude Code continua como estava.

## Depende de
63-memoria-briefing-e-handoff

## Critérios
- [ ] **C1** `[infra]` — `memoria instalar --codex --hooks` acrescenta a `~/.codex/hooks.json` uma entrada para
  `SessionStart`, `UserPromptSubmit`, `PostToolUse`, `PreCompact`, `Stop` e `SessionEnd`, cada uma com o comando da
  memória seguido de `hook --agente codex`.
- [ ] **C2** `[infra]` — Depois de `instalar --codex --hooks`, todas as entradas que já estavam no `hooks.json` continuam
  presentes e com o mesmo conteúdo JSON.
- [ ] **C3** `[infra]` — `instalar --codex --hooks` guarda antes uma cópia `hooks.json.memoria-<data>`, grava de forma
  atômica e, rodado duas vezes, não duplica nada.
- [ ] **C4** `[infra]` — Sem `~/.codex/hooks.json`, `instalar --codex --hooks` o cria só com as entradas da memória. Um
  `hooks.json` que não é JSON válido não é tocado, e o comando termina com erro.
- [ ] **C5** `[infra]` — `memoria instalar --codex --mcp` mostra o comando `codex mcp add memoria -- <caminho absoluto>
  mcp` e só o executa com `--sim`.
- [ ] **C6** `[infra]` — `memoria desinstalar --codex` tira do `hooks.json` só as entradas da memória e roda
  `codex mcp remove memoria`. As outras entradas de hook continuam iguais, com o mesmo conteúdo JSON.
- [ ] **C7** `[infra]` — `desinstalar --codex` não altera `~/.claude/settings.json`, e `desinstalar` sem `--codex` não
  altera nada em `~/.codex/`.
- [ ] **C8** `[seguranca]` — Nenhum caminho da memória escreve direto em `~/.codex/config.toml`. O registro do MCP só
  passa por `codex mcp add` e `codex mcp remove`.
- [ ] **C9** `[infra]` — O comando gravado no `hooks.json` roda no shell que o Codex usa para hooks (PowerShell no
  Windows, `sh` em unix): executado por esse shell com um evento válido, termina com código 0 e grava o evento.
- [ ] **C10** `[dominio]` — Um evento de hook do Codex, no formato da versão suportada, cria a sessão e grava as
  observações de prompt e de ferramenta, como na spec 62.
- [ ] **C11** `[dominio]` — A sessão registra o agente que a gerou (`codex` ou `claude-code`), e `memoria_por_que` de
  uma página de sessão mostra esse agente.
- [ ] **C12** `[dominio]` — O resumo de uma sessão do Codex conta os arquivos editados pelos cabeçalhos do `apply_patch`
  (`*** Add File:`, `*** Update File:` e `*** Delete File:`) e conta os comandos de shell.
- [ ] **C13** `[contrato-hook]` — O `SessionStart` do Codex recebe o briefing em
  `hookSpecificOutput.additionalContext`.
- [ ] **C14** `[privacidade]` — O saneador e a lista `ignorar` valem para os eventos do Codex. O teste usa um segredo no
  prompt e um `.env` num `apply_patch`.
- [ ] **C15** `[confiabilidade]` — `memoria hook` sem `--agente` continua tratando o evento como do Claude Code, então
  as instalações já feitas continuam funcionando.

## Contrato técnico
- **O formato dos eventos do Codex** (nomes dos campos, nomes das ferramentas, entrada do `apply_patch` e do shell, e a
  saída do `SessionStart`) é tirado do código-fonte aberto do Codex (`openai/codex`) da versão instalada aqui
  (`codex-cli 0.154.0`) e conferido numa sessão real do Codex instalado (uso autorizado pelo humano em 2026-12-14).
  A sessão real grava os eventos que o Codex manda, e eles viram os fixtures da suíte. Ela roda com um `CODEX_HOME`
  temporário e nunca altera o `~/.codex` real. Se precisar de uma cópia do `auth.json`, a cópia é apagada no fim.
- **A suíte não chama o Codex.** Um teste de ponta a ponta com o Codex instalado fica marcado `#[ignore]` e só roda
  quando pedido.
- **Os hooks da memória são reconhecidos pelo comando**: contém o caminho do binário `memoria` seguido de `hook`.
  Entradas de outras ferramentas que estiverem no mesmo evento (o ai-memory e o caveman, nesta máquina) nunca são
  removidas nem reescritas.
- **O comando no Windows** segue a forma que o Codex executa em PowerShell: `& "<caminho>" hook --agente codex`. Em
  unix, o caminho entre aspas.
- **A feature dos hooks:** se a versão do Codex exigir uma feature ligada para rodar hooks, o `instalar` só avisa o
  comando que a liga. Ele não a liga sozinho, como manda o C8.
- **Os testes usam `HOME` e `USERPROFILE` temporários.** Nenhum teste lê ou escreve o `~/.codex` ou o `~/.claude` reais.
  O `codex` dos testes é um falso no PATH, como na spec 66.

## Fora de escopo
- Instalar só num projeto (`.codex/` dentro do repositório): a instalação é de usuário, como no Claude Code.
- `desinstalar` tirar o MCP do Claude Code: continua sendo `claude mcp remove memoria --scope user`.
- Outros clientes além do Claude Code e do Codex.

## Plano
1. `memoria/src/instalar.rs`: o cliente Codex em `instalar` e em `desinstalar`, com o `hooks.json` e o `codex mcp`.
2. `memoria/src/hook.rs` e `memoria/src/captura.rs`: o argumento `--agente` e a leitura dos eventos do Codex.
3. `memoria/src/resumo.rs`: os arquivos do `apply_patch` e os comandos de shell.
4. Domínio: o agente da sessão.
5. `memoria/tests/codex.rs`, com fixtures tirados do código-fonte da versão suportada.

## Perguntas em aberto
