# 12-vizinhanca — veredito

Base: spec `docs/specs/12-vizinhanca.md` e o diff `aedec61..f88014c` limitado a `nucleo/` e `docs/formato-do-registro.md`.
Os vereditos vêm da leitura do código e dos testes. A suíte não foi executada. Também não li o código anterior ao diff, como `Entrada::ligacoes`, `Leitor::gravar` e `comum`.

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

## Porquê

**C1.** `processar` cria uma `Ligacao` com `papel` para cada `(papel, entidade)` de `entrada.ligacoes()` e a indexa sob a entidade citada. `c1_sentido_de_volta` confere que `ligacoes_de("pessoa:Maria")` devolve uma ligação, com o id da compra e o papel `comprador`.

**C2.** `Vizinhanca::abrir` não processa o fluxo. `c2_escrita_legivel_antes_da_vizinhanca` escreve depois de abrir a vizinhança e confere que a escrita foi aceita, que `eco.ler(...)` a devolve e que `ligacoes_de` está vazio.

**C3.** `c3_referencia_nos_dados_vira_ligacao_com_caminho_do_campo` usa uma referência aninhada em `dados.destino.endereco` e espera o papel `destino.endereco`. O caminho do campo é extraído em `Entrada::ligacoes`, que existia antes do diff e não li. O teste cobre o comportamento.

**C4.** `Ligacao` tem os campos `tipo`, `instante` e `sensibilidade`, copiados da entrada. `c4_ligacao_traz_tipo_instante_e_sensibilidade` compara os três com a entrada gravada.

**C5.** `Vizinhanca::frescor` repassa `Leitor::frescor`, que dá por `(fonte, partição)` uma `Marca` com `posicao` e `instante`. `entregar` atualiza os dois a cada entrada. `c5_frescor` confere `(2, Some(instante da última))`.

**C6.** `abrir` relê `vizinhanca/v<i>.jsonl` e reindexa as ligações. `c6_reaberta_tem_as_mesmas_ligacoes` reinicia o ecossistema, reabre a vizinhança e compara as ligações com as de antes. Também confere `atraso == 0`.

**C7.** O conjunto `vistas` de `(entidade, acontecimento, papel)` é refeito a partir dos arquivos ao abrir. `processar` pula as chaves já vistas, e `indexar` também deduplica. `c7_reprocessar_nao_duplica` apaga a posição gravada do leitor, que simula a queda depois de gravar as ligações e antes de gravar a posição. O teste reprocessa e confere 3 ligações em memória e também depois de reabrir.

**C8.** Com `filtro.tipo`, `ligacoes_de` consulta só a fatia daquele tipo. `c8_filtro_por_tipo` confere que todas as ligações devolvidas são do tipo `reserva`.

**C9.** O início vem de `partition_point(|l| l.instante < desde)`, que inclui o `desde`. O corte é feito por `instante > ate`, que inclui o `ate`. `c9_filtro_por_periodo_inclusivo` espera `[2, 3, 4]` para o período de 2 a 4.

**C10.** O primeiro elemento da fatia vem de uma busca binária, que não conta como exame. Depois disso, cada ligação percorrida é contada, inclusive a que interrompe a varredura: 10 devolvidas + 1 = 11. `c10_supernodo_examina_so_a_fatia` usa 10.000 ligações e confere que o aumento de `ligacoes_examinadas()` é ≤ 11.

**C11.** Em `processar`, a ordem é `entregar` (só avança em memória), `write_all` das linhas, `sync_data` de cada parte tocada e, por último, `leitor.confirmar()`. `c11_posicao_nunca_passa_das_ligacoes_gravadas` processa um trecho parcial (`maximo = 3`) e confere que cada posição gravada tem a sua linha em `v0.jsonl`.

Há dois caminhos de queda ou erro em que a posição pode passar à frente de ligações legíveis no disco. Nenhum teste cobre esses caminhos:
- Se `write_all` falha no meio de um trecho, as linhas já escritas desse trecho foram indexadas e entraram em `vistas`, mas a parte delas não passou por `sync_data`. Na próxima chamada, essas ligações são puladas por estarem em `vistas`, e a parte delas não entra em `tocadas`. Por isso não é sincronizada antes de `confirmar`.
- Uma linha final cortada por queda fica sem LF, e o arquivo é aberto em modo de acréscimo. Assim, a primeira linha escrita depois de reabrir se cola à linha cortada. Na leitura seguinte, essa linha combinada não é JSON válido e é descartada, mas a posição dela já foi confirmada. Com isso, a ligação nova se perde de forma permanente.

**C12.** `docs/formato-do-registro.md` ganhou a seção "Vizinhança". Ela descreve o caminho `vizinhanca/v<i>.jsonl` e explica que há uma ligação por linha, terminada em LF. Também diz que a parte é escolhida pelo CRC-32 da entidade citada e dá um exemplo de linha. Por fim, diz que os arquivos são uma projeção que pode ser refeita, como as duplicatas e a linha cortada são tratadas, e a regra de sincronizar antes de gravar a posição.
