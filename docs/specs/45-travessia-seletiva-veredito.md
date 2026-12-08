# Veredito — 45-travessia-seletiva

Base: diff `e02f692..01b45cb`. Fontes lidas: só a spec e esse diff. Os testes não foram executados.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — não atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — não verificável
- **C14** — atendido

## Por quê

**C1.** Com `tipos` não vazio, `ligacoes_de` consulta a vizinhança uma vez por tipo, com `Filtro { tipo: Some(t) }`. Os
acontecimentos de outros tipos nunca entram no laço, e por isso suas entidades não são alcançadas.
`c1_so_os_tipos_pedidos` verifica que `proposicao:9`, ligada só por `objeto`, não aparece.

**C2.** `citam_com` é montado a partir de `vizinhanca.ligacoes_de(com, &filtro)`. Toda ligação cujo acontecimento não
está nesse conjunto é pulada antes de `eco.entrada`. `c2_so_os_que_tambem_citam` verifica que, de `votacao:1` com
`deputado:b`, volta só o voto de b.

**C3.** O teste de sensibilidade (`permitidas`) vem antes do filtro `com`, da contagem `vistos` e de `agrupar`. Um
acontecimento fora do propósito não é listado nem agrupado. `c3_fora_do_proposito_nem_lista_nem_conta` cobre o caso
com `tipos` e `com` que casam: com `consultar` volta vazio, e com `medico` vem um grupo.

**C4.** Um acontecimento só entra na página quando `vistos > pular`. `fechar` define `proximo = pular + acontecimentos`
apenas quando `vistos` passa do fim da página, e deixa `None` quando a página é a última. O teste `c4_c5` verifica os
dois casos (`Some(3)`, depois `None`).

**C5.** A ordem dos atravessados é a mesma em toda chamada, e a página é a fatia `(pular, pular + acontecimentos]`. O
detalhe é empilhado junto com o id. O teste `c4_c5` compara a concatenação das duas páginas (ids e detalhe) com a lista
inteira.

**C6.** `Chave::Papel(p)` usa `entrada.ligacoes().remove(p)`, que cobre o papel do acontecimento e a referência nos
dados. `c6_agrupa_pela_entidade_no_papel` dá `deputado:a` com 2 e `deputado:b` com 1, a partir de `fornecedor:x`.

**C7.** `Chave::Dado(d)` usa `chave_do_valor`: texto e referência ficam como estão, booleano e instante viram texto, e
quantia vira `"{q} {u}"`. `c7_agrupa_pelo_valor_do_dado` dá `Sim` com 2 e `Não` com 1.

**C8.** Quando `somar` está presente e o dado é `Valor::Quantia`, o valor é somado em `soma[u]`, separado por unidade.
`c8_c9` verifica `fornecedor:y` com 300 BRL e `fornecedor:x` com 150 BRL.

**C9.** A spec diz que, com `somar`, os grupos vêm da maior soma para a menor, e que o empate se resolve pela chave. Em
`ordenar`, com `somar`, a comparação é `maior(b).cmp(&maior(a))`, depois `b.contagem.cmp(&a.contagem)` e só então a
chave. Assim, dois grupos com a mesma soma e contagens diferentes saem pela contagem, não pela chave. Os testes não
cobrem esse caso: `c8_c9` tem somas distintas, e `c9_empate_pela_chave` não usa `somar`. Sem `somar`, a ordem segue a
spec.

**C10.** `agrupar` roda para cada atravessado logo depois de `vistos += 1`, antes do teste da página.
`c10_grupos_contam_alem_da_pagina` usa uma página de 1 e obtém todos os grupos (`Sim` 2, `Não` 1).

**C11.** `maximo_de_grupos` igual a 0 vale 100. `ordenar` corta a lista com `truncate(maximo)` e marca
`grupos_cortados = len > maximo`. `c11_maximo_de_grupos` verifica que o valor é verdadeiro com 2 grupos de 3 e falso
com 3.

**C12.** `PedidoDeTravessia` aceita `tipos`, `com`, `pular`, `agrupar_por`, `somar` e `maximo_de_grupos`, e esses
campos chegam à `Travessia`. `agrupamento` devolve 400 com a mensagem `agrupar_por tem a forma papel:<papel> ou
dado:<dado>` quando o prefixo não é `papel:` nem `dado:`. A resposta traz `proximo`, `grupos` e `grupos_cortados`.
`spec45_c12_travessia_seletiva_pela_porta` cobre o caso aceito e o 400.

**C13.** O teste `test_spec45_c13_voto_de_um_deputado_e_contagem_por_voto` tem a forma do critério: um único detalhe,
do tipo `voto_registrado` e com o deputado `SALLES`, e a soma das contagens igual ao número de votos na carga. Duas
coisas, porém, não aparecem no diff. A primeira são os valores de `VOTACAO` e `SALLES`, e por isso não dá para
confirmar que são `votacao:2432975-44` e `deputado:220633`. A segunda é o resultado da execução. Sem rodar o teste,
também não dá para saber se o orçamento padrão de `entidades` interrompe a travessia antes de contar todos os votos.

**C14.** O `input_schema` de `atravessar` em `ferramentas.py` inclui `tipos`, `com`, `pular`, `agrupar_por` e `somar`,
e esses campos são repassados ao pedido. O texto de sistema em `agente.py` diz: "em vez de trazer tudo, filtre a
travessia por `tipos` e por `com`, conte e some com `agrupar_por` e `somar`". `test_spec45_c14` verifica as duas
coisas.

## Execução como prova (ROTEIRO, decisão 5)

- `cargo test -p nucleo --test travessia_seletiva`: 11 passaram; `cargo test -p porta --test busca` (C12 pela porta): 6
  passaram. Suíte Rust inteira verde, com `cargo clippy -D warnings`.
- C13, rodado: `uv run --group agente pytest tests/test_camara.py` passou, inclusive
  `test_spec45_c13_voto_de_um_deputado_e_contagem_por_voto`, com `VOTACAO = "votacao:2432975-44"` e
  `SALLES = "deputado:220633"` (constantes do arquivo). A travessia de 1 salto da votação, com o orçamento padrão de
  10.000 entidades, contou todos os votos da votação no recorte (mais de 100).
- Depois deste veredito (C9): com `somar`, o empate de soma desempata pela chave, sem passar pela contagem. O teste
  `c9_com_somar_empate_pela_chave` monta um empate em que a contagem daria a ordem inversa; ele falha sem a correção e
  passa com ela.
