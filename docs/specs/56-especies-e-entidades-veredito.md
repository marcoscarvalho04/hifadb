# Veredito — 56-especies-e-entidades

Base: a spec e `git diff 6c4c647..HEAD -- .`, só lidos. Os testes não foram rodados.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — não verificável
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido

## Porquê

**C1.** `nucleo/src/dominio.rs` lê `especies` (`BTreeMap<String, Especie>`, com `significado` e `rotulo` opcional). Depois de
carregar as relações, procura uma espécie cujo `rotulo` não está em `dominio.relacoes` e devolve
`Err("espécie {especie}: rótulo de relação desconhecida {rotulo}")`. O erro nomeia a relação. Coberto por
`c1_rotulo_de_relacao_desconhecida_recusa_o_dominio`, que confere que o erro contém `cor_do_pedido`.

**C2.** `GET /especies` (`porta/src/lib.rs`) devolve `{"especies": [...]}` e cada item tem `especie`, `entidades`, `significado`
e `rotulo`. `especie_de` usa `rsplit_once(':')`, que tira o último segmento. A contagem vem de `Vizinhanca::especies`,
que percorre `por_entidade`. Coberto por `c2_...`: 7 pedidos e 1 pessoa, com o significado e o rótulo declarados.

**C3.** A lista de nomes junta as chaves da contagem com as espécies declaradas. Quando uma espécie não está declarada,
`declarada` é `None` e `significado` e `rotulo` saem `null`. Coberto por `c3_...`, com `exame` no propósito `medico`.

**C4.** `alcancaveis` conta só as ligações cuja sensibilidade está em `propositos[proposito]`. Sem o propósito no domínio,
conta 0. `especies` conta só as entidades com pelo menos uma ligação alcançável, e `entidades` filtra `n > 0`. Coberto
por `c4_...`: `exame` some ou fica com 0 em `atendimento`, a lista vem vazia e a entidade aparece em `medico`.

**C5.** `GET /entidades` devolve `{"entidades": [{"entidade", "ligacoes", "rotulo"}], "proximo"}`. A lista é ordenada por
identificador (`todas.sort()` sobre `(id, n)`, e os ids são únicos), e `ligacoes` é a contagem de `alcancaveis`. Coberto por
`c5_...`: a ordem, 1 ligação por pedido e 7 para a pessoa.

**C6.** `numero(pedido, "maximo", 50)?.clamp(1, 500)`: 50 por omissão e teto de 500. O filtro `e > depois` é estrito. Quando há
mais itens que `maximo`, `proximo` é o último da página; quando não há, é `None`. Assim a lista continua sem repetir nem
pular, e a última página traz `null`. `c6_...` pagina de 3 em 3 e confere a sequência exata das sete. O teto de 500 só se
vê no código: o teste pede `maximo=100000` com apenas 7 entidades, e isso não distingue 500 de nenhum teto.

**C7.** A parte "com valor" está atendida. `rotulo_de` lê no decisor por `Ordem::Ler` a relação declarada e devolve `null`
quando a partição é de outro nó. `c7_...` confere `{"t":"texto","v":"aberto"}` num pedido e `null` para a pessoa, que não
tem rótulo declarado. A parte "sem valor, `rotulo` é nulo" não dá para verificar. O retorno é
`serde_json::to_value(valor)`, e o tipo que `Ordem::Ler` devolve não está no diff. Nenhum teste lê o rótulo de uma
entidade que tem rótulo declarado mas não tem valor. Uma observação: a função foi inserida entre o comentário
`/// A partição dona do estado...` e `particao_da_leitura`, e o comentário passou a ficar sobre `rotulo_de`.

**C8.** As duas rotas chamam `quem.concedido(&proposito)?` antes de ler. Coberto por `c8_...`: o `t-leitor` sem `medico`
recebe 403 nas duas.

**C9.** As duas rotas estão na lista `rotas` de `responder`, e por isso passam pela autenticação comum. Coberto por
`c9_...`: sem token, 401 nas duas.

**C10.** Uma espécie sem entidades dá página vazia e `proximo` `None`. Coberto por `c10_...`, que confere o corpo exato
`{"entidades": [], "proximo": null}`.

**C11.** `exemplos/camara/dominio.json` declara as oito espécies, todas com `significado`. Têm rótulo `deputado` (`nome`),
`votacao` (`descricao_da_votacao`), `proposicao` (`sigla`), `fornecedor:pj` (`nome_do_fornecedor`) e `fornecedor:pf` e
`fornecedor:sem_documento` (`nome_da_pessoa_fornecedora`). `partido` e `bancada` ficaram sem rótulo, e o significado das
duas diz que o identificador já é a sigla. Pelo diff não dá para confirmar que o domínio não tem uma relação de nome
para essas duas. Os rótulos usados são relações existentes, porque C1 recusaria o domínio se não fossem. Coberto por
`test_spec56_c11_camara_declara_as_especies`, que confere o conjunto, os significados e cinco rótulos, e lê
`"Ricardo Salles"` como rótulo de um deputado pela porta.

## Execução como prova (ROTEIRO, decisão 5)

- **Suítes**, no commit `0f7308f`: Rust 480 passaram e 0 falharam, com clippy `-D warnings` limpo. Python: 133
  passaram.
- **Ressalvas deste veredito, tratadas depois dele:**
  - **C6:** o teto de 500 ganhou teste próprio, `c6_maximo_acima_de_500_vale_500`. São 501 pedidos, e `maximo=100000`
    devolve 500 deles, com `proximo` igual ao último da página. Sem `maximo`, vêm 50.
  - **C7:** o lado "sem valor" ganhou `c7_rotulo_declarado_sem_valor_e_nulo`. Um pedido só indicado (`pedido_indicado`,
    sem situação) vem com `rotulo` nulo, embora a espécie `pedido` declare `situacao_do_pedido` como rótulo.
  - **O comentário fora do lugar:** voltou para cima de `particao_da_leitura`.
  - `porta/tests/especies.rs` agora tem 12 testes, e os 12 passam.
- **C11, `partido` e `bancada`:** nenhum efeito do `exemplos/camara/dominio.json` cai nos papéis `partido` ou `bancada`.
  Então não há relação que dê nome a essas entidades, e o identificador (a sigla) é o nome delas.
- **Na base real da Câmara**, com `GET /especies?proposito=consultar` e o token `t-agente-camara`:
  - bancada 23, deputado 581, fornecedor:pf 211, fornecedor:pj 22.162, fornecedor:sem_documento 0,
    participante:sistema 1, partido 20, proposicao 6.672, votacao 448;
  - `GET /entidades?especie=fornecedor:pf` devolve o rótulo como referência ao cofre
    (`cofre:fornecedor:pf:<32 hex>/1`), e nunca o nome.
