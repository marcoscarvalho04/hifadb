# Veredito — 54-cofre-pela-porta

Base: diff `91d6ee4..4f24263`, lido contra a spec. Os testes não foram executados: "atendido" quer dizer que o código
do diff faz o que o critério pede e que há teste afirmando isso.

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

## Porquês

- **C1** — `titulares::guardar` confere `propria_finalidade` e `quem.concedido` e responde 200 com
  `{"referencia": ...}`, que vem de `Cofre::guardar`. O teste `c1_...` verifica que ela começa por `cofre:<titular>/`.
  O sufixo `<n>` não é afirmado.
- **C2** — `propria_finalidade(proposito, finalidade)` responde 403 quando os dois são diferentes, e roda antes de
  tudo o mais em `guardar`. Coberto por `c2_...`.
- **C3** — Se `e_de_titular(titular)` vale e `!cofre.emitido(titular)`, `guardar` responde 400 com
  `decisao_json(Recusada(nao_emitido))`, cuja regra é `REGRA = "titular_nao_emitido"`. O teste `c3_...` afirma
  `corpo["regra"] == "titular_nao_emitido"`. O formato de `decisao_json` não aparece no diff: o campo `regra` no topo
  do corpo só é sustentado por essa asserção.
- **C4** — `PedidoDeGuarda.validade` (instante em ms, opcional) é repassado a `Cofre::guardar`. Na leitura,
  `Cofre::vencida` verifica se a chave venceu; se venceu, `esquecer_registrando` destrói a chave e `cofre.ler` devolve
  `None`, o que dá 410 com `{"esquecido": true}`, a mesma resposta de C8. O teste `c4_...` cobre a chave vencida (410)
  e a que ainda está no prazo (200).
- **C5** — `ler` confere `quem.concedido`, depois `finalidade_de`, depois `propria_finalidade`, e responde 200 com
  `{"texto", "registro"}`. O campo `registro` vai além do corpo `{"texto"}` da spec. Coberto por `c5_...`.
- **C6** — Um propósito concedido mas diferente da finalidade devolvida por `finalidade_de` cai em
  `propria_finalidade` e dá 403. Coberto por `c6_...`, com `atendimento` lendo um conteúdo de `cobranca`.
- **C7** — `quem.concedido(proposito)` é a primeira conferência de `ler`. O teste `c7_...` usa `t-leitor`, que não tem
  `cobranca`, e espera 403.
- **C8** — Depois de `POST /esquecer`, a referência continua sendo achada por `finalidade_de` (as linhas ficam), mas
  `cofre.ler` devolve `None`, e a resposta é 410 com `{"esquecido": true, "referencia"}`. Coberto por `c8_...`.
- **C9** — Se `finalidade_de` devolve `None`, a resposta é 404. Um erro `NotFound` do cofre também vira 404 em
  `falha`. Coberto por `c9_...`.
- **C10** — Antes de responder 200, `ler` chama `registrar` com um acontecimento `conteudo_lido`: autor
  `AUTOR_DO_COFRE` (`sistema:cofre`), papéis `titular` e `leitor` (`participante:<nome>`), dados `referencia` e
  `proposito`. Se o registro não é aceito, a leitura responde 500 e não entrega o texto. O tipo interno entra no
  domínio em `acrescentar_cofre` quando há `titulares` ou relação `pessoal`. O teste `c10_...` acha o acontecimento
  pela travessia e confere autor, papéis e dados.
- **C11** — O acontecimento só leva `referencia` e `proposito`, e `dados_permitidos` do tipo restringe os dados a
  esses dois. O teste `c11_...` afirma que a travessia com o `conteudo_lido` não contém o texto.
- **C12** — O teste `c12_...` faz `POST /cofre`, uma leitura e a espera pelo registro, e depois percorre todos os
  arquivos sob o diretório do ecossistema com `algum_arquivo_contem`, esperando `None` para os bytes do texto. A
  verificação vale para um texto ASCII.
- **C13** — `/cofre` está na lista de rotas, e `autenticar` roda antes do despacho. O teste `c13_...` faz um GET sem
  token e espera 401.

## Fora dos critérios

O passo 1 do plano pede um teste de `Cofre::finalidade_de` em `cofre/tests/cofre.rs`. Esse arquivo não aparece no
diff.

## Execução como prova (ROTEIRO, decisão 5)

- **Testes rodados:**
  - `cargo test -p porta --test cofre_pela_porta`: 13 passaram.
  - Suíte Rust inteira: 467 passaram, 0 falharam, com o clippy limpo.
- **O que mudou depois deste veredito:**
  - O teste de `Cofre::finalidade_de` que o plano pedia entrou em `cofre/tests/cofre.rs` (`spec54_finalidade_de_uma_referencia`).
  - O C1 passou a conferir que o fim da referência é um número a partir de 1.
  - O texto dos testes agora tem acento ("Ana Beatriz Conceição Prado"), e o C12 procura os bytes UTF-8 dele no disco.
- **Nos dados reais da Câmara (spec 55, C8 e C9):**
  - `GET /cofre` com `t-agente-camara` respondeu 403.
  - Com `t-carga-camara` e `prestacao_de_contas`, respondeu 200 com o nome, e a leitura ficou registrada como `cofre/p0/1`.
- **C5:** a resposta traz, além de `texto`, o identificador `registro` do `conteudo_lido`. É um campo a mais, e serve para quem leu provar que a leitura ficou registrada.
