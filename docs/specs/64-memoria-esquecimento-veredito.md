# Veredito — 64-memoria-esquecimento

Base: a spec e `git diff 1c6fa40..HEAD -- memoria` (fontes, `dominio.json` e testes). Os testes não foram executados
(a execução foi negada neste ambiente): o veredito vem da leitura do código e do que os testes afirmam.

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

**C1.** `ferramentas::ler_pagina` chama `contexto.acessos.anotar(...)` a cada leitura. `acessos.rs` junta as leituras
por página e manda um `pagina_acessada` com `quantos` e `acessado_em`, o instante da última. Em `dominio.json` os efeitos
são `acessos += quantos` e `acessado_em = acessado_em`. Um thread descarrega a cada 1 s, e o processo descarrega de
novo ao sair. `tests/esquecimento.rs::c1_leitura_conta_acesso` confere duas leituras (acessos 2, instante dentro da
janela), confere que buscar e listar não contam e que a terceira leitura leva a 3. Os testes de unidade
`c1_leituras_juntadas_em_lote` e `lote_que_falha_volta_a_esperar` cobrem o lote.

**C2.** `memoria_escrever_pagina` aceita `expira_segundos` e grava `pagina_com_prazo`, com `prazo_campo: duracao` e
`ao_vencer: pagina_arquivada`, como pede o contrato técnico. `Pagina::visivel` tira de `buscar` e `recentes` a página
com `expira <= agora`. O briefing faz o mesmo em `briefing::paginas`. `c2_expirada_fora_das_respostas` confere as três
respostas antes e depois do prazo, e também o arquivamento que o próprio registro faz. O teste de unidade
`spec64_c2_c6_arquivadas_e_vencidas_fora` cobre o briefing.

**C3.** `varredura::deve_arquivar` usa 30 dias para `sessao` e 90 para `nota` por padrão. O último uso é o maior entre
a última escrita e `acessado_em`. `Diretorio::limites_da_varredura` lê `sessao_dias_sem_acesso` e
`nota_dias_sem_acesso` da configuração e os mantém quando ela é refeita. `memoria varrer` chama `varredura::varrer`.
`c3_c4_c5_varredura` roda o binário com limites em frações de dia: a sessão é arquivada antes da nota, cada uma pelo
seu limite. Os testes de unidade `c3_sessao_30_e_nota_90_dias` e `c3_limites_configuraveis` conferem os padrões e a
configuração.

**C4.** `Limites::do_tipo` devolve `None` para todo tipo que não seja `sessao` ou `nota`, então regra, decisão,
procedimento e armadilha nunca são arquivadas. `deve_arquivar` recusa a página fixada antes de olhar o tipo. O teste de
ponta a ponta confere os quatro tipos e uma nota e uma sessão fixadas, e o teste de unidade
`c4_tipos_que_nunca_esfriam_e_fixadas` confere o mesmo.

**C5.** O último uso leva em conta `acessado_em`. No teste de ponta a ponta, `notas/lida` passa do limite desde a
escrita, é lida e não é arquivada, enquanto `notas/fria` é. O teste de unidade `c5_nota_velha_acessada_fica` cobre os
dois lados do limite.

**C6.** `buscar` e `recentes` filtram por `Pagina::visivel`, que exige `!arquivada`. O briefing remove a página cuja
marca mais recente de `pagina_arquivada` ou `pagina_restaurada` é `true`. `c6_c7_c8_arquivada_e_restaurada` confere que
a nota e a página de sessão arquivadas pela varredura saem das três respostas.

**C7.** `ler_pagina` não filtra arquivadas. Quando `pagina.arquivada` é verdadeiro, ela acrescenta
`arquivada: sim (...)`. O teste confere o corpo e a marca.

**C8.** A ferramenta `memoria_restaurar` grava `pagina_restaurada` com `arquivada = false`. O teste confere que a
página volta a `buscar` e `recentes`, que a marca some da leitura e que o arquivamento e a restauração continuam no
registro (dois acontecimentos), como pede o contrato técnico ("nada se apaga").

**C9.** `esquecimento::esquecer_sessao` chama `/esquecer` da porta para o titular `sessao:<id>`, grava
`sessao_esquecida` e responde `{"sessao", "observacoes"}` com a contagem de observações distintas. Os trechos de
prompt da página da sessão agora vão ao cofre com a sessão como titular, e não ao corpo do registro.
`c9_c11_esquecer_sessao` confere várias coisas:
- 410 e nenhum `texto` para todas as referências, das observações e dos trechos;
- a leitura da página sem as marcas;
- `memoria_buscar` sem as marcas;
- `observacoes: 3` na resposta, para uma sessão encerrada e uma interrompida;
- a sessão alheia intacta.

**C10.** `esquecer_projeto` pega as sessões de `sessao_iniciada` e as páginas de `pagina_escrita` do projeto, esquece
cada sessão e arquiva cada página que ainda não está arquivada. `c10_c13_esquecer_projeto_e_estado` confere várias
coisas:
- 2 sessões esquecidas, com o cofre em 410;
- 3 páginas arquivadas, entre elas uma regra e a página de sessão;
- a página de outro projeto intocada;
- `esquecida = true` nas duas sessões.

**C11.** Os trechos de prompt saíram do corpo imutável e foram para o cofre. `apagar_rastros_locais` remove as
anotações do resumo (`sessoes/<id>`) e os eventos da sessão na fila e em `recusados`. Os testes varrem por bytes todos
os arquivos de `MEMORIA_DIR`:
- `c9_c11_esquecer_sessao` confere que nenhuma marca das sessões esquecidas aparece, inclusive a do comando, e que a da
  sessão que fica aparece (controle positivo);
- `c10_c13` confere o mesmo para o esquecimento por projeto;
- o teste de unidade `c11_rastros_locais_da_sessao_saem` cobre a limpeza local.

**C12.** `Agenda::nova(anunciado, 24 h)` vence na primeira volta do laço de `servidor::servir` e depois a cada
`INTERVALO` (86 400 s). O laço chama `varrer` sempre que `agenda.vencida`. `c12_varredura_ao_subir` confere de ponta a
ponta a varredura na subida. O teste de unidade `c12_agenda_ao_subir_e_a_cada_24h` confere o intervalo de 24 h. O
intervalo não é exercitado de ponta a ponta, mas a ligação entre a agenda e o laço está no diff.

**C13.** `ler_estado` acrescenta `paginas_arquivadas` (páginas com `arquivada = true`) e `sessoes_esquecidas` (sessões
com `esquecida = true`). `c10_c13` confere 0 e 0 antes de esquecer e 3 e 2 depois.
