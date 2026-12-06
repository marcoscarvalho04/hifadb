# Veredito — 15-acordos-entre-fontes

Base: spec `docs/specs/15-acordos-entre-fontes.md` e `git diff 9466acb..5b13c72 -- nucleo/`. Julgado pela leitura do diff; os testes não foram executados.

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

**C1** — `Dominio::validar_acordos` (dominio.rs) devolve `Err("acordo …: passo … de tipo desconhecido …")` quando `passo.tipo` não está em `self.tipos`; é chamada em `de_json` logo após `validar_pedidos`. Também rejeita `objeto` ausente nos papéis do tipo, `desfeito_por` e compensação de tipo desconhecido, e compensação que cita passo inexistente. O campo `acordos` é lido com `#[serde(default)]`. Teste `c1_passo_de_tipo_desconhecido_falha`.

**C2** — `Cartorio::testemunhar` lê a chave com `ler_chave` (`compra:1/reserva` → `acordo:compra:1`, modelo `compra`, passo `reserva`) e só testemunha se existe passo com esse nome **e** `p.tipo == entrada.tipo`. `acordo_ou_novo` cria o acordo em `em_andamento`; com 1 de 3 passos a situação fica `em_andamento`, gravada por `gravar` como `testemunho`. Teste `c2_…` confere `ler` e o passo registrado.

**C3** — Em `testemunhar_passo`, `a.passos.len() == total && all(aceito)` → `confirmado`. `gravar` escreve um `testemunho` cujo efeito `Atribuir` em `situacao_do_acordo` (acrescentado por `acrescentar_cartorio`) torna a situação legível por `ler(<acordo>, "situacao_do_acordo")`. Teste `c3_…`.

**C4** — `Cartorio::testemunhar_recusa` valida a chave e o passo, insere o passo com `aceito: false`, chama `desfazer` (→ `desfeito`) e `gravar`. Teste `c4_…` usa uma reserva acima do limite, recusada pelo banco.

**C5** — `lembrar_objeto` indexa a entidade do papel `objeto` de cada passo testemunhado; `testemunhar_desfazimento` procura cada entidade dos papéis da entrada nesse índice e desfaz o acordo se o tipo da entrada está em `desfeito_por` daquele passo. Só casa pela mesma entidade do passo. Teste `c5_…` usa a expiração da reserva.

**C6** — Em `testemunhar_passo`, se a situação já é `desfeito` (ou `divergente`), o novo passo aceito leva a `divergente`; `desfazer` não rebaixa `divergente`. Teste `c6_…`: reserva expirada → `desfeito`, depois `pedido_criado` aceito → `divergente`.

**C7** — O cartório só escreve em `gravar`: (a) `testemunho`, tipo da fonte `cartorio`, autor `sistema:cartorio`, cuja permissão só aceita esse autor; (b) as compensações de `compensacoes_de`, com autor `fonte:cartorio`, enviadas por `eco.escrever_lote`, isto é, pela mesma via de decisão que aplica as regras do tipo do dono. Nenhum outro caminho escreve. O leitor ignora as entradas da fonte `cartorio`. Teste `c7_…` confere que toda entrada com autor do cartório é de uma dessas duas formas.

**C8** — `gravar` só emite `testemunho` quando `acordo.gravada != situacao`; `gravada` e `gravacoes` são persistidos em `acordos.json`. Reprocessar um passo com o mesmo `entrada.id` retorna cedo, e um desfazimento repetido mantém `desfeito`. A chave `…/situacao/<gravacoes>` ainda torna idempotente uma regravação após queda entre escrever e salvar o estado. Teste `c8_…` apaga a posição do leitor, reabre, relê tudo e confere que o número de `testemunho` não muda.

**C9** — `em_andamento_ha_mais_de(ms)` filtra `situacao == em_andamento && ultimo_instante - inicio > ms`. `ultimo_instante` é o maior instante visto e `inicio` é o instante da entrada que criou o acordo. Como cada lote é ordenado por instante antes do testemunho, esse é o primeiro passo. Teste `c9_…` (limites de 1000 e 10000 ms). Ressalva factual: `inicio` não é recalculado como o mínimo de `passos[*].instante`. Se um passo mais antigo chegar num lote posterior ao de um passo mais novo, `inicio` fica com o mais novo. Pelo diff não dá para saber se `Leitor::entregar` permite isso com `maximo` pequeno, e o teste não cobre o caso.

**C10** — Quando `situacao == desfeito && !compensado`, `gravar` monta os acontecimentos de `ao_desfazer`. Cada papel é resolvido por `<passo>.<papel>` a partir dos papéis do passo aceito, com chave `<acordo>/compensacao/<i>`, e o lote é escrito. No teste, `cancelamento` com `pedido ← pedido.pedido` leva `pedido_vigente` a `false`; `por_que` devolve `cancelamento` com autor `fonte:cartorio` (`c10_…`).

**C11** — O estado (acordos, passos, `gravada`, `ultimo_instante`) é gravado por `gravar_atomicamente` em `<dir>/cartorio/acordos.json` **antes** de `leitor.confirmar()`. `Cartorio::abrir` relê esse estado e reconstrói o índice `objetos`. O leitor `cartorio` retoma da posição confirmada. Teste `c11_…`: após reabrir, os 2 passos continuam conhecidos, `processar` lê `pendentes + 1` (não o registro inteiro) e a situação vira `confirmado`.

**C12** — A compensação vai por `escrever_lote` e é decidida pelas regras do tipo `cancelamento` do dono. Sem `fonte:cartorio` entre os autores, ela é recusada. Os `testemunho` são escritos num lote anterior e separado, então a situação gravada (`desfeito`) não depende da decisão do dono. Teste `c12_…`: `pedido_vigente` continua `true` e a situação continua `desfeito`. O teste só fecha se uma recusa em `escrever_lote` não virar `Err`, porque `processar` faz `unwrap`. Isso não aparece no diff; a avaliação supõe que o teste passa.

## Execução como prova (ROTEIRO, decisão 5)

Ressalva de C9 corrigida depois do veredito: o início do acordo é o menor instante entre os passos testemunhados, com o teste `c9_inicio_e_o_do_passo_mais_antigo_mesmo_lido_depois` (o pedido é lido num lote anterior ao da reserva, que é mais antiga).

Ressalva de C12: `escrever_lote` devolve a recusa do dono como `Decisao::Recusada`, não como erro; `c12_compensacao_nao_permitida_e_recusada_pelo_dono` passa.

`cargo test --test cartorio`: `test result: ok. 13 passed; 0 failed`. Suíte inteira do núcleo verde; `uv run pytest -q`: 72 passed.
