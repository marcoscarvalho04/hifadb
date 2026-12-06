# 24-medicao-final — veredito

Base: `docs/specs/24-medicao-final.md` e `git diff 96f9299..0a659a1 -- . ':!Cargo.lock'`. Nada foi executado; o veredito vem do diff.

## Critérios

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
- **C12** — não atendido
- **C13** — atendido

## Por quê

- **C1** — `porta/examples/medicao_final.rs` não lê entrada nenhuma. Ele monta o texto e grava em `CARGO_MANIFEST_DIR/../docs/medicoes/<hoje()>-final.md` com `fs::write`. O arquivo `docs/medicoes/2026-12-06-final.md` aparece no diff com exatamente o formato que o programa produz (por exemplo `2731.6 µs` sai de `us()`, e `3052 escritas/s` sai de `{por_segundo:.0}`). Não compilei nem rodei o programa. O helper `tests/comum.rs` (`Ambiente`, `Cliente`, `emissao`, `brl`) não está no diff, então a confirmação vem só do arquivo gerado.
- **C2** — Linha "Sem réplica | 0.53 ms | 2.37 ms", com 300 amostras numa conexão mantida, pela porta HTTP (`escritas_isoladas(&Ambiente::novo())`).
- **C3** — Linha "Uma réplica exigida | 13.22 ms | 26.17 ms". O decisor roda com `replicas_exigidas = 1` e a réplica com `replica_de`, as duas pela porta.
- **C4** — "64 chamadores, 6400 escritas aceitas, **3052 escritas/s**". São 64 threads com 100 escritas cada, contra o decisor que exige uma réplica.
- **C5** — "Da resposta da escrita ao aviso no inscrito que espera (`/avisos?esperar`)": 300 amostras, mediana 73.34 ms e p99 78.69 ms. O tempo vai da resposta do `POST /escrever` até a chegada do aviso a um ouvinte que faz long-poll com `esperar=5000`.
- **C6** — Linha do leitor de vizinhança: 300 amostras, mediana 2731.6 µs e p99 15343.8 µs, medida no núcleo direto (`Vizinhanca::processar_pendentes` depois de cada reserva). Ressalva: a medida cronometra o processamento, mas não confere que o sentido de volta ficou atravessável.
- **C7** — 100.000 entidades indexadas em 1092.16 ms. Depois disso, cada nova que casa por CPF vira entendimento com mediana de 76961.0 µs e p99 de 260881.0 µs, em 300 amostras. O código confere com `assert!(!inferidor.entendimentos_de(&novo).is_empty())`.
- **C8** — "8200 | 8200 (100.0%)", num fluxo de 2.000 pedidos com produto, pedido e conta em partições diferentes. A porcentagem é calculada: o código conta as entradas cujos efeitos caem todos na partição onde a entrada foi registrada. Ressalvas:
  - `pedido_feito` não tem efeitos, então `all` sobre a lista vazia conta como "numa partição só" sem medir nada.
  - A coluna "Transações entre partições" é o literal `0` no código, não uma medida.
  - "Acontecimentos por pedido" desconta um `200` fixo.
- **C9** — Arrendamento de 1000 ms e 5 trocas, pela porta. A mediana é 1089.98 ms e o máximo 1094.32 ms. Com 5 amostras, o "p99" do código cai no índice 4, que é o máximo, e o texto o chama assim. O relógio começa antes de `parar()`, então o tempo de parar entra na medida.
- **C10** — "`agregar` sobre 100.000 linhas da projeção colunar | 20 | 66.14 ms | 80.23 ms", com `assert_eq!(a.contagem, 100_000)`. Desvio do contrato técnico: só 20 amostras. O contrato pede pelo menos 200 em toda latência, e a única exceção que ele abre é a troca de decisor.
- **C11** — Mediana de 32.0 µs no frio e de 30.5 µs no morno, 300 amostras cada. O arquivo explica que o frio está no mesmo disco. O código só garante `frios_lidos() > 0`, não que cada leitura da faixa fria foi fria.
- **C12** — A edição do `ARQUITETURA.md` acrescentou a tabela nova e a lista, mas não apagou a tabela antiga. Depois da lista sobra uma linha `---|---|---|`, e em seguida vêm as linhas velhas. Entre elas, "Sentido de volta das ligações e avisos | Milissegundos depois da escrita | |" e "Inferência por identificador e estrutural | Segundos | |" têm a célula "Medido" vazia. A linha "Leitura na superfície" e a antiga "Escrita na superfície" também aparecem duplicadas. O resto da tabela antiga está fora do contexto do diff, então pode haver mais células vazias.
- **C13** — A tabela nova marca três metas como "não atingida", cada uma com o motivo:
  - escrita com réplica exigida: a réplica dorme 10 ms quando não há nada novo;
  - aviso pela porta: os leitores andam a cada 50 ms;
  - vazão linear: um disco só.

  A lista "O que os números pedem" (itens 3, 4 e 6) repete os mesmos motivos. As outras metas com alvo foram atingidas pelos números (por exemplo, 77 ms contra "segundos" e 100% contra "mais de 90%").

## Fora dos critérios

- O diff mexe em código de produção que o plano não previa:
  - `porta/src/http.rs`: `connect_timeout` de no máximo 250 ms em `obter`;
  - `porta/src/lib.rs`: `replicar` passa a fazer `break` em vez de `continue` quando o decisor não responde.

  Essas mudanças alteram o comportamento da réplica, e a spec diz que o que a medição mostrar "vira lista, não código nesta spec".

## Execução como prova (ROTEIRO, decisão 5)

O C12 não atendido era real. A edição da seção 12 deixou a tabela antiga depois da lista, com três células "Medido" vazias. Ela foi apagada, e a seção 12 tem agora uma tabela só, sem célula vazia.

As ressalvas foram fechadas no programa:

- **C10:** o `agregar` passou a 200 amostras.
- **C6:** cada amostra confere que da reserva se chega ao cartão (`ligacoes_de` não vazio).
- **C11:** confere que cada leitura da faixa fria abre o frio, e que nenhuma da faixa morna o abre.
- **C8:** a coluna "Transações entre partições", que era um `0` literal, saiu. O texto diz que o núcleo não tem esse mecanismo (`particao_unica`) e que o `pedido_feito`, sem efeito, conta como local.

O código de produção fora do plano (prazo de conexão de 250 ms e `break` na réplica) é a correção de um defeito da spec 23 que a medição revelou. A troca de decisor levava cerca de 4,1 s com arrendamento de 1 s: no Windows, conectar a uma porta fechada leva cerca de 2 s para recusar. Ela está no commit próprio 302b8f9. Depois dela, a troca leva 1,1 s, e `cargo test -p porta --test replica` passa em 0,7 s (12 passed).

`cargo run --release --example medicao_final -p porta` rodou de novo sem intervenção. Gravou `docs/medicoes/2026-12-06-final.md`, que traz os números de C2–C11, e a ARQUITETURA cita esses números. Workspace inteiro: nenhuma falha. `cargo clippy --workspace --all-targets -- -D warnings`: limpo.
