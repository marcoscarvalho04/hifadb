# Veredito — 32-conexoes-entre-nos

Base: a spec e o diff `898340f..HEAD` limitado a `.`. Nenhum teste foi executado; o veredito vem da leitura do código e
dos testes no diff.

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

## Por quê

- **C1** — `Cliente::chamar` tira a conexão de `reusar` e a devolve por `guardar` quando a resposta não pede para
  fechar. O pedido sai com `Connection: keep-alive`, e a resposta é lida pelo `Content-Length` (`ler_resposta`), sem
  esperar o fim da conexão. O teste `c1_dez_pedidos_seguidos_saem_por_uma_conexao` faz dez pedidos, confere o corpo de
  cada um e verifica `aceitas == 1`.
- **C2** — `reusar` só devolve uma conexão se `aberta` disser que sim: um `peek` sem bloquear que dá `WouldBlock`. Se o
  `peek` devolve 0 ou erro, a conexão é descartada sem que nada seja enviado por ela. No teste `c2_...`, o servidor
  fecha a conexão depois da primeira resposta e o teste espera o fechamento chegar ao cliente. O segundo pedido recebe a
  própria resposta, e o servidor conta `aceitas == 2`.
- **C3** — `OCIOSA_NO_MAXIMO = 30 s`. `reusar` descarta a conexão com `desde.elapsed()` igual ou acima disso, e
  `guardar` também limpa as vencidas. O teste `c3_...` recua `desde` 31 s e verifica que uma conexão nova é aberta
  (`aceitas == 2`).
- **C4** — `chamar` não tem laço de repetição depois de `trocar`: o erro sobe por `?`, e a conexão é descartada. No teste
  `c4_...`, o servidor responde ao primeiro pedido e fecha sem responder ao segundo, enviado pela conexão reusada. Quem
  chamou recebe erro, o servidor conta `pedidos == 2` (o segundo chegou uma vez só) e `aceitas == 1` (nenhuma conexão
  nova para reenviar).
- **C5** — `reusar` tira a conexão da lista (`pop`) enquanto ela está em uso. Por isso dois pedidos ao mesmo tempo nunca
  compartilham uma conexão. O teste `c5_...` dispara oito pedidos simultâneos contra um servidor que atrasa 200 ms. Cada
  um confere que o corpo traz o próprio alvo, e o servidor conta `aceitas == 8`.
- **C6** — `ler_resposta` muda `manter` para `false` quando vê `Connection: close`, e `chamar` só guarda a conexão com
  `manter` verdadeiro. O teste `c6_...` verifica `guardadas == 0` depois da resposta e uma conexão nova no pedido
  seguinte.
- **C7** — o prazo de leitura vira erro de I/O em `trocar`, e a conexão é largada sem ser guardada. O teste `c7_...`
  verifica `guardadas == 0` depois do prazo estourado. Ele também confere que o pedido seguinte recebe a própria
  resposta, e não a atrasada.
- **C8** — `conectar` procura o endereço em `resolvidos` antes de chamar `resolver` e o guarda depois de conectar. O
  teste `c8_...` guarda um endereço para um nome `.invalid`, que não resolveria. Duas conexões novas a esse nome dão
  certo, e isso só é possível sem resolver de novo.
- **C9** — quando `connect_timeout` falha, `conectar` tira o nome de `resolvidos`. O teste `c9_...` guarda, para um
  nome, um endereço onde ninguém escuta. Ele verifica o erro e que o nome saiu de `resolvidos`.
- **C10** — `GUARDADAS_POR_ENDERECO = 32`, e `guardar` só faz `push` abaixo do teto. Acima dele, a conexão sai de escopo
  e fecha. O teste `c10_...` guarda 40 e verifica 32.
- **C11** — `Porta::parar` chama `atendidas.fechar_todas()`. Essa chamada marca `parando` e faz `shutdown(Both)` em toda
  conexão aceita. Além disso, `atender_conexao` volta sem responder quando recebe um pedido com o nó parando. Quem
  guardou a conexão vê o fechamento em `aberta`, e `chamar_no` segue a lista `mapa.enderecos(no)`. O teste
  `c11_no_parado_nao_responde_pela_conexao_guardada` faz uma escrita levada de A a B, para B com `parar` e espera a
  réplica decidir. Depois verifica que a escrita seguinte, levada por A, recebe 200. O teste não confirma que a conexão
  com B estava guardada no momento da parada. Pelo código, ela estava, porque a primeira escrita passou pelo
  `contexto.cliente`.
- **C12** — `docs/medicoes/2026-12-06-nuvem-2.md` traz mediana e p99 da escrita mandada ao dono (2,08 / 2,89 ms) e da
  levada por outro nó (2,63 / 3,28 ms). Ao lado estão os números da spec 31 (1,86 / 2,60 e 4,96 / 8,88 ms), na mesma
  máquina e zona (`e2-standard-2`, `us-central1-a`). O nome tem o sufixo `-2` porque `nuvem/rodar.py` passou a não
  sobrescrever a rodada do mesmo dia. O título do arquivo diz 2026-12-07, e o nome diz 2026-12-06.

## Execução como prova (ROTEIRO, decisão 5)

- **Suíte:** `cargo test --workspace --offline`, 303 passaram e nenhum falhou (eram 292; mais os 10 testes do cliente e
  o C11). `cargo clippy --workspace --all-targets -- -D warnings` limpo.
- **C11 sem a correção:** com `fechar_todas` e a conferência de `parando` retiradas de `porta/src/lib.rs`, o teste C11
  falha (a conexão guardada pelo nó A responde pelo nó B parado). Com elas de volta, passa.
- **Malha e expedidor:** o plano previa mudar `porta/src/malha.rs`, mas não foi preciso. A malha chama `chamar_no`
  (`malha.rs:77`), e o expedidor chama `levar`, que também passa por `chamar_no`. Os dois usam o cliente do `Contexto`.
- **Containers:** `implantacao/cenario.py` (spec 27) e `implantacao/troca.py` (spec 29) terminaram com "todas as
  conferências passaram". Nos dois, nós são parados e recriados com conexões guardadas apontando para eles.
- **Nesta máquina** (`medicao_nos`, duas rodadas antes e duas depois), o custo de levar uma escrita caiu de 0,7–1,3 ms
  para 0,2–0,4 ms de mediana.
- **C12, nuvem:** `python nuvem/rodar.py --sim` no commit 88e16f5, com o estado vazio no fim (13 recursos destruídos).
  - O nome do arquivo segue a data local, 06/12, e o título segue a data UTC da testadora, 07/12.
  - O `-2` no nome existe porque a rodada sobrescreveu a da spec 31, que tinha a mesma data. O arquivo da spec 31 foi
    restaurado, e o `rodar.py` agora não sobrescreve uma rodada anterior.
