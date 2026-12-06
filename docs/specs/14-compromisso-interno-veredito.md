# 14-compromisso-interno — veredito

Base: `git diff bc18702..fa02aa3 -- .` e a spec. Os testes não foram executados; o veredito vem da leitura do código e dos testes do diff. Onde o critério depende de código anterior ao diff (`escrever_lote`, idempotência por `chave`, `processar_prazos`, `Leitor`), isso está dito.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — não verificável
- **C7** — atendido
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — não atendido
- **C12** — atendido

## Porquê

**C1** — `TipoDeclarado` ganhou `pedidos` (`#[serde(default)]`), repassado a `TipoDeAcontecimento.pedidos`. `validar_pedidos` roda depois de todos os tipos carregados (conforme o contrato) e devolve `"pedido a tipo desconhecido"`. O teste `c1_pedido_a_tipo_desconhecido_falha` troca o tipo para `nao_existe` e confere o erro.

**C2** — `validar_pedidos` confere cada valor de `pedido.papeis` contra `tipo.papeis` da origem e devolve `"pedido usa papel inexistente"`. O teste `c2_papel_inexistente_na_origem_falha` mapeia `produto` para `fantasma`; a checagem da âncora, que vem antes, continua satisfeita, então é a checagem de C2 que falha.

**C3** — `pedido_ao_dono` monta o acontecimento do dono e `encaminhar` o grava com `escrever_lote`. O teste `c3` usa produto e pedido em partições diferentes (`produto()` escolhe uma partição diferente da do pedido) e confere que o estoque cai de 5 para 3.

**C4** — `escrever` não chama o encaminhador: ele só lê o fluxo depois. O teste `c4` grava `pedido_feito` sem estoque, sem encaminhar. A escrita é aceita e o estoque do produto continua `None`.

**C5** — `autor_de` dá `fonte:<origem.fonte>`, `proposito` vem do pedido e `dados.origem` recebe `origem.id`. O teste `c5` confere tipo, autor `fonte:loja`, propósito `reservar_estoque` e `origem` igual ao id do último acontecimento da partição do pedido.

**C6** — Contra o segundo efeito, o diff conta com a chave `<id>/pedido/<i>` e com a idempotência de `escrever_lote`, que é anterior ao diff. O teste `c6` simula a perda da posição apagando `leitores/encaminhador.json` e reprocessando na mesma instância, sem reabrir o ecossistema. O critério é `[persistencia]` e fala de queda. O diff não mostra se as chaves de idempotência dos pedidos aceitos sobrevivem a reabrir, e nenhum teste reabre entre a gravação e o reprocessamento.

**C7** — Na recusa, `resposta` usa `ao_recusar`, `papeis: origem.papeis.clone()` e `dados.regra = recusa.regra`, gravados com `escrever_lote` na fonte de quem pediu. `validar_pedidos` exige que a resposta seja da fonte da origem e ancorada num papel dela. O teste `c7` confere que o estoque fica intacto, que `recusado_por = estoque_nunca_negativo` e que o papel `produto` da resposta é o da origem. Esse teste só passa se a escrita aceitar papéis que `pedido_sem_estoque` não declara, e isso depende de validação anterior ao diff.

**C8** — Num aceite, o tipo `ao_aceitar` é gravado, com `dados.aceito` levando o id aceito. O teste `c8` confere que `confirmado_por` do pedido é o id da reserva.

**C9** — `reserva_de_estoque` declara `prazo_campo`/`ao_vencer`, e o pedido mapeia `prazo` para lá. O teste `c9` avança o relógio 2000 ms, chama `processar_prazos` e confere que o estoque volta de 3 para 5. A expiração em si é a de prazos, anterior ao diff.

**C10** — `encaminhar` monta os pedidos na ordem em que o `Leitor` entrega as entradas de cada partição e os grava num único `escrever_lote`, nessa ordem. O teste `c10` põe dois pedidos na mesma partição de origem disputando 2 unidades. O primeiro (2 un) é confirmado e o segundo (1 un) recusado. Na ordem inversa o resultado seria o oposto, então o teste distingue as duas ordens.

**C11** — O critério nomeia "um pedido do marketplace é decidido pelo banco", e o Plano, item 3, diz usar "o da compra" para C11. O diff não altera nenhum domínio com as fontes marketplace e banco. O teste `c11_entre_fontes` usa um domínio inventado (`loja` → `pagamentos`). O mecanismo entre fontes aparece (o débito é gravado na fonte `pagamentos` e o saldo vai de 100 para 50), mas o caso que o critério nomeia não foi feito nem testado.

**C12** — `Encaminhador::abrir` usa `Leitor::abrir(eco, "encaminhador")`. O teste `c12` encaminha (2 pedidos), reabre o ecossistema, confere que `leitores/encaminhador.json` existe e encaminha de novo. Se o encaminhador recomeçasse do início, entregaria o `pedido_feito` outra vez e devolveria 2. Como devolve 0, retomou da posição gravada. Estoque e saldo não mudam.
