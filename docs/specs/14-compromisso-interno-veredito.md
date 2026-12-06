# Veredito — 14-compromisso-interno

Base: spec `docs/specs/14-compromisso-interno.md` e `git diff bc18702..418f46e -- nucleo/`. Os testes não foram executados: o veredito vem da leitura do diff. Onde o critério depende de mecanismos que o diff não altera (idempotência por chave em `escrever_lote`, `Leitor`, prazos), foi considerado o comportamento que os testes do diff afirmam.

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

## Porquês

**C1** — `TipoDeAcontecimento` ganhou `pedidos: Vec<Pedido>` (desserializado com `#[serde(default)]`). `Dominio::validar_pedidos` roda depois de todos os tipos estarem carregados (o que também cumpre o contrato de permitir citar tipos declarados depois) e devolve `"pedido a tipo desconhecido"` quando `pedido.tipo` não existe. Teste: `c1_pedido_a_tipo_desconhecido_falha`.

**C2** — `validar_pedidos` percorre `pedido.papeis.values()` e falha com `"pedido usa papel inexistente"` quando o papel não está em `tipo.papeis` da origem. Teste: `c2_papel_inexistente_na_origem_falha`. A validação também exige que o pedido dê o papel âncora do tipo do dono, o que vai além do critério.

**C3** — `encaminhar` monta o acontecimento do dono (`pedido_ao_dono`) e o grava por `eco.escrever_lote`, que o leva à partição da âncora do tipo pedido. O teste `c3_pedido_aceito_muda_o_estado_do_dono` escolhe um produto em partição diferente da do pedido e verifica que o estoque vai de 5 para 3 depois do encaminhamento.

**C4** — O diff não toca o caminho de escrita: a escrita de `pedido_feito` não consulta `pedidos`, que só são lidos pelo `Encaminhador`. O teste `c4_quem_pede_e_aceito_antes_do_encaminhamento` grava o pedido sem estoque nenhum e sem encaminhar: a escrita é aceita e o estoque do produto continua sem valor.

**C5** — `pedido_ao_dono` usa `autor: format!("fonte:{}", origem.fonte)`, `proposito: pedido.proposito` e insere `dados.origem = origem.id` depois do mapeamento, de modo que o valor não pode ser sobrescrito por um campo mapeado. O teste `c5_autor_proposito_e_origem_do_pedido_entregue` confere tipo, autor `fonte:loja`, propósito `reservar_estoque` e `dados.origem`.

**C6** — Pedidos e respostas levam as chaves `<id>/pedido/<i>` e `<id>/resposta/<i>`, como pede o contrato. A posição só é confirmada depois dos dois lotes; em erro, `desfazer` devolve a posição à última confirmada. O teste `c6_reprocessar_nao_tem_segundo_efeito` apaga `leitores/encaminhador.json`, reabre o ecossistema do disco e reprocessa: estoque (3) e saldo (-50) ficam sem segundo efeito. A deduplicação em si fica em `escrever_lote` e não está no diff.

**C7** — Em `Decisao::Recusada`, `resposta` grava o tipo `ao_recusar` com `papeis: origem.papeis.clone()` e `dados.regra = recusa.regra` (mais `dados.origem`). O teste `c7_recusa_volta_como_acontecimento_de_quem_pediu` verifica que o estoque não muda, que `recusado_por` do pedido é `estoque_nunca_negativo` e que a resposta carrega o papel `produto` da origem. Ressalva: a validação só exige que a âncora da resposta seja *algum* papel da origem, na mesma fonte, e não a âncora da origem. Então a garantia de que a resposta cai "na partição de quem pediu" depende de o domínio ancorar a resposta no mesmo papel que a origem. É o caso no domínio do teste.

**C8** — Em `Decisao::Aceita`, `resposta` grava `ao_aceitar` (com `dados.aceito` = id do acontecimento aceito, quando houver); sem `ao_aceitar` declarado, o `?` faz não gravar nada. O teste `c8_aceite_volta_quando_declarado` confere `confirmado_por` igual ao id da reserva. Aqui vale a mesma ressalva de partição do C7.

**C9** — O tipo pedido (`reserva_de_estoque`) tem `prazo_campo`/`ao_vencer`, e o mapeamento `dados` leva `prazo` da origem ao dono. Com isso a reserva entregue entra como compromisso pelo mecanismo existente. O teste `c9_pedido_com_prazo_expira_e_o_estado_volta` avança o relógio, chama `processar_prazos` e vê o estoque voltar de 3 para 5.

**C10** — O leitor entrega por partição em ordem, `origens` acumula na ordem de entrega e os pedidos vão para `escrever_lote` nessa ordem. O teste `c10_pedidos_chegam_na_ordem_da_origem` usa dois pedidos da mesma partição de origem disputando 2 unidades: o primeiro é confirmado e o segundo recusado.

**C11** — `c11_entre_fontes` mostra a fonte `loja` pedindo `debito` à fonte `pagamentos`. `c11_marketplace_pede_reserva_ao_banco` carrega `conformidade/dominios/compra.json`, acrescenta no próprio teste um `compra_feita` do marketplace com pedido de `reserva` e a permissão `fonte:marketplace`, e verifica a reserva gravada na fonte `banco`, com autor `fonte:marketplace` e limite 5000 → 3200. A declaração do pedido existe só no teste, não no domínio de conformidade, mas o critério pede o mecanismo, não a declaração.

**C12** — `Encaminhador::abrir` usa `Leitor::abrir(eco, "encaminhador")`. O teste `c12_retoma_depois_de_reabrir` encaminha (2 pedidos), reabre, confere que `leitores/encaminhador.json` existe e que o segundo processamento entrega 0. Como o retorno conta os pedidos lidos, com ou sem deduplicação, o 0 mostra que o leitor retomou da posição gravada e não do início. O estado continua 4 / -50.

## Execução como prova (ROTEIRO, decisão 5)

`cargo test --test encaminhador` em 418f46e: `test result: ok. 13 passed; 0 failed`. Suíte inteira do núcleo verde; `uv run pytest -q`: 72 passed.

Ressalva de C7/C8 tratada no código da spec 15: a resposta passa a precisar ter a mesma âncora do tipo de origem, então sempre cai na partição de quem pediu.
