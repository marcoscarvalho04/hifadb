# 16-cotas — veredito

Base: `git diff cfd3258..2cdc056 -- nucleo/`, lido contra `docs/specs/16-cotas.md`. Nada foi executado; o veredito vem da leitura do código e dos testes do diff.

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
- **C14** — não verificável
- **C15** — atendido

## Por quê

**C1** — `Dominio::relacao` (dominio.rs), quando `dado.cotas` é `Some(n)`, exige `tipo.e_quantia()` e que todo invariante seja `MaiorOuIgual` com limite 0; senão devolve erro com "cotas". Também recusa `n < 2`, o que o critério não pede mas não contradiz. Os testes cobrem três casos: comparação `<=`, limite 5 e tipo texto. Uma relação com cotas e sem nenhum invariante carrega, porque `all` sobre lista vazia dá verdadeiro. O critério não fala desse caso.

**C2** — `acrescentar_repasses` roda ao carregar, antes de `validar_pedidos`, e insere `repasse_de_<r>` e `recebimento_de_<r>`. O repasse tem âncora `de`, efeito `de -= quantidade` e um `Pedido` para o recebimento. O recebimento tem âncora `para` e efeito `para += quantidade`. Os autores são `sistema:cotas` e `fonte:<dona>`, e o propósito é `repassar_cota`. Tudo isso bate com o contrato. Se o domínio já declara um desses nomes, o carregamento falha.

**C3** — `cotas::nomes` começa pela própria entidade e marca a partição dela como usada. Depois aceita `<entidade>#j` só quando a partição ainda não foi usada. Com as partições esgotadas, aceita o próximo nome. O nome depende só de (entidade, N, partições), então é determinístico. O teste confere 4 nomes em 4 partições distintas, com o primeiro igual à entidade. Existe um limite de segurança (`j > 64·N`) que aceitaria nome em partição repetida mesmo havendo partição livre. Com CRC-32 isso não é alcançável na prática.

**C4** — Sem divisão, as outras cotas não têm valor, então `total` é a soma da entidade sozinha, ou `None` se a entidade também não tem valor. O resultado bate com `ler`, e o teste compara os dois diretamente.

**C5** — `dividir` calcula `parte = valor_da_entidade / N` e emite N-1 repasses de `parte` a partir da entidade. Cada repasse sai de uma cota e entra em outra, então depois do encaminhador a soma se conserva. O teste usa 10.003.

**C6** — Partindo de uma entidade não dividida, a entidade fica com `parte + (v mod N)` e as outras cotas com `parte`. A diferença é no máximo N-1, e o teste confere ≤ 3. `dividir` só considera o saldo da entidade. Chamado sobre cotas que já têm saldos desiguais, não iguala nada. O critério não diz de que estado `dividir` parte.

**C7** — O repasse debita a origem ao ser aceito. O recebimento só credita depois, quando o encaminhador processa o pedido. Nesse intervalo o total lido é menor que o de antes. O teste mede o total entre `dividir` e o encaminhador: 10.003 − 3·2.500.

**C8** — Sem chave, `escrever` começa na cota 0. Se ela aceita, só ela é escrita. O teste confere que só `saldos[0]` mudou.

**C9** — Uma recusa cuja `regra` está entre os invariantes da relação leva à próxima cota, em ordem circular. O teste esvazia a cota 0 e confirma que a venda é aceita por outra cota.

**C10** — Quando todas as cotas recusam por invariante, `escrever` devolve a última recusa, cuja regra é `estoque_nunca_negativo`. Nenhuma cota foi alterada, porque todas recusaram. O teste confere a regra, os saldos inalterados e que nenhum saldo ficou negativo. Recusas por outro motivo voltam na hora, como o contrato pede.

**C11** — O repasse é ancorado em `de` e tem efeito `-=`, então o invariante `>= 0` da relação é checado na partição da origem. Recusado ali, o pedido de recebimento não é emitido. O teste tenta repassar `saldo + 1`, roda o encaminhador e confere que os saldos ficaram iguais.

**C12** — `repor` acha a cota mais cheia para cada cota abaixo de `minimo` e repassa `min(minimo − s_i, (s_cheia − s_i)/2)`. Repasse e recebimento conservam o total. O teste esvazia a cota 1, chama `repor(1000)`, roda o encaminhador e confere que a cota 1 tem 1.000, que a mais cheia perdeu 1.000 e que o total não mudou. Quando a cota mais cheia não tem folga (por exemplo, todas com o mesmo saldo abaixo de `minimo`), não há repasse. A doc do código declara essa limitação: a doadora não fica abaixo da receptora.

**C13** — `juntar` repassa à entidade o saldo positivo de cada outra cota. Depois do encaminhador, o teste obtém `[10003, 0, 0, 0]`. Os saldos são lidos no momento da chamada, então um recebimento ainda em trânsito chegaria depois do `juntar`. O teste chama `juntar` com tudo já encaminhado.

**C14** — O teste existe: 4.000 débitos em `escrever_lote` sobre as 4 cotas, verificando `sincronizacoes()` com delta 1 por partição. Só que a propriedade é de `Ecossistema::escrever_lote` e de `Particao::sincronizacoes`, e nenhum dos dois aparece no diff. O diff só garante que as 4 cotas caem em 4 partições (C3). Sem ler esse código nem rodar o teste, não dá para confirmar o critério.

**C15** — Antes de tentar, `escrever` procura a chave em cada cota com `Particao::decisao_lembrada`, um método novo em particao.rs que não guarda estado novo. Se acha uma decisão `Aceita`, devolve essa decisão sem escrever. O teste chama `escrever` duas vezes com a chave `venda-1`, confere que as duas decisões são iguais e que o total caiu só 1.

## Execução como prova (ROTEIRO, decisão 5)

C14 provado por execução: `c14_lote_distribuido_sincroniza_uma_vez_por_particao` mede `sincronizacoes()` de cada uma das 4 partições antes e depois de um `escrever_lote` de 4.000 débitos, e o aumento é 1 em cada uma. `cargo test --test cotas`: `test result: ok. 15 passed; 0 failed`. Suíte inteira do núcleo verde; `uv run pytest -q`: 72 passed.

As ressalvas de C6, C12 e C13 descrevem o comportamento declarado e não mudam o resultado. `dividir` reparte o saldo da entidade. `repor` não tira de uma cota sem folga. `juntar` move os saldos lidos na hora, e um recebimento ainda em trânsito chega depois a uma cota. Quem opera chama `juntar` de novo, já que a soma nunca se perde.
