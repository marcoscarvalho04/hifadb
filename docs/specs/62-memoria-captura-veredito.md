# 62-memoria-captura — veredito

Base: a spec e o diff `e454eb1..HEAD` limitado a `memoria/`. Nada mais foi lido, e os testes não foram executados: o
veredito vem da leitura do código e dos testes que o diff traz.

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

**C1** — `main.rs` manda `hook` para `hook::executar`, que lê o stdin inteiro e o interpreta como JSON.
`captura::capturar` cobre `SessionStart`, `UserPromptSubmit`, `PostToolUse`, `PreCompact` e `SessionEnd`. `Stop` é lido
e não gera nada, como pede o fora de escopo (a resposta do assistente não entra). `instalar.rs` registra os seis
eventos. Testes: `c1_eventos_tratados` (unitário) e `sessao_gravada_de_ponta_a_ponta`, que passa a fixture inteira,
com os dois `Stop`, pelo binário de verdade.

**C2** — `SessionStart` grava `sessao_iniciada` com o papel `projeto` vindo de `projeto::do_diretorio(cwd)`. A chave de
idempotência é `<sessao>/sessao_iniciada`, sem a impressão do evento, então uma retomada repete a chave e não grava de
novo. O teste de ponta a ponta passa dois `SessionStart` (`startup` e `resume`), confere uma única entidade `sessao` e
lê `projeto:trabalho` na sessão. A contagem de entidades sozinha seria 1 de qualquer jeito. Quem garante que não há um
segundo registro é a chave fixa.

**C3** — `UserPromptSubmit` vira `observacao_registrada` com `evento=UserPromptSubmit` e o prompt saneado no cofre.
Testes: `c3_prompt` e a ponta a ponta, que acha 3 observações de prompt e lê o texto delas no cofre.

**C4** — `uso_de_ferramenta` resume só `file_path`, `notebook_path`, `command` e `pattern` da `tool_input`, e
`tool_response` nunca é lido. A observação leva `ferramenta` com o `tool_name`. Testes: `c4_resumo_da_entrada_sem_a_saida`
e a ponta a ponta, que confere `Grep`, `Bash` e `Edit` e mostra que `SAIDA-DA-FERRAMENTA` não aparece em nenhum conteúdo.

**C5** — `saneador.rs` é um módulo próprio, sem regex, que gera `[removido:chave_privada|token|jwt|segredo]`. Há um teste
por padrão: `c5_chave_privada_pem`, os sete `c5_token_*` (`sk-`, `ghp_`, `github_pat_`, `xoxb-`, `xoxp-`, `AKIA`, `glpat-`),
`c5_jwt`, `c5_password`, `c5_secret` e `c5_token_igual`. Também há testes de falso positivo. A ponta a ponta mostra que o
`ghp_…` do prompt não existe em nenhum arquivo sob o diretório da memória.

**C6** — `Porta::observar` primeiro faz `POST /cofre` com `titular` igual a `sessao:<id>`. Depois grava
`observacao_registrada` só com a `referencia` devolvida, no dado `conteudo`. A ponta a ponta confere que cada
`conteudo` começa com `cofre:sessao:<id>/` e que o prompt do meio (`MARCA-DO-PROMPT-DO-MEIO`) não está em claro em
nenhum arquivo. Uma observação à parte: o texto saneado também existe fora do cofre em dois lugares. O primeiro é
`<dir>/fila/`, enquanto o servidor está fora. O segundo é `<dir>/sessoes/<id>/`, só com o primeiro e o último prompt,
que C11 publica de qualquer forma. Nenhum dos dois é o registro.

**C7** — `captura::cortar` corta em `LIMITE_DO_PROMPT` (16 KiB) e em `LIMITE_DO_RESUMO` (2 KiB), respeitando o limite de
caractere, e acrescenta `[cortado: <n> de <total> bytes]`. Teste: `c7_corte`, com um prompt de 20000 bytes e um comando de
3000.

**C8** — `ignorar.rs` usa como padrão `.env*`, `*.pem`, `id_rsa*` e `secrets/`. `<dir>/ignorar`, se existir, substitui
esse padrão. Um `PostToolUse` cujo `file_path`, `notebook_path` ou `path` casa com um padrão devolve `None`, e nada é
gravado. Testes: `c8_padrao`, `c8_caminho_ignorado` e a ponta a ponta, em que o `Read` de `.env` fica de fora e sobram 6
usos de ferramenta.

**C9** — `executar` roda a captura numa thread com `catch_unwind` e espera no máximo `PRAZO_DO_PROCESSO` (1,8 s). Depois
sai sempre com `ExitCode::SUCCESS`. O servidor tem 1,5 s, contando a subida. Testes de processo que medem o relógio
(< 2 s, código 0): `c9_servidor_fora` (trava presa), `c9_entrada_invalida_e_diretorio_ilegivel` (não-JSON, vazio, sem
`session_id`, `MEMORIA_DIR` apontando para um arquivo, stdin que nunca fecha). Todo `hook_ok` da suíte também mede. O
"diretório ilegível" foi testado como um arquivo no lugar da pasta, e não como falta de permissão.

**C10** — Um `Falha::Indisponivel` leva a `enfileirar`, que grava um arquivo por evento com nome ordenável
(`<nanos>-<pid>-<seq>.json`) por meio de `gravar_privado`. `servidor::servir` chama `drenar_a_fila` antes de gravar o
anúncio. Assim nenhum hook encontra o servidor antes da drenagem, que aplica em ordem de nome e só apaga cada arquivo
depois de aceito. Toda escrita leva a chave `<sessao>/<impressão FNV-1a do evento>`. Teste:
`c10_fila_drena_em_ordem_sem_duplicar`. Com a trava presa, 4 eventos vão para a fila. Ao subir, eles entram na ordem 1,
2, 3 e a fila esvazia antes do anúncio. Depois os mesmos arquivos são recolocados e o servidor sobe de novo: continuam
3+1 observações e 1 sessão. Uma ressalva que o diff não resolve: o `POST /cofre` não leva chave. Por isso não dá para
ver no diff se reenviar deixa uma segunda cópia órfã do conteúdo no cofre. No registro, não há duplicata.

**C11** — `SessionEnd` grava `sessao_encerrada` (`fim`, `estado=encerrada`, `resumo`) e a página `sessoes/<id>` com
`tipo: "sessao"`. O corpo vem de `resumo::corpo`, montado só a partir das anotações em `<dir>/sessoes/<id>/`, sem modelo
de linguagem: número de prompts, contagem de comandos, arquivos de `Edit`/`Write`/`MultiEdit`/`NotebookEdit` sem
repetição, e primeiro e último prompt cortados em 200 caracteres por `cortar_em_caracteres`. Testes:
`c11_resumo_das_anotacoes`, `c11_sessao_sem_anotacao`, `c11_prompts_do_resumo_cortados` (processo) e a ponta a ponta
(`estado_da_sessao=encerrada`, `fim`, `tipo_da_pagina=sessao`, contagens 3/2/2, os dois caminhos, marcas do primeiro e do
último prompt, nenhuma do prompt do meio).

**C12** — `desligada(MEMORIA_DESLIGADA)` é conferido antes de qualquer outra coisa e devolve `SUCCESS`. Testes:
`c12_desligada` (`1` desliga; ausente, vazio ou `0` não desligam) e `c12_desligada_nao_grava_nada`, em que o
`MEMORIA_DIR` apontado nunca chega a ser criado.

**C13** — `com_hooks` acrescenta um grupo `{"hooks":[{"type":"command","command":"\"<binário>\" hook"}]}` em cada evento
que ainda não tem esse comando, e não toca nas outras chaves nem nos hooks do usuário. `mudar_settings` só escreve se
houve mudança. Antes de escrever, copia o original para `settings.json.memoria-<data>`, com um sufixo se o nome já
existir, e depois grava com `gravar_privado`. Testes: `c13_instalar_acrescenta_sem_duplicar`, `c13_comando_marca_o_hook`
e `c13_c14_instalar_e_desinstalar` (processo, com `HOME`/`USERPROFILE` próprios): as chaves `model`, `permissions` e
`statusLine` ficam iguais, o `Stop` do usuário fica, há um hook nosso por evento, a cópia é igual ao original, e a segunda
instalação não muda o arquivo nem cria outra cópia. A igualdade testada é a dos valores JSON. O arquivo é reescrito com
`to_vec_pretty`, e o diff não mostra se a ordem textual das chaves se mantém.

**C14** — `sem_hooks` tira só os hooks cujo comando contém o caminho do binário e termina em `hook`. Também remove os
grupos, eventos e `hooks` que ficaram vazios por causa disso, e deixa como estava o que já era vazio. Testes:
`c14_desinstalar_tira_so_o_que_instalou` (volta ao original, inclusive partindo de um settings sem `hooks`; uma segunda
vez não muda nada) e o teste de processo, em que `desinstalar` devolve exatamente o `settings.json` original.

**C15** — `memoria_escrever_pagina` passou a montar o acontecimento por `escrita_de_pagina`, que aplica `sanear` ao
título e ao corpo. A página de sessão de C11 usa a mesma função. Teste: `c15_pagina_escrita_e_saneada`.
