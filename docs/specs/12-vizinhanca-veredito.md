# Veredito — 12-vizinhanca

Base: `docs/specs/12-vizinhanca.md` e `git diff aedec61..51f39d8 -- .`. Nada foi executado; o veredito vem da leitura do diff.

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
- **C11** — não atendido
- **C12** — atendido

## Porquê

**C1.** `Vizinhanca::processar_pendentes` cria, para cada par `(papel, entidade)` de `entrada.ligacoes()`, uma `Ligacao` com `acontecimento = entrada.id` e o papel, e a indexa sob a entidade citada. O teste `c1_sentido_de_volta` espera uma ligação para `pessoa:Maria` com o id da compra e o papel `comprador`. Ressalva: `Entrada::ligacoes()` já existia e não aparece no diff.

**C2.** A vizinhança não está no caminho da escrita: ela só lê o fluxo quando alguém chama `processar_pendentes`. O teste `c2_…` abre a vizinhança, escreve, confere `aceita()` e `ler("pedido:1", "pedido_vigente")`, e espera `ligacoes_de` vazio.

**C3.** O papel vem de `entrada.ligacoes()`. O teste `c3_…` põe uma referência em `dados.destino.endereco` e espera uma ligação para `endereco:9` com o papel `destino.endereco`. Ressalva: o caminho do campo é produzido por `ligacoes()`, que não está no diff, e a parte de `docs/formato-do-registro.md` que define esse caminho também não.

**C4.** `Ligacao` tem `tipo`, `instante` e `sensibilidade`, copiados da entrada. O teste `c4_…` compara os três com os da última entrada da partição.

**C5.** `Vizinhanca::frescor` devolve `leitor.frescor()`, o mapa `(fonte, índice) → Marca { posicao, instante }` da spec 11. O teste `c5_frescor` espera `(2, Some(instante da última))` para `marketplace/0`.

**C6.** `abrir` lê `v<i>.jsonl` e indexa cada linha. A posição foi gravada por `confirmar`, e por isso o leitor reaberto não tem atraso. A ordem também se mantém: as ligações de uma entidade ficam num só arquivo, na ordem em que foram processadas, e `indexar` insere depois dos instantes iguais. O teste `c6_…` reinicia o mundo, reabre e espera as mesmas ligações e `atraso == 0`.

**C7.** O conjunto `vistas`, de chave `(entidade, acontecimento, papel)`, é preenchido ao abrir com as linhas do disco. `processar_pendentes` pula uma chave já vista sem escrevê-la, e `indexar` recusa uma chave repetida. O teste `c7_…` apaga `leitores/vizinhanca.json` para simular a queda, reprocessa e espera 3 ligações em memória e 3 depois de reabrir.

**C8.** Com `filtro.tipo`, `ligacoes_de` lê só a fatia `tipos.get(tipo)`. O teste `c8_…` espera uma única ligação, do tipo `reserva`, para o cartão.

**C9.** `inicio = partition_point(instante < desde)` cai no primeiro instante `>= desde`. O laço para no primeiro instante `> ate`. Os dois limites ficam incluídos. O teste `c9_…` espera `[2, 3, 4]` para o período de 2 a 4.

**C10.** A busca binária pula as ligações anteriores a `desde`, sem contá-las. A partir daí, o contador sobe uma vez para cada ligação visitada, e a primeira que passa de `ate` é contada e encerra o laço. Isso dá 10 + 1 = 11 ligações examinadas. O teste `c10_…` usa 10.000 pedidos e o período de 5001 a 5010, e espera 10 ligações e um aumento `<= 11` no contador.

**C11.** No caminho normal, a ordem está certa: `entregar` só avança a posição em memória, depois vêm `write_all`, `sync_data` das partes tocadas e, por último, `confirmar`. O caminho de erro quebra o critério. Se `write_all` ou `sync_data` falha, o `?` sai antes de `confirmar`, mas `entregar` já avançou as marcas em memória e deixou `pendente = true`. As ligações que ainda não foram escritas se perdem, porque `novas` é local. Na chamada seguinte de `processar_pendentes` na mesma `Vizinhanca`, `entregar` começa da posição já avançada e `confirmar` grava no disco uma posição que cobre um trecho cujas ligações nunca foram gravadas nem sincronizadas. O teste `c11_…` também não prova a ordem. Ele lê os arquivos só depois que a chamada inteira terminou, então passaria mesmo se a posição fosse gravada antes das ligações.

**C12.** `docs/formato-do-registro.md` ganhou a seção "Vizinhança". Ela traz o caminho `vizinhanca/v<i>.jsonl`, uma linha por ligação terminada em LF, e a regra da parte (CRC-32 da entidade citada). Também traz um exemplo de JSON, que bate com `Linha` (`entidade` mais os campos de `Ligacao` achatados), o tratamento de linhas repetidas e da linha final cortada, e a ordem entre a sincronização e a posição.
