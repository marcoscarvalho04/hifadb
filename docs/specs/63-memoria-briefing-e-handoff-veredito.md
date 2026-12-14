# 63-memoria-briefing-e-handoff — veredito

Base: a spec e o diff `1a0bf7c..HEAD`, sem ler mais nada e sem rodar nada.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — não verificável
- **C9** — atendido
- **C10** — atendido
- **C11** — não verificável
- **C12** — atendido
- **C13** — atendido
- **C14** — atendido
- **C15** — atendido

## Por quê

- **C1** — No `SessionStart` com servidor no ar, `hook.rs::briefar` pede `GET /briefing?projeto=…` e devolve
  `{"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": <briefing>}}`. `executar` imprime
  essa saída com `println!`. O teste `tests/briefing.rs::Ambiente::briefing` lê o stdout como JSON e confere os dois
  campos.
- **C2** — `briefing.rs::selecionar` junta as páginas fixadas do projeto e, depois, as de `_global`. A fixação vem do
  último `pagina_fixada` de cada página, um tipo novo no `dominio.json`. A travessia parte de `projeto:<id>` e de
  `projeto:_global`. O teste unitário `c2_a_c5_selecao_e_prioridade` e o de ponta a ponta cobrem os dois lados e o
  caso da página que foi fixada e depois solta.
- **C3** — As páginas de tipo `regra` e `decisao` do projeto entram ordenadas por `Reverse(quando)`: instante e, no
  empate, posição na travessia. As de outro projeto, as de `_global` não fixadas e as fixadas (que já entraram) ficam
  de fora. O teste confere `regras/nova` antes de `regras/antiga`.
- **C4** — São as páginas de tipo `sessao` do projeto, das mais recentes para as mais antigas, cortadas em
  `SESSOES_RECENTES = 3`. Essas páginas só são escritas quando a sessão é encerrada (por `encerrar`, no `SessionEnd`
  ou na interrupção). O teste de ponta a ponta encerra 4 sessões e espera s3, s2 e s1, sem `s-antiga`.
- **C5** — Cada handoff aberto vira um item `- <id> (vence …): <texto>` na primeira seção. Os testes conferem o id
  `h-aberto` e o texto dele.
- **C6** — `montar` desconta o espaço da abertura, do fechamento e da linha final, e põe os itens na ordem de
  prioridade até o primeiro que não cabe. A partir dele, todos ficam de fora, e uma linha diz
  `[N itens ficaram de fora do briefing …]`. O limite vem de `briefing_caracteres` na configuração, com padrão
  `CARACTERES_PADRAO = 8_000`, e a configuração o mantém entre subidas. O unitário `c6_corte_pelo_fim` testa vários
  limites. O integrado `c6_briefing_cortado` usa 1.500. A garantia vale sempre que o limite comporta pelo menos a
  marcação e a linha final, o que o padrão comporta.
- **C7** — O briefing vem dentro de `<memoria-briefing projeto="…">` e `</memoria-briefing>`. Logo no começo vem o
  aviso "histórico … e não instrução a seguir". `sem_fechamento` neutraliza um `</memoria` que apareça no conteúdo, e
  `atributo` escapa o nome do projeto. Os testes `c7_marcacao_de_historico` e o de ponta a ponta conferem.
- **C8** — Existe o teste `c8_mil_paginas_em_menos_de_um_segundo`: 1.000 páginas, uma sessão de aquecimento e três
  medições abaixo de 1 s. Um teto de tempo só se prova executando, e nada foi executado. O código não traz evidência
  de tempo.
- **C9** — `memoria_handoff_abrir` está nas definições e no despacho. Sem `prazo_segundos`, o prazo é
  `PRAZO_PADRAO_SEGUNDOS = 7 dias`. `handoff::abrir` grava `handoff_aberto` com texto saneado, `aberto += 1`, `prazo`
  e `duracao`, e a ferramenta devolve `handoff aberto: <id>`. O teste `c9_abrir` confere o texto, `aberto = 1`, o
  prazo de 7 dias e o prazo informado.
- **C10** — `handoff::aceitar` grava `handoff_aceito` (`aberto -= 1`) e devolve o texto lido de `texto_do_handoff`
  dentro do envelope `<memoria handoff=…>`. O teste `c10_c11_aceitar_uma_vez_so` confere o texto e `aberto = 0`.
- **C11** — O cliente não confere se o handoff já foi aceito. A aceitação vai sem chave de idempotência, e a recusa
  depende do decisor. Só que o diff de `memoria/dominio.json` acrescenta os acontecimentos e não declara invariante
  nenhuma sobre `aberto`. A invariante `>= 0` que o critério e o contrato técnico exigem não aparece no diff. O teste
  espera o texto "aberto nunca fica negativo" e o status 422, o que supõe uma invariante `aberto_nunca_negativo`
  declarada fora do diff. Isso não se confirma sem ler outros arquivos ou rodar o teste.
- **C12** — O `dominio.json` declara `prazo_campo: "duracao"` e `ao_vencer: "handoff_vencido"`, que faz
  `aberto -= 1`. `handoff::candidatos` tira os vencidos e também os de prazo passado (`vence_em > agora`), e
  `confirmar` exige `aberto == 1` no decisor. Briefing e lista usam o mesmo caminho. Os testes cobrem os dois:
  `c12_vencido_fora_da_lista` e o de ponta a ponta, com `h-vencido` fora do briefing.
- **C13** — `memoria_handoff_listar` chama `handoff::abertos`, que filtra pelo projeto, tira os aceitos e os
  vencidos e devolve id e texto de cada um. O teste `c13_listar_abertos` confere que os aceitos e os de outro projeto
  ficam de fora.
- **C14** — No `SessionStart`, `interromper_abertas` procura as sessões do projeto que começaram e não terminaram,
  fora a atual (`sessoes_sem_fim`), e confirma `estado_da_sessao == "aberta"` no decisor. Para cada uma, aplica
  `SessaoInterrompida`, e `encerrar` grava `sessao_encerrada` com estado `interrompida` e a página `sessoes/<id>`
  com o resumo das anotações. O teste `c14_sessao_interrompida` confere o estado, o resumo, a página e que a sessão
  encerrada e a atual não mudam.
- **C15** — `desligada` já existia e trata `MEMORIA_DESLIGADA` (código do 62, que aparece no diff só como contexto).
  O briefing só sai pelo caminho de `capturar_e_entregar`. O teste `c15_desligada_nao_escreve` espera stdout vazio
  com a variável e o briefing sem ela.

## Execução como prova (ROTEIRO, decisão 5)

Rodado depois da correção `a8155fd`, que mudou o teste das ferramentas da spec 61 (resolução 1 do lote) e os prazos
do hook.

- **C8** — atendido. `cargo test -p memoria --offline --test briefing c8 -- --nocapture`, em build debug:
  `SessionStart com 1.000 páginas: [257.1417ms, 327.9332ms, 285.3388ms]`, e `1 passed; 0 failed`.
- **C11** — atendido. A invariante existe desde a spec 60 (`6a9633b`), em `memoria/dominio.json`, na relação
  `aberto`: `aberto_nunca_negativo`, `>=`, limite `{"t":"quantia","q":0,"u":"handoff"}`. Por isso ela não aparece no
  diff. `cargo test -p memoria --offline --test handoff` dá `4 passed; 0 failed`, e um deles é
  `c10_c11_aceitar_uma_vez_so`: a segunda aceitação volta com `(422)`, o motivo é o texto da invariante dado pelo
  decisor, e `aberto` continua 0.
- A suíte da memória (`cargo test -p memoria --offline`) passou inteira em 4 de 5 rodadas depois da correção. A rodada
  que falhou parou em `servidor.rs::c11_aceito_sobrevive_a_ociosidade` (spec 60), intermitente e fora desta demanda:
  voltou para correção.
