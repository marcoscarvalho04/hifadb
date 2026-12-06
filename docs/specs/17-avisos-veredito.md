# 17-avisos — veredito

Base: `docs/specs/17-avisos.md` e `git diff d769a9b..fa562e0 -- nucleo/`. Os testes foram lidos, não executados.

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
- **C13** — atendido
- **C14** — atendido
- **C15** — atendido

## Por quê

- **C1**: em `Avisos::gravar`, um efeito casa quando `relacao == inscricao.relacao` e `inscricao.entidade` é `None` ou igual à entidade (`is_none_or`). O teste `c1_...` escreve em CARTAO e OUTRO e espera dois avisos, um de cada entidade.
- **C2**: com `entidade: Some(e)`, o mesmo `is_none_or` deixa passar só `e`. O teste `c2_...` espera um aviso só, de CARTAO.
- **C3**: sem `relacao == inscricao.relacao`, `casa` é falso e nada vai para a fila. O teste `c3_...` se inscreve em `limite_comprometido`, emite e não recebe nada.
- **C4**: `Aviso` tem `acontecimento` (`entrada.id`), `tipo`, `instante`, `entidade`, `relacao` e `valor`, todos preenchidos a partir da `Entrada` e do efeito. O teste `c4_...` compara cada campo com a última entrada do banco.
- **C5**: a escrita não chama `Avisos`. O aviso só nasce em `processar_pendentes`, que roda depois e por fora dela. O teste `c5_...` confirma que a escrita foi aceita e já se lê, que ainda não há aviso, e que ele aparece depois de processar.
- **C6**: `posicao = caixa.avisos.len() + fila.len()` no momento em que o aviso entra na fila, e só entra quem casa. Assim as posições saem contíguas a partir de 0 e cada uma é igual ao índice no vetor. `receber` faz `skip(desde).take(maximo)` sobre esse vetor, o que dá posição ≥ `desde`, em ordem. O teste `c6_...` checa `[0,1,2]` e `receber("risco",1,1)`.
- **C7**: `vistos` guarda (acontecimento, entidade, relação). Ele é reconstruído do arquivo em `abrir_caixa`, e `gravar` pula a chave que já está em `vistos` ou na fila. O teste `c7_...` apaga a posição do leitor, reprocessa e continua com um aviso só.
- **C8**: as inscrições são gravadas em `avisos/inscricoes.json` por `gravar_atomicamente` e relidas em `abrir`. As caixas são reabertas a partir dos `*.jsonl` do diretório. O teste `c8_...` reinicia e confere a mesma lista de avisos, a mesma inscrição e um aviso novo depois disso.
- **C9**: um aviso só é gerado quando `propositos[inscricao.proposito]` contém `entrada.sensibilidade`. O teste `c9_...` usa um diagnóstico de sensibilidade `saude`: `atendimento` não recebe aviso e `medico` recebe um.
- **C10**: `inscrever` devolve erro quando `eco.dominio.propositos` não tem o propósito. Teste `c10_...`.
- **C11**: `nome_valido` aceita só `[a-z0-9_-]`, sem nome vazio, e é checado antes de qualquer outra coisa em `inscrever`. O teste `c11_...` cobre `Risco`, `../risco`, `""` e `risco.json`.
- **C12**: `desinscrever` tira o nome de `inscricoes` e grava o arquivo de novo. A caixa fica em memória e no disco. O teste `c12_...` processa uma mudança nova depois de desinscrever e continua com o único aviso já entregue.
- **C13**: `abrir_caixa` chama `cortar_linha_incompleta`, agora em `arquivos.rs` e usada também por `vizinhanca.rs`, antes de ler o arquivo. Ao reprocessar, o primeiro aviso cai em `vistos`, e o segundo volta com `posicao = len() = 1`, a mesma de antes. O teste `c13_...` corta 10 bytes, apaga a posição do leitor e compara o resultado com a lista original.
- **C14**: em `processar_pendentes`, `leitor.confirmar()` só roda quando `gravar` dá `Ok`, e `gravar` faz `write_all` e depois `sync_data` em cada caixa antes de retornar. Se der erro, `leitor.desfazer()` roda e as caixas são relidas do disco. Não há teste próprio para C14: o veredito vem da leitura do código. O diretório não passa por `fsync` quando o `.jsonl` é criado em `inscrever`. O critério pede que os avisos estejam sincronizados, e o `sync_data` do arquivo cumpre isso.
- **C15**: `inscrever` devolve erro quando `eco.dominio.relacoes` não tem a relação. Teste `c15_...`.

## Execução como prova (ROTEIRO, decisão 5)

`cargo test --test avisos` em fa562e0: `test result: ok. 14 passed; 0 failed` (C14 é provado pela ordem no código, como diz o veredito). Suíte inteira do núcleo verde; `uv run pytest -q`: 72 passed.
