# Veredito — 13-consulta-com-orcamento

Base: spec `docs/specs/13-consulta-com-orcamento.md` e diff `f88014c..b139e3f`. Julgamento por leitura do código e dos testes do diff. Os testes não foram executados.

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

## Por quê

**C1.** `atravessar` só expande `for salto in 1..=orcamento.saltos`, então com `saltos = 1` não existe um segundo salto. `c1_um_salto_nao_alcanca_o_segundo` confere que `loja:Fones` (1 salto) está no resultado e `pessoa:Joao` (2 saltos) não está.

**C2.** `Resultado::entidades` é um `BTreeMap<String, u32>` que guarda cada entidade com o salto em que entrou (`insert(vizinha, salto)`). `c2_dois_saltos_com_o_numero_do_salto` confere `loja:Fones -> 1` e `pessoa:Joao -> 2`.

**C3.** Quando uma entidade nova chegaria com `entidades.len() >= orcamento.entidades`, a função devolve `interrompida = Some(Interrupcao::Entidades)`. `ultimo_salto_completo` só avança no fim de cada salto, então guarda o último salto completo. `c3_orcamento_de_entidades` (limite 3) confere o motivo, as 3 entidades e `ultimo_salto_completo == 0`.

**C4.** `inicio.elapsed() >= orcamento.tempo` sempre é verdade com `Duration::ZERO`, e a função devolve `Interrupcao::Tempo`. `c4_orcamento_de_tempo` confere isso. Ressalva: o tempo só é conferido dentro do laço das ligações. Com tempo zero, uma travessia que não tem ligação para examinar (origem sem ligações, ou `saltos = 0`) volta com `interrompida = None`. O caso testado, com Maria tendo ligações, cumpre o critério.

**C5.** O filtro `permitidas.is_some_and(|p| p.contains(&ligacao.sensibilidade))` roda antes de `atravessados.insert`, de `eco.entrada` e de qualquer escrita no resultado. Uma ligação que não passa não deixa marca em entidades, acontecimentos nem detalhe. `c5_ligacao_fora_do_proposito_nao_aparece` confere que `clinica:Coracao` falta com `atendimento` e aparece com `medico`.

**C6.** O mesmo filtro, aplicado antes de ler a entrada, impede que as entidades do outro lado de uma ligação barrada entrem na fronteira. `c6_...` confere que `pessoa:Ana`, alcançável só pela `consulta_medica` (`saude`), não aparece com `atendimento` a 3 saltos e aparece com `medico`.

**C7.** Com um propósito não declarado, `propositos.get` devolve `None` e `is_some_and` dá falso para toda ligação. Só a origem, inserida no salto 0, fica no resultado. `c7_proposito_nao_declarado_so_a_origem` confere isso.

**C8.** `DominioDeclarado::propositos` é `HashMap<String, HashSet<String>>` com `#[serde(default)]`, copiado para `Dominio::propositos`. Um valor que não é lista de textos falha em `serde_json::from_str`, e `de_json` devolve `Err`. `c8_...` confere a leitura válida e a falha de `{"atendimento": "comum"}`.

**C9.** `Orcamento::default()` usa `Duration::from_millis(500)`, `saltos: 3` e `entidades: 10_000`. `c9_orcamento_padrao` confere os três valores.

**C10.** `Resultado::frescor` recebe `vizinhanca.frescor().clone()`. `c10_frescor_da_vizinhanca` confere que é igual ao da vizinhança e que a posição é 4.

**C11.** `resultado.detalhe.push(entrada)` só acontece com `pedido.detalhe`. `c11_...` confere que o detalhe fica vazio sem o pedido e que, com ele, os ids coincidem com `acontecimentos`. Observação: numa interrupção por entidades no meio de um acontecimento, ele já entrou em `acontecimentos`, mas a função retorna antes do `push`, então a entrada dele falta em `detalhe`.

**C12.** `desde` e `ate` da `Travessia` vão para o `Filtro` passado a `vizinhanca.ligacoes_de`, então só ligações dentro do período são atravessadas. A semântica do filtro vem da spec 12, fora deste diff. `c12_periodo` confere que, restrita ao instante 2, Maria não sai do lugar e que, com `desde = 1`, João é alcançado.

**C13.** Um acontecimento só entra em `acontecimentos` quando `len() < orcamento.acontecimentos`. Fora disso, `acontecimentos_cortados = true`. `c13_...` (limite 1, 2 saltos) confere o tamanho 1 e a marca. Observação: `detalhe` não segue esse limite e pode trazer mais entradas que `Orcamento::acontecimentos`. O critério fala da lista de acontecimentos, que cumpre.
