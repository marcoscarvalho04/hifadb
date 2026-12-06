# Veredito — 28-leitores-entre-nos

Base: diff `c401963..HEAD`. Execução: `cargo test -p porta --test leitores_entre_nos` — 9 passaram, 0 falharam (1,06 s).

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — atendido

## Porquê

- **C1** — `/atravessar` foi para a thread `leitores` (`porta/src/leitores.rs`). Ela chama `atravessar(&self.malha, …)` sobre uma `Malha` com `mapa.todas()`, ou seja, com todas as partições. O teste `c1_travessia_em_a_chega_ao_que_so_b_cita` manda a travessia ao nó A a partir de `pedido:1`. Ela chega ao cartão, que só a emissão e a reserva gravadas em `banco/p0` (nó B) citam. O teste passa.
- **C2** — `Vista::entrada` ganhou uma versão padrão que lê pelo `trecho` da partição dona. A `Malha` usa essa versão, e o `trecho` da `Malha` busca pela rede as partições de outro nó. `c2_detalhe_traz_a_entrada_de_b` confirma que o `detalhe` contém `banco/p0/2`, a reserva gravada no nó B. O teste passa.
- **C3** — O frescor vem do leitor da vizinhança, que lê todas as partições da `Malha`. `c3_frescor_tem_as_particoes_dos_dois_nos` encontra uma marca `banco/p0` na posição 2 e outra `marketplace/p0` na posição 1. O teste passa.
- **C4** — Os `Avisos` agora são abertos e processados sobre a `Malha`. `c4_inscrito_em_a_recebe_mudanca_de_b` inscreve um participante no nó A e recebe o aviso de `limite_disponivel` do cartão, que mudou numa partição do nó B. O teste passa.
- **C5** — A espera `/avisos?esperar=10000` é aberta no nó A, e só 200 ms depois a compra é gravada. A espera volta com o aviso vindo de B. Se o prazo tivesse vencido, a lista voltaria vazia e a asserção `tem_aviso` falharia. O tempo total também ficou abaixo dos 10 s pedidos. O teste passa.
- **C6** — O participante se inscreve no nó A e A é parado. Uma emissão é então gravada no nó B. Quando A volta, o inscrito recebe o aviso. O leitor retoma da posição gravada e lê `banco/p0` pela rede. O teste passa.
- **C7** — Na `Malha`, um nó que dá erro de conexão entra em recuo, e o `trecho` das partições dele volta vazio (`NotConnected` → `Ok(Vec::new())`). Assim, o leitor passa às outras partições. O teste parte o nó B e grava um pedido no nó A; o aviso de `pedido_vigente` chega. Pela ordem das partições, a de B (`banco`) vem antes da de A, então o teste também exercita o caso de passar adiante. O teste passa.
- **C8** — Isso é atendido no desenho: a espera de `/fluxo` de outro nó caiu para 1 s (`ESPERA_DO_FLUXO`), com recuo de 5 s, então uma travessia espera no máximo cerca de 1 s por uma volta dos leitores presa. No teste `c8_com_b_mudo_a_atravessa_em_menos_de_2_s`, B é um `Mudo` que aceita a conexão e não responde. Três travessias seguidas no nó A voltam com 200, cada uma em menos de 2 s. O teste passa. Ressalva de cobertura: as três travessias acontecem dentro de uma única janela de recuo, então o momento em que o recuo vence e A pergunta de novo a B não é exercitado.
- **C9** — As escritas ficaram na thread do decisor, que não lê mais a vizinhança e os avisos (`andar_leitores` virou `andar_prazos`), então nada nela espera o nó B. `c9_com_b_mudo_a_escreve_em_menos_de_1_s` grava no nó A, numa partição dele, com B mudo, e recebe 200 em menos de 1 s. O teste passa.

## Execução como prova (ROTEIRO, decisão 5)

O veredito ressalvou que o C8 não cobria o fim de uma janela de recuo. Para cobrir esse caso, o teste agora atravessa por 12 s, uma vez a cada 400 ms. Assim ele passa por mais de uma janela de 5 s e inclui o momento em que o nó A volta a perguntar ao nó B mudo:

```
test c8_com_b_mudo_a_atravessa_em_menos_de_2_s ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 13.13s
```
