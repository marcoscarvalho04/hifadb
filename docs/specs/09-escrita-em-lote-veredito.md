# Veredito: 09-escrita-em-lote

Base: diff `35f73af..1414727`. Nenhum teste foi executado; o julgamento vem da leitura do diff e da spec.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — não atendido
- **C6** — não atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — não verificável
- **C10** — não verificável
- **C11** — atendido
- **C12** — não verificável
- **C13** — não verificável
- **C14** — não atendido
- **C15** — atendido

## Por quê

**C1.** `Ecossistema::escrever_lote(&[Acontecimento]) -> io::Result<Vec<Decisao>>` percorre os acontecimentos em ordem e acrescenta uma decisão para cada um. O teste `c1_uma_decisao_por_acontecimento_na_ordem_de_entrada` confere o tamanho e a ordem aceita/recusada/aceita.

**C2.** A única mudança na gravação é quando acontece o `sync_data`: as linhas e o fechamento do segmento são os mesmos dos dois jeitos, porque `acrescentar` continua fechando o segmento ao atingir o limite. O relógio é passado para `gravar` por acontecimento, como antes. O teste `c2_...` usa limite 3, confirma que um `.indice.json` foi criado e compara os diretórios byte a byte.

**C3.** `gravar` decide e aplica em memória antes do próximo acontecimento do lote. O teste `c3_...` (limite 100, duas reservas de 60) espera que a segunda seja recusada.

**C4.** `gravar` consulta a decisão lembrada pela chave antes de decidir. Como o primeiro acontecimento já foi aplicado em memória, o segundo do mesmo lote a encontra. O teste `c4_...` confere que as duas decisões são iguais e que `total() == 2`.

**C5.** `acrescentar` passou a chamar `self.sincronizar()` e depois `self.fechar()` quando o segmento atinge o limite, no meio do lote. `concluir` sincroniza de novo no fim. Um lote cujos aceitos atravessam o limite de segmento faz então duas ou mais sincronizações na partição, e não exatamente uma. Isso também vai contra o contrato ("uma `sync_data` por partição tocada") e contra o passo 1 do plano ("fechamento adiado para depois do sync"). O teste `c5_...` usa limite 100.000 e por isso não cobre esse caso. O caso fica de fora só quando o lote termina exatamente no limite, porque aí o `sincronizar` final não encontra nada pendente.

**C6.** As partições que não são tocadas não recebem `concluir`, e uma partição tocada só por recusas cai no `sincronizar` sem nada pendente. A parte "nenhuma nas demais" é cumprida. A parte "uma sincronização em cada uma delas" falha pelo mesmo motivo do C5 quando o lote atravessa o limite de segmento em alguma das k partições. O teste `c6_...` usa limite 100.000.

**C7.** `sincronizar` só chama `sync_data` quando `bytes_abertos > bytes_sincronizados`. Recusas não acrescentam nada, então nada é sincronizado. O teste `c7_...` confere isso.

**C8.** `concluir` sincroniza antes de `escrever_lote` devolver `Ok`. O teste `c8_...` reabre, confirma que a fotografia não existe e lê os valores dos dois cartões.

**C9.** `Particao::escrever` e `Ecossistema::escrever` agora delegam para o lote. Mas `acrescentar` deixou de sincronizar, e o diff não mostra o resto de `particao.rs`. Não dá para confirmar que nenhum outro caminho (por exemplo `processar_prazos`, que pela seção Fora de escopo "continua uma sincronização por expiração") chama `gravar` ou `segmentos.acrescentar` sem passar por `concluir`. Se algum chamar, essa gravação ficaria sem sincronização. O teste `c9_...` só conta duas sincronizações para duas chamadas de `escrever`.

**C10.** Depende de rodar `cargo test` nos dois modos, e nenhum resultado de execução está no diff.

**C11.** `conformidade/LEIAME.md` ganhou a linha `escrever_lote | lista de acontecimentos | lista de decisões, na ordem de entrada; igual a escrevê-los um a um`, e a regra de comparação de listas foi ajustada.

**C12.** O cenário `conformidade/cenarios/09-lote.json` existe com `escrever_lote`, e `tests/conformidade.py` ganhou `_escrever_lote` e a comparação de listas. O diff não mostra se o despacho de passos encontra `_escrever_lote`, e o cenário não foi executado. Os ids esperados (`banco/p1/…`, `banco/p0/…`) dependem do roteamento por hash, que não aparece no diff.

**C13.** `nucleo/tests/conformidade.rs` ganhou o ramo `"escrever_lote"` e a comparação de listas, mas o cenário não foi executado. Os ids esperados dependem do roteamento, como no C12.

**C14.** O relatório tem os dados de 1, 10 e 100, mas a tabela sai malformada. A string de formato em `medir.rs` produz a linha de cabeçalho `         | Acontecimentos por lote | ...` com 9 espaços à esquerda, logo depois de uma linha em branco, e `docs/medicoes/2026-12-06.md` foi gravado assim. Em Markdown essa linha vira bloco de código indentado, e a linha `|---|---|---|` fica sem cabeçalho, então não se forma uma tabela. A frase anterior também tem espaços espúrios no meio ("decidido em          ordem").

**C15.** O relatório gravado mostra 2108/s com lote de 1 e 55600/s com lote de 100 (26,4×, ou seja, ≥ 10×). `ARQUITETURA.md` repete o número (26×).
