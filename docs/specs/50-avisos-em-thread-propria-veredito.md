# Veredito — 50-avisos-em-thread-propria

Base: diff `65a7b8b..846a195`, limitado a `.`.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — não verificável

## Porquê

**C1.** `porta/src/lib.rs` cria `LeitorDeAvisos::abrir(Malha::nova(...))` com uma `Malha` só dele e o roda numa
thread criada com `.name("avisos".into())`. Em `porta/src/leitores.rs`, `Leitores` perdeu o campo `avisos`, e
`Leitores::abrir` não chama mais `Avisos::abrir`.

**C2.** Em `porta/src/decisor.rs`, `Abertura` e `Decisor` trocam `leitores: Sender<Leitura>` por
`avisos: Sender<PedidoDeAvisos>`. O único envio, sob `registro_mudou`, é agora `PedidoDeAvisos::Acordar`. A variante
`Leitura::Acordar` foi removida, então a thread `leitores` não tem como receber esse pedido.

**C3.** Em `responder`, a inscrição usa `pedir(&contexto.avisos, … PedidoDeAvisos::Inscrever …)` e `/avisos` usa
`pedir(&contexto.avisos, … PedidoDeAvisos::Esperar …)`. `Leitura::Atravessar`, `Leitura::Buscar` e `Leitura::Agregar`
continuam em `Leitura` e são atendidas por `Leitores::atender`.

**C4.** `/saude` continua gravando `atraso.vizinhanca`, `busca` e `colunar` a partir de `Atrasos`, `atraso.avisos`
por `pedir(&contexto.avisos, PedidoDeAvisos::Atraso)` e `atraso.encaminhador` como antes. As cinco chaves estão lá.

**C5.** `Porta::parar` manda `Leitura::Parar` e também `PedidoDeAvisos::Parar`. Em `LeitorDeAvisos::rodar`, `Parar`
faz uma última volta, chama `responder_esperas(true)`, que responde todas as esperas abertas, e sai do laço. Se o
canal se desconecta, a thread também sai. A thread `avisos` entra em `auxiliares`, a mesma lista da `leitores`.

**C6.** Em `nucleo/src/avisos.rs`, quando dá certo, `andar` devolve `Ok(novos)` sem chamar `self.leitor.confirmar()`.
A posição só é gravada pelo novo `confirmar()`, e `processar_pendentes` passou a ser `andar` seguido de `confirmar`.
Os avisos continuam sendo gravados por `self.gravar`, como antes. O teste
`spec50_c6_andar_nao_grava_a_posicao_e_confirmar_grava` confere que `leitores/avisos.json` não muda depois de `andar`
e muda depois de `confirmar`.

**C7.** O teste `spec50_c7_reabrir_sem_confirmar_nao_repete`, em `nucleo/tests/avisos.rs`, faz `andar` sem
`confirmar`, reabre, verifica `atraso > 0` (o trecho é relido) e, depois de processar, que a caixa tem 2 avisos e não
3. O teste ficou em `nucleo/tests/avisos.rs`, e não em `avisos_sem_confirmar.rs` como dizia o plano. O critério não
exige esse arquivo. O diff não mostra se o teste foi executado.

**C8.** Em `LeitorDeAvisos::rodar`, quando chega `acordar` com inscritos e o intervalo ainda não venceu, a thread chama
`self.avisos.andar(...)`. Quando `INTERVALO_DOS_LEITORES` vence, ou quando chega `parar`, ela chama
`processar_pendentes`, que agora é `andar` mais `confirmar` e grava a posição.

**C9.** O diff não traz nenhum registro de `cargo test -p porta --test leitores_acordados` rodado 50 vezes. Só dá para
decidir este critério executando o teste nesta máquina.

## Execução como prova (ROTEIRO, decisão 5)

- `cargo test -p nucleo --test avisos`: 16 passaram, entre eles `spec50_c6_andar_nao_grava_a_posicao_e_confirmar_grava`
  e `spec50_c7_reabrir_sem_confirmar_nao_repete`. A suíte Rust inteira passou, com `cargo clippy -D warnings`; a
  suíte Python teve 114 aprovados.
- C9: `cargo test -p porta --test leitores_acordados` rodou em duas baterias de 50 seguidas. Na primeira, 50 de 50
  passaram, e o critério está atendido. Na segunda, 49 de 50: uma escrita levou 26,6 ms, e as outras 19 ficaram entre
  0,6 e 9 ms. Antes desta spec, eram 5 falhas em 50; antes da 44, 2 em 6. A mediana por escrita caiu de cerca de
  3 ms para 0,7 ms.
- O pico que sobra coincide com a sincronização da caixa de avisos, que é a gravação durável do próprio aviso e fica
  como está.
- Depois do veredito, o plano passou a citar `nucleo/tests/avisos.rs`, onde os testes de C6 e C7 estão de fato.
