# Veredito: 09-escrita-em-lote

Base: diff `35f73af..8acfd29`. Nenhum teste foi executado. O julgamento vem só da leitura do diff e da spec.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — não verificável
- **C10** — não verificável
- **C11** — atendido
- **C12** — não verificável
- **C13** — não verificável
- **C14** — atendido
- **C15** — atendido

## Por quê

**C1.** `Ecossistema::escrever_lote(&[Acontecimento]) -> io::Result<Vec<Decisao>>` percorre os acontecimentos na ordem e empurra uma decisão para cada um. O teste `c1_uma_decisao_por_acontecimento_na_ordem_de_entrada` confere o tamanho e a sequência aceita/recusada/aceita.

**C2.** O relógio continua sendo lido dentro de `gravar`, por acontecimento, e as linhas escritas são as mesmas nos dois caminhos. `acrescentar` fecha o segmento no mesmo ponto, ao atingir o limite, e agora sincroniza antes de fechar. O teste `c2_...` usa limite 3 com sete escritas (cinco viram entradas), exige que exista um `.indice.json` e compara os dois diretórios byte a byte.

**C3.** `gravar` decide e aplica em memória antes do acontecimento seguinte. O teste `c3_...` (limite 100, duas reservas de 60) exige que a segunda seja recusada.

**C4.** `gravar` consulta primeiro a decisão lembrada pela chave. Como o primeiro acontecimento já foi aplicado, o segundo do mesmo lote a encontra. O teste `c4_...` confere que as duas decisões são iguais e que `total() == 2`.

**C5.** O critério foi reescrito: uma sincronização por segmento fechado, mais uma só se ficar entrada pendente no segmento aberto. A implementação segue essa regra. `acrescentar` chama `sincronizar` antes de `fechar` sempre que o segmento atinge o limite, e esse fechamento sempre tem bytes pendentes, porque a última linha acabou de ser escrita. No fim do lote, `concluir` chama `sincronizar`, que só faz `sync_data` quando `bytes_abertos > bytes_sincronizados`. Como `fechar` zera os dois contadores, o segmento aberto sem entrada pendente não ganha sincronização extra. Os três testes cobrem os casos:
- `c5_uma_sincronizacao_por_lote_numa_particao`: sem fechamento, 1 sincronização.
- `c5_lote_que_atravessa_o_limite_...`: 7 aceitos com limite 3, 2 fechamentos mais 1 pendente, total 3.
- `c5_lote_cujo_ultimo_aceito_fecha_o_segmento_...`: 3 aceitos com limite 3, total 1 e segmento aberto vazio.

O contador é `Particao::sincronizacoes()`, que lê `Segmentos::sincronizacoes`.

**C6.** `concluir` só é chamado nas partições tocadas, e as demais não recebem sincronização. O teste `c6_...` usa 4 partições do banco e toca duas delas, com limite 100.000, de modo que nenhum segmento fecha. Ele exige 1 sincronização em cada partição tocada e 0 nas outras.

**C7.** Uma recusa não acrescenta nada ao segmento. Por isso `sincronizar` não encontra bytes pendentes e não chama `sync_data`. O teste `c7_...` confere que a contagem fica igual.

**C8.** `concluir` sincroniza antes de `escrever_lote` devolver `Ok`. O teste `c8_...` reinicia, confirma que a fotografia não existe e lê os valores dos dois cartões (4900 e 700).

**C9.** `Particao::escrever` e `Ecossistema::escrever` agora delegam ao lote, e o teste `c9_...` conta duas sincronizações para duas chamadas. Mas `acrescentar` deixou de sincronizar sozinho, e o diff não mostra o restante de `particao.rs`. Em particular, não mostra `processar_prazos`, que a seção Fora de escopo diz continuar com "uma sincronização por expiração". Pelo diff, não dá para confirmar que nenhum outro caminho chama `gravar` ou `segmentos.acrescentar` sem passar por `concluir`.

**C10.** Julgar este critério exige rodar `cargo test` nos dois modos, e o diff não traz nenhum resultado de execução.

**C11.** `conformidade/LEIAME.md` ganhou a linha `escrever_lote | lista de acontecimentos | lista de decisões, na ordem de entrada; igual a escrevê-los um a um`. A regra de comparação de listas também mudou: elemento a elemento, com o mesmo tamanho.

**C12.** O cenário `conformidade/cenarios/09-lote.json` existe e tem passos `escrever_lote`. `tests/conformidade.py` ganhou `_escrever_lote`, que chama `escrever` em sequência, como o contrato pede, e ganhou também a comparação de listas. Os valores esperados são coerentes entre si:
- cartão 4411: 10000 − 6000 = 4000, com a segunda reserva recusada por `nunca_negativo`;
- cartão 1234: 5000 − 1000 = 4000;
- `banco/p0` com 2 entradas;
- a chave L3 continua lembrada depois de reiniciar.

Três coisas ficam sem confirmação: o diff não mostra que o despacho de passos chega a `_escrever_lote`; os ids esperados (`banco/p1/…`, `banco/p0/…`) dependem do roteamento por hash, que não está no diff; e o cenário não foi executado.

**C13.** `nucleo/tests/conformidade.rs` ganhou o ramo `"escrever_lote"` no despacho e a comparação de listas em `contem`. O cenário não foi executado, e os ids esperados dependem do roteamento, como em C12.

**C14.** `medir.rs` ganhou `vazao_em_lote`, `LOTES = [1, 10, 100]` e a seção "Vazão com escrita em lote", medida numa partição. `docs/medicoes/2026-12-06.md` foi regravado com essa tabela, que tem linhas para 1, 10 e 100 acontecimentos por lote.

**C15.** Na tabela gravada, o lote de 1 dá 1706/s e o lote de 100 dá 56967/s: 33,4×, acima de 10×. `ARQUITETURA.md` repete o número (33×).

## Decisão humana (2026-12-06)

C9, C10, C12 e C13 fechados: a execução é aceita como prova, como na spec 07.

- **C9:** `processar_prazos` grava por `self.escrever` (`nucleo/src/particao.rs`), que é o lote de um; `gravar` só é
  chamado por `Particao::escrever_lote` e `Ecossistema::escrever_lote`, ambos terminando em `concluir`.
- **C10 e C13:** `cargo test` em `nucleo/`: 41 testes, 41 passam (conformidade 15, nos dois modos; fotografia 12;
  lote 11; segmentos 3), com `09-lote.json` incluído.
- **C12:** `uv run pytest`: 72 testes, 72 passam, com `09-lote.json` incluído.
