# Veredito: 09-escrita-em-lote

Base: diff `35f73af..8cffc68`. Nenhum teste foi executado. O julgamento vem só da leitura do diff e da spec.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — não atendido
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

**C2.** O relógio continua sendo lido por acontecimento dentro de `gravar`. As linhas são as mesmas. `acrescentar` fecha o segmento no mesmo ponto, ao atingir o limite, só que agora sincroniza antes de fechar. Assim os arquivos ficam iguais nos dois caminhos. O teste `c2_...` usa limite 3 com sete escritas, confirma que um `.indice.json` existe e compara os dois diretórios byte a byte.

**C3.** `gravar` decide e aplica em memória antes do acontecimento seguinte. O teste `c3_...` (limite 100, duas reservas de 60) exige que a segunda seja recusada.

**C4.** `gravar` consulta primeiro a decisão lembrada pela chave. Como o primeiro acontecimento já foi aplicado, o segundo do mesmo lote a encontra. O teste `c4_...` confere que as duas decisões são iguais e que `total() == 2`.

**C5.** Pelo critério, um lote com N aceitos faz 1 sincronização mais 1 por segmento fechado. A implementação sincroniza em `acrescentar` sempre que o segmento atinge o limite e depois faz uma sincronização final em `concluir`. Essa final só chama `sync_data` quando `bytes_abertos > bytes_sincronizados`.

O problema aparece quando o último aceito do lote fecha um segmento. `fechar` zera `bytes_abertos` e `bytes_sincronizados`, então a sincronização final não acontece. A contagem fica igual ao número de fechamentos, e não 1 + fechamentos. Exemplo: com limite 3 e segmento aberto vazio, um lote de 3 aceitos faz 1 sincronização, e o critério prevê 2.

O novo teste `c5_lote_que_atravessa_o_limite_...` (7 aceitos, limite 3, espera 3) e o `c5_uma_sincronizacao_por_lote_numa_particao` (limite 100.000) passam fora desse caso de borda e não o exercitam. Fora da borda, a contagem bate com o critério.

**C6.** `concluir` só é chamado nas partições tocadas, e as demais não recebem sincronização. Como o critério exclui o fechamento de segmento, cada partição tocada com aceitos sincroniza uma vez. O teste `c6_...` usa 4 partições do banco, toca duas e verifica 1 nas tocadas e 0 nas outras.

**C7.** Recusas não acrescentam nada ao segmento. Por isso `sincronizar` não encontra nada pendente e não chama `sync_data`. O teste `c7_...` confere a contagem inalterada.

**C8.** `concluir` sincroniza antes de `escrever_lote` devolver `Ok`. O teste `c8_...` reinicia, confirma que a fotografia não existe e lê os valores dos dois cartões.

**C9.** `Particao::escrever` e `Ecossistema::escrever` agora delegam ao lote. Mas `acrescentar` deixou de sincronizar sozinho, e o diff não mostra o restante de `particao.rs`. Em especial, não mostra `processar_prazos`, que pela seção Fora de escopo continua gravando com "uma sincronização por expiração". Não dá para confirmar que nenhum outro caminho chama `gravar` ou `segmentos.acrescentar` sem passar por `concluir`. O teste `c9_...` só conta duas sincronizações para duas chamadas de `escrever`.

**C10.** Para julgar, seria preciso rodar `cargo test` nos dois modos, e o diff não traz nenhum resultado de execução.

**C11.** `conformidade/LEIAME.md` ganhou a linha `escrever_lote | lista de acontecimentos | lista de decisões, na ordem de entrada; igual a escrevê-los um a um`. A regra de comparação de listas também mudou: elemento a elemento, com o mesmo tamanho.

**C12.** Existe o cenário `conformidade/cenarios/09-lote.json` com `escrever_lote`. `tests/conformidade.py` ganhou `_escrever_lote`, que chama `escrever` em sequência como pede o contrato, e a comparação de listas. Os valores esperados do cenário são coerentes entre si (4411: 10000 − 6000 = 4000, com a segunda reserva recusada; 1234: 5000 − 1000 = 4000; registro de `banco/p0` com 2 entradas).

Três coisas ficam sem confirmação: o diff não mostra que o despacho de passos chega a `_escrever_lote`, os ids esperados (`banco/p1/…`, `banco/p0/…`) dependem do roteamento por hash, que não está no diff, e o cenário não foi executado.

**C13.** `nucleo/tests/conformidade.rs` ganhou o ramo `"escrever_lote"` no despacho e a comparação de listas. O cenário não foi executado, e os ids esperados dependem do roteamento, como em C12.

**C14.** `medir.rs` ganhou `vazao_em_lote` e a seção "Vazão com escrita em lote" com `LOTES = [1, 10, 100]`. Os `\` de continuação de linha removem a indentação seguinte, e o cabeçalho da tabela começa em `|`. `docs/medicoes/2026-12-06.md` foi regravado e traz uma tabela bem formada com linhas para 1, 10 e 100 acontecimentos.

**C15.** Na tabela gravada, o lote de 1 dá 1706/s e o de 100 dá 56967/s, ou seja, 33,4×, acima de 10×. `ARQUITETURA.md` repete esse número (33×).
