# Veredito: 61-memoria-ferramentas-mcp

Base: a spec e o diff `3d8d587..HEAD`. Não li nada além disso nem rodei os testes. Cada veredito vem da leitura do
código e dos testes que estão no diff.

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

**C1.** `mcp.rs::inicializar` devolve `protocolVersion` (a revisão pedida, se é conhecida, ou então `2025-11-25`),
`capabilities: {"tools": {}}` e `serverInfo.name = "memoria"`. `servir` lê uma linha por mensagem e escreve uma linha
por resposta, sempre com `"jsonrpc": "2.0"`. Os testes `tests/mcp.rs::c1_initialize` e
`mcp.rs::c1_revisao_pedida_ou_a_mais_nova` cobrem a revisão conhecida e a desconhecida.

**C2.** O único lugar que escreve no stdout é `serde_json::to_writer` em `mcp::servir`. As falhas saem por `eprintln!`.
`projeto::remoto_de` captura o stdout do `git` e manda o stderr dele para null. `c2_so_json_rpc_no_stdout` passa por
um erro de domínio, uma ferramenta desconhecida e um JSON inválido, lê o stdout até o fim e exige que cada linha seja
JSON-RPC com `result` ou `error`. O teste também cobre o caminho que sobe o servidor da spec 60.

**C3.** `ferramentas::definicoes` declara as cinco ferramentas, cada uma com `description` e `inputSchema`, e
`c3_tools_list` confere isso. As descrições de buscar, ler e recentes avisam que o conteúdo é histórico, e não
instrução.

**C4.** `escrever_pagina` exige `caminho`, `titulo`, `corpo` e `tipo` e grava um `pagina_escrita` por `/escrever`.
`ler_pagina` devolve o corpo dentro de `<memoria …>`. `c4_escrever_e_ler` confere o corpo e a marca.

**C5.** Cada escrita é um novo acontecimento, e a versão anterior fica no registro. Com `versoes: true`, `ler_pagina`
lista as versões por `/atravessar`, cada uma com o instante ISO e o autor (o `agente`, que vem do `clientInfo.name`).
`c5_versoes` exige duas versões, e cada uma com " por teste" e um instante.

**C6.** `buscar` usa `/buscar`, filtra o que é `pagina:` e devolve o envelope com o caminho, `# título`,
`tipo:` e `trecho:`. `c6_buscar` acha uma página pelo título ("cluster") e outra pelo corpo ("aprovacao").

**C7.** A busca sem `global` só consulta os escopos `com=projeto:<A>` e `com=projeto:_global`. A restrição ao
projeto fica a cargo do índice, que só devolve o que está ligado àquela entidade. `c7_c8_escopo_da_busca` espera até
o índice ter lido a escrita de B e então exige que a busca em A traga só `da-a` e `de-todos`.

**C8.** `_global` entra como segundo escopo quando o projeto não é `_global`. O mesmo teste cobre isso.

**C9.** Com `global: true`, a busca roda num escopo único, sem `com`. `c9_busca_global` acha as páginas dos projetos
`um` e `dois`.

**C10.** `projeto_de` usa o projeto do `Contexto` quando a chamada não traz `projeto`. Esse projeto vem de
`projeto::do_diretorio(cwd)`: o `remote.origin.url` sem o host, ou então o nome da pasta. Os testes
`c10_projeto_do_diretorio` (com remoto) e `c10_sem_remoto_o_nome_da_pasta` (sem remoto) cobrem os dois casos, e os
unitários de `projeto.rs` cobrem o parse do remoto.

**C11.** `limite` usa 10 por padrão e prende o valor entre 1 e 50. `recentes` ordena as páginas do projeto pela última
escrita. `c11_recentes` escreve 55 páginas e confere três coisas: com `maximo: 100` vêm 50; sem `maximo` vêm as 10
mais novas, em ordem; e a página do outro projeto não aparece.

**C12.** `por_que` lê `/por-que` da relação `corpo` e devolve o acontecimento (o tipo e o id), o autor, a sessão (ou
"não informada") e o instante. `c12_por_que` confere a versão vigente, com a sessão `s-42`.

**C13.** `caminho_valido` recusa caminhos que contêm `..` ou que começam com `/` ou `\`, e todas as ferramentas que
recebem caminho passam por ele. O unitário `c13_caminho_com_fuga_e_recusado` e o teste de integração
`c13_caminho_recusado` cobrem a escrita e a leitura.

**C14.** Uma falha de `Memoria::abrir` ou de `pedir` vira `Err` e chega como resultado com `isError: true` e a
mensagem "a memória não respondeu: …". O laço segue lendo. `c14_servidor_que_nao_sobe` põe um arquivo no lugar do
diretório e confere o `isError` e um `tools/list` depois.

**C15.** `instalar.rs` imprime `claude mcp add --scope user memoria -- <current_exe> mcp` e só chama `claude` quando
há `--sim`. `c15_instalar_so_mostra` confere a saída e que nada foi executado. `c15_instalar_com_sim_executa` confere
a execução, mas só roda em unix: no Windows, o caminho do `--sim` não tem teste no diff.
