# Veredito — 26-pedidos-entre-nos

Base: spec `docs/specs/26-pedidos-entre-nos.md` e `git diff 923309b..HEAD`. Julgado só pela leitura: a execução de
`cargo test -p porta --test entre_nos` foi negada pela permissão deste ambiente. Nenhum teste foi visto passar.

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

## Porquê

- **C1**: o encaminhador e o cartório saíram da thread do decisor (`decisor.rs`: `andar_leitores` agora roda só os
  prazos, a vizinhança e os avisos) e foram para a thread `expedidor` (`lib.rs`, `Expedidor::rodar`). Por isso uma
  espera de rede presa no nó B não segura o lote do decisor de A. Uma escrita numa partição local vai só para o decisor
  local (`decidir_nos_donos`). O `/saude` lê o atraso de um `AtomicU64`, sem esperar o expedidor. Teste: `c1_...` com
  `Mudo` e `elapsed() < 1 s`.
- **C2**: `Malha::escrever_lote` chama `decidir_nos_donos`, que manda cada acontecimento ao nó dono. O encaminhador
  de A lê as partições locais (`mapa.locais()`) e entrega o `reserva_de_estoque` a B. Teste: `c2_...` espera o estoque
  7 em B.
- **C3**: a resposta é escrita pela mesma `Vista`, e por isso vai para a partição do pedido em A. A decisão remota volta
  como `Decisao` (`decisao_de_json`), com o `id` que a resposta usa. Teste: `c3_...` confere em A que `confirmado_por`
  começa pela partição do produto.
- **C4**: `decisao_de_json` reconstrói a `Recusa` com `regra`, `versao`, `motivo` e `detalhes`. Teste: `c4_...` espera
  `recusado_por = estoque_nunca_negativo` em A.
- **C5**: quando o nó não responde, `processar_pendentes` falha e a posição fica na última confirmada. O expedidor
  tenta de novo a cada 50 ms. Teste: `c5_...` para B, pede em A, sobe B e espera o efeito em B e a confirmação em A,
  sem escrita nova em A.
- **C6**: um leitor sem arquivo de posição recomeça do início (`Leitor::abrir`), e o efeito único vem das chaves
  `<id>/pedido/<i>`. Teste: `c6_...` apaga `leitores/encaminhador.json`, reabre A e confere que o total de entradas da
  partição em B e o estoque não mudam.
- **C7**: o expedidor grava `encaminhador.atraso(&locais)` em `atraso_do_encaminhador` a cada volta, e o `/saude`
  publica esse valor em `atraso.encaminhador`. O pedido não confirmado conta 1. Teste: `c7_...`.
- **C8**: `/fluxo` aceita `Quem::No` e devolve `{"entradas", "total"}`. Um participante que não é réplica continua
  recebendo 403. Teste: `c8_...` confere `total = 1` e o tipo da entrada.
- **C9**: `Ordem::Fluxo` ganhou o campo `replica`, e a marca `replicado` só sobe quando ele é verdadeiro. Esse campo
  só é verdadeiro para `Quem::Participante` réplica. Teste: `c9_...` faz um `/fluxo desde=1` com o token dos nós
  enquanto há uma escrita pendente com uma réplica exigida, e a escrita volta 503.
- **C10**: `Expedidor::abrir` só cria o `Cartorio` se `mapa.local(("cartorio", 0))`. A abertura antiga, no decisor
  (`particoes_da_fonte(cartorio) > 0`), foi removida. Teste: `c10_...` espera `cartorio/acordos.json` em A e confere
  que o arquivo não existe em B.
- **C11**: o cartório usa uma `Malha` sobre todas as partições do mapa e lê `banco/p0` localmente e `marketplace/p0`
  em B por `/fluxo`. A situação é gravada por `escrever_lote`, que vai ao dono. Teste: `c11_...`. Uma ressalva: o teste
  lê a situação do acordo, que fica em `cartorio/p0` no nó A, pelo nó B. Isso depende de a leitura ser roteada entre
  nós, e esse roteamento está fora deste diff.
- **C12**: o prazo da reserva vence no decisor de A, o cartório testemunha a `expiracao` e pede o `cancelamento`. Esse
  pedido vai pela `Malha` ao dono do pedido, em `marketplace/p0` no nó B, e o domínio do teste autoriza
  `fonte:cartorio`. Teste: `c12_...`. A mesma ressalva do C11 vale aqui: o teste lê o pedido, que fica em B, pelo nó A.

## Execução como prova (ROTEIRO, decisão 5)

O veredito leu o diff, mas não pôde rodar os testes. Eles rodaram no fechamento:

- `cargo test -p porta --offline --test entre_nos` em 691bc86: 12 passaram, nenhum falhou, em 5,5 s. Os 12 testes
  cobrem os critérios C1 a C12.
- `cargo test --workspace --offline`: 273 passaram, nenhum falhou.
- `cargo clippy --workspace --all-targets -- -D warnings`: sem aviso.

O C1 roda contra um nó "mudo", que aceita a conexão e nunca responde. A escrita local no nó A voltou aceita em menos de
1 s enquanto o encaminhador estava preso esperando esse nó.

Sobre a ressalva de C11 e C12: a leitura levada ao nó dono é da spec 25 (critérios C7 e C8), fechada antes desta. Os
testes `c7_ler_em_a_o_que_b_tem` e `c8_por_que_em_a_o_que_b_tem`, de `porta/tests/nos.rs`, a provam.
