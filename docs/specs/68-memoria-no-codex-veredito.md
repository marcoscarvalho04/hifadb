# 68-memoria-no-codex — veredito

Fonte: a spec e `git diff dfc946f..HEAD -- memoria` (9 arquivos). Nada mais foi lido e nada foi executado: o
veredito sai do código e dos testes como estão no diff, não de uma rodada da suíte.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — atendido
- **C14** — atendido
- **C15** — atendido

## Por quê

**C1** — `Alvo::Codex.hook` grava `{"type":"command","command":…,"timeout":3}`. O comando é
`& "<binário>" hook --agente codex` no Windows e `"<binário>" hook --agente codex` em unix. `com_hooks` põe um grupo
em cada um dos seis `EVENTOS`. O teste `c1_c2_c3_instalar_hooks_no_codex` confere o comando exato nos seis eventos,
e `spec68_c1_comando_do_codex` confere o formato.

**C2** — `com_hooks` só faz `push` de um grupo novo e não reescreve os grupos que já estavam. O teste de integração
confere, posição por posição, que cada grupo de `hooks_alheios()` (ai-memory e caveman, com `matcher` e `timeout`)
continua com o mesmo JSON. `spec68_c2_c6_…` confere isso também no nível da unidade.

**C3** — `mudar_json` só grava quando algo mudou. Antes de gravar, guarda os bytes originais em
`copia_livre(caminho)` = `<arquivo>.memoria-<data>` e depois grava com `gravar_privado`. O teste confere uma cópia
igual ao original, nenhum `hooks.tmp` sobrando, o arquivo igual depois de uma segunda rodada e nenhuma segunda
cópia. Ressalva: `gravar_privado` não muda no diff. A gravação atômica (temporário e troca) vem dessa função, que
já existia, e o diff só mostra que o temporário não sobra.

**C4** — Sem arquivo, `mudar_json` parte de `{}`. O teste `c4_…` roda sem `~/.codex`, então a pasta também é
criada, e confere que o arquivo tem só a chave `hooks` com os seis eventos, um grupo da memória em cada e nenhuma
cópia. Com um JSON quebrado, o teste confere que o comando falha, que os bytes ficam iguais e que nenhuma cópia é
feita.

**C5** — `instalar_mcp` imprime `codex mcp add memoria -- <current_exe> mcp`. Sem `--sim`, só avisa e sai. O teste
`c5_…` confere a linha impressa, que o `codex` falso não foi chamado e que a pasta do Codex não foi criada. Com
`--sim`, confere uma chamada `mcp add memoria -- <binário> mcp`.

**C6** — `desinstalar --codex` roda `sem_hooks` com o caminho do binário. `e_nosso` exige `<caminho>" hook`
seguido de nada ou de um espaço, então não pega `hooks` nem o comando do ai-memory. Depois roda
`codex mcp remove memoria`. O teste `c6_…` confere que o `hooks.json` volta exatamente ao original e que a única
chamada ao `codex` é `mcp remove memoria`.

**C7** — `desinstalar` escolhe um único arquivo pelo `Alvo`: `--codex` mexe só no `hooks.json`, e sem argumento
mexe só no `settings.json`. O teste `c7_c8_…` tira uma fotografia byte a byte de `~/.claude/` antes e depois de
`desinstalar --codex`, e de `~/.codex/` antes e depois de `desinstalar`. As duas ficam iguais.

**C8** — Nenhuma linha do diff abre o `config.toml`. Os únicos arquivos escritos são o `hooks.json`, a cópia dele e
o `settings.json`. O MCP só passa por `executar(Alvo::Codex, …)`, que chama o programa `codex`. O teste confere o
`config.toml` byte a byte e que as chamadas ao `codex` foram só `mcp add` e `mcp remove`. Sobre a feature dos hooks,
o `instalar` só avisa que os hooks precisam ser aprovados e não liga nada.

**C9** — O teste `c9_…` pega o comando que ficou gravado no `hooks.json` e o roda com
`powershell.exe -NoProfile -Command` no Windows e com `sh -c` em unix, mandando um evento válido no stdin. Confere
que sai com código 0. Depois de drenar a fila, confere que a observação do `UserPromptSubmit` foi gravada com a
marca do prompt. O `&` antes do caminho é o que faz o PowerShell rodar a string entre aspas.

**C10** — `capturar` recebe o `Agente` e trata os eventos do Codex com o mesmo código da spec 62. O `apply_patch`
tem um tratamento próprio. O teste `c10_…` passa a sessão de `fixtures/codex.json` por `hook --agente codex` e
confere a sessão no projeto do `cwd`, dois prompts, três usos de ferramenta (`apply_patch` e `Bash`) e uma
compactação. Também confere que nem o `tool_response` nem o conteúdo do patch entram na observação. Os fixtures dizem
de onde vem cada evento: os da sessão real, os montados a partir do `PreToolUse` real e do código-fonte, e o segundo
turno, escrito para o teste.

**C11** — O `sessao_iniciada` ganha o dado `agente`, que também foi descrito no `dominio.json`. A página de resumo
passa a ser escrita com `agente: evento.agente.nome()`. O agente é anotado no `SessionStart`, e é essa anotação que
`interromper_abertas` usa para fechar uma sessão de outro agente. Os testes conferem `agente = codex` e
`memoria_por_que` com `autor: codex`, e, no C15, `claude-code` e `autor: claude-code`.

**C12** — `arquivos_do_patch` lê os três cabeçalhos, na ordem e sem repetir. `anotar` registra cada arquivo, e um
uso de ferramenta com `command` (o `Bash`) conta como comando, enquanto o `apply_patch` usa `comando: false`. O teste
de ponta a ponta confere no corpo da página `- comandos: 1`, `- arquivos editados: 3` e os três caminhos, com o
`nota.txt` contado uma vez só, embora apareça em `Add` e em `Update`. `spec68_c12_c14_apply_patch` confere a mesma
coisa na unidade.

**C13** — `briefar` não muda e escreve a mesma saída do Claude Code. O teste `c13_…` roda o `SessionStart` do Codex
com o servidor no ar e confere `hookSpecificOutput.hookEventName = SessionStart` e um `additionalContext` não vazio.
Com a máquina carregada, o teste tenta até três sessões.

**C14** — No prompt, o teste confere `GITHUB_TOKEN=[removido:token]` e que o token não aparece em nenhum arquivo do
diretório da memória. No `apply_patch` com `/…/.env`, `ignorar.casa` descarta o uso inteiro. O teste confere seis
observações, nenhuma com `.env`, e `CONTEUDO-DO-ENV` em nenhum arquivo.

**C15** — Sem argumentos, `agente_dos_argumentos(&[])` devolve `Agente::ClaudeCode`. O evento do Claude Code
serializa sem o campo `agente`, e a fila antiga lê com o padrão. O teste `c15_…` roda `hook` sem `--agente` e
confere `agente = claude-code`, a observação gravada e `autor: claude-code` em `memoria_por_que`.
