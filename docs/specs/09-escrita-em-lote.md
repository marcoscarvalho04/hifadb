# 09-escrita-em-lote

## Intenção
Várias escritas passam a ser decididas em sequência e gravadas no disco com uma única sincronização por partição, multiplicando a vazão sem relaxar a regra de que "aceita" só é dita depois de a entrada estar no disco (ARQUITETURA 12, item 1 do que os números pedem).

## Depende de
08-medicao

## Critérios
- [ ] **C1** `[dominio]` — `Ecossistema::escrever_lote(&[Acontecimento])` devolve uma decisão por acontecimento, na ordem de entrada.
- [ ] **C2** `[persistencia]` — Com o mesmo relógio, um lote e as mesmas escritas feitas uma a uma com `escrever` deixam o diretório do ecossistema com os mesmos arquivos, byte a byte, inclusive quando o lote atravessa o limite de segmento.
- [ ] **C3** `[dominio]` — Dentro de um lote, cada acontecimento é decidido vendo os efeitos dos aceitos antes dele no mesmo lote: o segundo de dois débitos que juntos violam uma invariante é recusado.
- [ ] **C4** `[dominio]` — Dois acontecimentos com a mesma chave de idempotência no mesmo lote: o segundo recebe a decisão do primeiro, e o registro ganha uma entrada só.
- [ ] **C5** `[performance]` — Um lote com N aceitos numa partição faz naquela partição uma sincronização por segmento fechado durante o lote, mais uma se ficar entrada pendente no segmento aberto, contadas por `Particao::sincronizacoes()`.
- [ ] **C6** `[performance]` — Um lote que toca k partições, sem fechar segmento, faz uma sincronização em cada uma delas e nenhuma nas demais.
- [ ] **C7** `[performance]` — Um lote só de recusas não faz nenhuma sincronização.
- [ ] **C8** `[persistencia]` — Depois de `escrever_lote` devolver `Ok`, reabrir o ecossistema sem fotografia devolve em `ler` os valores de todos os aceitos do lote.
- [ ] **C9** `[dominio]` — `escrever` passa a ser o lote de um acontecimento: não há outro caminho de gravação em `Particao`.
- [ ] **C10** `[dominio]` — Os testes existentes de `cargo test` passam nos dois modos (padrão e segmentos com fotografia).
- [ ] **C11** `[dominio]` — `conformidade/LEIAME.md` descreve o passo `escrever_lote`: lista de acontecimentos, lista de decisões esperadas.
- [ ] **C12** `[dominio]` — Um cenário em `conformidade/cenarios/` com `escrever_lote` passa no executor Python.
- [ ] **C13** `[dominio]` — O mesmo cenário passa no executor Rust.
- [ ] **C14** `[performance]` — O relatório de `examples/medir.rs` tem uma tabela de vazão numa partição com lotes de 1, 10 e 100 acontecimentos.
- [ ] **C15** `[performance]` — Nessa tabela, a vazão com lotes de 100 é ao menos 10 vezes a vazão com lotes de 1.

## Contrato técnico
- Ordem dentro do lote: decidir e aplicar em memória na ordem de entrada, lendo o relógio uma vez por aceito, como `escrever` faz hoje; acrescentar as linhas ao segmento aberto sem sincronizar; ao fim, uma `sync_data` por partição tocada; só então devolver.
- Um segmento que atinge o limite durante o lote é sincronizado e então fechado ali mesmo, antes de o lote seguir: um segmento fechado é sempre inteiro verdade, e os limites de segmento ficam onde ficariam com escritas uma a uma. Cada fechamento custa uma sincronização a mais (emenda de 2026-12-06, decisão humana).
- Erro de E/S em qualquer partição: a chamada devolve `Err`, e cada partição tocada é reconstituída a partir do disco antes disso, para a memória nunca mostrar o que não está sincronizado. Quem chamou repete com as mesmas chaves de idempotência; o que já tinha sido aceito volta como decisão lembrada.
- O passo `escrever_lote` do executor Python chama `escrever` em sequência: o Python é a referência do comportamento, não da gravação.
- Sem dependência nova; sem threads no núcleo.

## Fora de escopo
- Juntar escritas de chamadores concorrentes num lote (fila com espera curta): não há servidor nem chamadores concorrentes ainda; quando houver, a fila só chama `escrever_lote`.
- `processar_prazos` em lote: continua uma sincronização por expiração; prazos vencidos juntos são raros.
- Tolerar linha final truncada por queda no meio da gravação: a recuperação de hoje não muda nesta spec.

## Plano
1. `nucleo/src/segmentos.rs`: separar acrescentar (sem sync) de sincronizar; contador de sincronizações; fechamento adiado para depois do sync.
2. `nucleo/src/particao.rs`: gravação em lote, `escrever` como lote de um, `sincronizacoes()`, reconstituição em erro.
3. `nucleo/src/ecossistema.rs`: `escrever_lote`, agrupando por partição e mantendo a ordem de entrada nas decisões.
4. `nucleo/tests/lote.rs`: C1–C9.
5. `conformidade/LEIAME.md`, `tests/conformidade.py`, `nucleo/tests/conformidade.rs`, cenário `conformidade/cenarios/09-lote.json` (C11–C13).
6. `nucleo/examples/medir.rs`: tabela por tamanho de lote; rodar e regravar `docs/medicoes/`; `ARQUITETURA.md` seção 12 (C14, C15).

## Perguntas em aberto
