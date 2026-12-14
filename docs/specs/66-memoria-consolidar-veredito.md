# 66-memoria-consolidar — veredito

Base: a spec e o diff `57338ad..HEAD` limitado a `memoria/`. Nada mais foi lido e nenhum teste foi executado: o
veredito vem do código e dos testes como estão escritos.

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

## Por quê

**C1.** `consolidar` lê o resumo (`resumo_da_sessao`: corpo de `sessoes/<id>` mais os trechos de prompt do cofre) e as
observações (`observacoes_da_sessao`, decifradas do cofre e ordenadas por instante). `montar_pedido` junta os dois ao
texto embutido, e `chamar` roda o executor que `diretorio.consolidacao()` escolheu. `main.rs` liga
`consolidar --sessao <id>`. O teste `c1_c2_c4_c7_consolida_com_o_claude` confere no pedido gravado pelo executor falso
o texto embutido, o cabeçalho da sessão, o resumo, o prompt e o comando observado.

**C2.** `Consolidacao::da_configuracao` cai em `claude` quando `consolidar.executor` falta ou está vazio.
`Executor::argumentos` dá `-p --output-format json` para o `claude` e `exec` para o `codex`, e um nome diferente vira
erro. O teste de integração confere os argumentos recebidos pelos dois executores falsos, e `c2_consolida_com_o_codex`
mostra que o `claude` não é chamado quando a configuração diz `codex`.

**C3.** `achar_no_path` roda antes de qualquer leitura ou escrita. Quando o executor falta, o erro é "o executor
<nome> não está no PATH …; nada foi gravado". `c3_sem_executor_no_path` confere a mensagem, a sessão sem
`consolidada_em` e o executor sem nenhuma chamada. A única coisa gravada é `consolidacao_falha.json`, um arquivo de
estado local no diretório da memória que o C13 exige. Não é página nem acontecimento.

**C4.** `chamar` põe `.env("MEMORIA_DESLIGADA", "1")` no comando. No teste, o executor falso roda `memoria hook` com um
`SessionStart` próprio, e o teste confere que `ambiente.txt` traz `1`, que o hook rodou e que `sessao:s-executor` não
tem estado. O hook deixar de capturar quando a variável está ligada é código de antes deste diff: este diff só põe a
variável no ambiente, e o teste cobre o resultado de ponta a ponta.

**C5.** `interpretar` valida a resposta inteira antes do laço de escrita: o JSON, os quatro campos não vazios, o
caminho válido fora de `sessoes/` e o tipo aceito. Qualquer falha devolve `fora_do_formato`, cuja mensagem diz "nada
foi gravado" e traz "Começo do que veio:" com 300 caracteres saneados. Como `sessao_consolidada` só é escrita no fim,
a sessão continua pendente. `c5_c13_resposta_fora_do_formato` confere a mensagem, a página que não existe e a pendência.
O parser também aceita JSON dentro de cerca de código, JSON com uma frase em volta (do primeiro `{` ao último `}`) e
campos a mais. A estrutura `{"paginas": [...]}` continua obrigatória.

**C6.** Em `proposta`, o tipo `regra` vira `nota` e o título ganha o prefixo "Proposta de regra: ". Os testes da
unidade e de integração (`c6_regra_vira_proposta`) conferem o tipo e o título gravados.

**C7.** `Executor::autor()` devolve `consolidador:<nome>`, e `escrita_de_pagina` recebe esse autor e
`sessao: Some(&sessao)`. O teste chama `memoria_por_que` pelo MCP e encontra "autor: consolidador:claude" e
"sessão: s1". `c2_consolida_com_o_codex` confere `consolidador:codex` na versão gravada.

**C8.** Cada página vai para a entidade `pagina:<projeto>/<caminho>`, então o mesmo caminho não cria outra página.
Quando já existe uma versão do consolidador e o corpo gravado é igual ao corpo novo saneado, a página fica em
`inalteradas` e não é escrita. `c8_reconsolidar_so_versiona_o_corpo_mudado` mostra que a versão não muda na segunda
consolidação e muda na terceira, com corpo novo. Se o executor der outro caminho para o mesmo assunto, nasce uma página
nova. O pedido pede caminhos estáveis, mas o código não impede isso.

**C9.** `montar_pedido` termina em `sanear(&pedido)` sobre o pedido inteiro. `c9_pedido_saneado_de_novo` põe no cofre
uma observação crua com `password=hunter2`, sem passar pela captura, e confere que o pedido chega ao executor com
`[removido:segredo]` e sem o segredo.

**C10.** O padrão é `TEMPO_LIMITE_PADRAO_SEGUNDOS = 300`, e a configuração pode trocar o valor por
`tempo_limite_segundos`. Quando o prazo estoura, `esperar` devolve `None`, `encerrar` mata a árvore de processos
(`kill -KILL -<pgid>` com grupo próprio no Unix, `taskkill /T /F` no Windows, `kill` como reserva), e o erro sai antes
de qualquer escrita. `c10_tempo_limite` usa limite de 1 s com um executor que dorme 60 s, e confere a mensagem, o
tempo total abaixo de 30 s e que nada foi gravado.

**C11.** No `hook.rs`, depois de `entregar`, um `SessionEnd` com `consolidacao().automatico` chama
`disparar_em_segundo_plano`. Ela sobe `memoria consolidar --sessao <id>` desligado do terminal (`DETACHED_PROCESS` ou
grupo próprio), com stdio nulo, e não espera por ele. `automatico` vale `false` quando falta. `c11_consolidacao_automatica`
mede o `SessionEnd` abaixo de 2 s e espera a sessão ficar consolidada. `c11_automatica_desligada_por_padrao` confere
que, sem a opção, o executor não é chamado. `gerar_configuracao` mantém o bloco `consolidar` entre uma subida e outra.

**C12.** `pendentes` lista as sessões encerradas ou interrompidas que não têm `consolidada_em` e não foram esquecidas.
`main.rs` consolida essas sessões num laço sequencial, junta as falhas sem parar as outras e sai com falha quando
alguma falhou. `c12_c13_consolida_as_pendentes` confere que s1 e s2 são consolidadas, que a sessão aberta fica de fora,
que o executor é chamado duas vezes e que a segunda rodada não faz nada.

**C13.** `ler_estado` ganha `consolidacao.pendentes`, a contagem de `pendentes`, e `consolidacao.ultima_falha`, lida
de `consolidacao_falha.json`, que `consolidar_sessao` grava a cada erro com sessão, instante e mensagem. Os testes
conferem a contagem antes e depois, `ultima_falha` nula no começo e preenchida depois de uma resposta fora do formato.
Depois de um sucesso, `ultima_falha` continua mostrando a falha anterior: é a última falha, não a falha corrente.
