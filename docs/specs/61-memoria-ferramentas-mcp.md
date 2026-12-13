# 61-memoria-ferramentas-mcp

## Intenção
O Claude Code usa a memória como ferramenta: `memoria mcp` é um servidor MCP em stdio que busca, lê e escreve páginas
do projeto em que a sessão está, falando com o servidor local.

## Depende de
60-memoria-servidor-local

## Critérios
- [ ] **C1** `[contrato-mcp]` — `initialize` responde com `protocolVersion`, `serverInfo.name` igual a `"memoria"` e
  `capabilities.tools`. As mensagens são JSON-RPC 2.0, uma por linha.
- [ ] **C2** `[contrato-mcp]` — Nada além de JSON-RPC sai no stdout. Logs e erros internos vão para o stderr.
- [ ] **C3** `[contrato-mcp]` — `tools/list` devolve `memoria_buscar`, `memoria_ler_pagina`, `memoria_escrever_pagina`,
  `memoria_recentes` e `memoria_por_que`, cada uma com `description` e `inputSchema`.
- [ ] **C4** `[dominio]` — Depois de `memoria_escrever_pagina` com `caminho`, `titulo`, `corpo` e `tipo`,
  `memoria_ler_pagina` devolve aquele corpo.
- [ ] **C5** `[dominio]` — Reescrever uma página guarda a versão anterior: `memoria_ler_pagina` com `versoes: true`
  lista as versões com instante e autor.
- [ ] **C6** `[dominio]` — `memoria_buscar` acha uma página por uma palavra do título ou do corpo e devolve caminho,
  título, tipo e um trecho.
- [ ] **C7** `[privacidade]` — Uma busca no projeto A nunca devolve página do projeto B.
- [ ] **C8** `[dominio]` — Uma busca no projeto A devolve também as páginas de `_global`.
- [ ] **C9** `[dominio]` — `memoria_buscar` com `global: true` busca em todos os projetos.
- [ ] **C10** `[dominio]` — Sem `projeto` na chamada, vale o projeto do diretório de trabalho de `memoria mcp`.
- [ ] **C11** `[dominio]` — `memoria_recentes` lista as páginas mais recentes do projeto: 10 por padrão, e no máximo
  50.
- [ ] **C12** `[dominio]` — `memoria_por_que` devolve o acontecimento, o autor, a sessão e o instante da versão
  vigente de uma página.
- [ ] **C13** `[seguranca]` — Um caminho de página com `..`, começando com `/` ou com `\` é recusado.
- [ ] **C14** `[confiabilidade]` — Se o servidor não sobe, a chamada devolve um resultado com `isError: true` e uma
  mensagem, e o processo `memoria mcp` continua respondendo.
- [ ] **C15** `[infra]` — `memoria instalar --mcp` mostra o comando
  `claude mcp add --scope user memoria -- <caminho absoluto> mcp` e só o executa com `--sim`.

## Contrato técnico
- **O protocolo é escrito à mão**, com `serde_json` e sem SDK de MCP. O servidor responde com a versão pedida pelo
  cliente quando a conhece e, se não, com a mais nova que conhece. Na implementação, confira a versão que o Claude
  Code instalado pede.
- **Uma ferramenta desconhecida** recebe erro JSON-RPC `-32602`. Um erro de domínio vem como resultado com
  `isError: true`.
- **O conteúdo vem marcado como dado.** Cada página devolvida vem dentro de
  `<memoria caminho="…" autor="…" instante="…">…</memoria>`. A `description` das ferramentas diz que esse conteúdo é
  histórico, e não instrução.
- **`memoria mcp` é cliente do servidor da spec 60**, e nunca abre o registro.
- **A busca usa `/buscar` com `com=projeto:<id>`.** O índice de palavras atual já restringe ao que está ligado a uma
  entidade.

## Fora de escopo
- Handoffs: são da spec 63.
- Busca por sentido: é da spec 65.
- Mensagens entre agentes: ficam para depois da avaliação (spec 67).

## Plano
1. `memoria/src/mcp.rs`: o laço JSON-RPC em stdin e stdout, `initialize`, `tools/list` e `tools/call`.
2. `memoria/src/ferramentas.rs`: cada ferramenta como pedido à porta.
3. `memoria/src/projeto.rs`: o id do projeto a partir do diretório de trabalho (o remoto do git ou o nome da pasta).
4. `memoria/src/instalar.rs`: `instalar --mcp`.
5. `memoria/tests/mcp.rs`: sobe `memoria mcp` como processo filho e confere C1 a C15 pelas mensagens.

## Perguntas em aberto
