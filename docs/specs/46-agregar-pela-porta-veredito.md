# Veredito — 46-agregar-pela-porta

Base: spec `docs/specs/46-agregar-pela-porta.md` e o diff `2f7dded..f446826`. Nada além disso foi lido nem executado.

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

- **C1** — `Leitores::abrir` faz `Colunar::abrir(&malha)`, e a volta dos leitores chama
  `self.colunar.processar_pendentes(&self.malha, 10_000)`. Como `Colunar::abrir`, `atraso` e `processar_pendentes`
  agora aceitam `impl Vista`, a colunar anda sobre a `Malha`. `porta/tests/agregar.rs::c1_c2_as_duas_particoes_e_o_atraso`
  usa uma fonte `banco` com 2 partições e escreve 20 clientes. Confere por `indice_da_particao` que eles caem nas duas
  partições e exige `total.entidades == 20` em `/agregar`.
- **C2** — `/saude` agora escreve `saude["atraso"]["colunar"]` a partir de `Atrasos.colunar`, que vem de
  `self.colunar.atraso(&self.malha)`. O `em_dia` do teste espera até 10 s depois das escritas e exige
  `atraso.colunar == 0`.
- **C3** — `Colunar::por_entidade` junta as linhas da relação por entidade: `contagem` soma 1 por linha, e `ultimo` e
  `instante` vêm da linha de maior instante (`>=`). A rota devolve `entidade`, `ultimo`, `contagem` e `instante` de cada
  uma. `spec46_c3_ultimo_contagem_e_instante_por_entidade` confere o último 30 BRL e a contagem 2 de ANA.
- **C4** — `total_de_entidades` e `soma` por unidade (somente quantias) saem da lista já filtrada e antes do
  `truncate(maximo)`. A resposta os traz em `total: {entidades, soma}`. `spec46_c4_...` pede `maximo=1` e recebe 3
  entidades e soma 75.
- **C5** — `Ordem::Valor` ordena por `Reverse(quantia)`. Um valor que não é quantia vale `i64::MIN` e vai para o fim.
  `spec46_c5_ordem_pelo_valor` confere a ordem ANA(30), CIA(25), BIA(20).
- **C6** — `Ordem::Contagem` usa `sort_by_key(Reverse(contagem))`, que é estável. A lista chega já em ordem de entidade,
  porque sai de um `BTreeMap`, então os empates ficam por entidade. Sem `ordem`, ou com `ordem=entidade`, a lista não é
  reordenada. O teste `spec46_c6` não separa essa regra da ordem por entidade: ANA tem contagem 2 e é também a primeira
  pela entidade. Mesmo assim, o código atende.
- **C7** — O filtro compara `v.ultimo.chave()` com o `valor` pedido. `Valor::chave` devolve texto e referência como
  estão. `spec46_c7_filtro_pelo_ultimo_valor` mostra que só entra quem tem o último valor igual ao pedido: CIA mudou de
  ANA para BIA e entra no filtro BIA, mas não no filtro ANA.
- **C8** — Há filtro por `entidades` no núcleo, e a porta aceita `entidades=a,b` separadas por vírgula.
  `spec46_c8_so_as_entidades_pedidas` recebe BIA e CIA, com soma 45.
- **C9** — `maximo` vem de `numero(pedido, "maximo", 50usize)`, e `cortado = lista.len() > maximo` é calculado antes do
  truncamento. `c9_maximo_e_cortado` confere 2 entidades com `cortado` verdadeiro e, sem `maximo`, 5 entidades com
  `cortado` falso.
- **C10** — `por_entidade` lê por `self.linhas(relacao, proposito, ...)`, que recebe o propósito. Então a contagem, o
  último e o total vêm só das linhas que o propósito alcança. `spec46_c10_...` mostra a relação `gasto_medico` vazia,
  com soma vazia e total 0, sob `analise`, e presente sob `medico`.
- **C11** — `por_entidade` pula as entidades `anonimo:`. `spec46_c11_esquecido_nao_aparece` processa o esquecimento e
  recebe só ANA.
- **C12** — Uma relação cujo `colunar()` é falso recebe 400, com uma mensagem que nomeia `quente_pontual` e
  `historico_analitico`. `c12_relacao_fora_da_colunar` confere os dois nomes.
- **C13** — A rota chama `quem.concedido(proposito)?` antes de qualquer leitura. `c13_sem_token_ou_sem_proposito`
  exige 401 sem token e 403 com o propósito `outro`, que não foi concedido ao token.
- **C14** — A parte de dados está no diff: `dominio.json` põe `partido` com `historico_analitico` e
  `total_de_despesas` com `quente_pontual`. Já a afirmação sobre o nó carregado com o recorte depende de
  `test_spec46_c14_partido_na_colunar_e_salles_trocou`. Esse teste compara com a constante `SALLES`, que não está no
  diff, então não dá para confirmar que ela é `deputado:220633`. O resultado também depende dos dados do recorte, e o
  teste não foi executado. O diff sozinho não confirma a contagem 2 nem o último `partido:NOVO` para `deputado:220633`.
- **C15** — `Ecossistema.definicoes` ganha `agregar`, e o `_executar` o despacha para `GET /agregar`.
  `BASES["ecossistema"]` diz: "Para rankings e totais sobre muitas entidades (...), use `agregar`."
  `test_spec46_c15_...` confere as duas coisas.

Nota: o veredito vem da leitura do código e dos testes do diff. Nenhum teste foi executado.

## Execução como prova (ROTEIRO, decisão 5)

- `cargo test -p nucleo --test colunar`: 27 passaram (8 da spec 46); `cargo test -p porta --test agregar`: 4
  passaram. Suíte Rust inteira verde, com `cargo clippy -D warnings`; suíte Python: 106 passaram.
- C14, rodado: `tests/test_camara.py::test_spec46_c14_partido_na_colunar_e_salles_trocou` passou, com
  `SALLES = "deputado:220633"`: no nó carregado com o recorte, `deputado:220633` vem com contagem 2 e último
  `partido:NOVO`. Na carga completa (420.579 acontecimentos, nó release reaberto com o domínio novo), a busca e a
  colunar alcançaram o fluxo (atraso 0), `/agregar?relacao=partido&ordem=contagem` lista primeiro os deputados com
  contagem 2, e `/agregar?relacao=total_de_despesas&ordem=valor&maximo=1` devolve `deputado:73486` (o gabarito de p15)
  em 0,2 s.
- Depois deste veredito (C6): o teste `spec46_c6_ordem_pela_contagem_empate_pela_entidade` agora tem a ordem por
  contagem diferente da ordem por entidade (CIA com 3 afirmações vem antes de ANA), e um empate (ANA e BIA com 2)
  resolvido pela entidade.
