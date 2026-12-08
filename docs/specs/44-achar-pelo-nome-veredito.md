# Veredito — 44-achar-pelo-nome

Base: a spec e o diff `a6da27f..dcb45ef` (limitado a `.`). Nada além disso foi lido nem executado.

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
- **C12** — não verificável
- **C13** — atendido
- **C14** — atendido (com ressalva)

## Por quê

**C1** — `palavras()` em `nucleo/src/busca.rs` passa para minúsculas, tira o acento por tabela e separa em letras e
dígitos. `buscar` cruza os conjuntos de `por_palavra` de todas as palavras pedidas, então só sai quem tem todas.
`nucleo/tests/busca.rs::c1_...` confere `acacio FAVACHO` → `cliente:ana`, que `acácio` acha os dois e que
`acacio souza` não acha nada.

**C2** — `aplicar` chama `tirar(&chave)` antes de indexar o valor novo de `(entidade, relação)`, e isso remove as
palavras antigas de `por_palavra`. `c2_valor_antigo_deixa_de_achar` confere: `Tuca` some e `Nina` acha.

**C3** — Cada `Vigente` guarda a sensibilidade do acontecimento que gravou o valor. `buscar` descarta o vigente
cuja sensibilidade não está entre as que o propósito alcança, e um propósito desconhecido não alcança nada
(`is_some_and`). `c3_...` confere `asma` vazio para `consultar` e um achado para `medico`.

**C4** — `indexadas` só leva relações com `!r.pessoal` e tipo `Texto`, e efeitos de outras relações não entram.
`c4_relacao_pessoal_nao_entra` confere que nem o conteúdo nem o nome do titular acham.

**C5** — `processar` grava as linhas em `busca/valores.jsonl`, chama `sync_data` e só depois `leitor.confirmar()`.
`abrir` relê o arquivo e aplica as linhas na ordem. `c5_...` reabre depois de `m.reiniciar()`, confere
`atraso == 0` (o fluxo não foi lido de novo), que `lima` acha e que `souza`, o valor substituído, não acha.

**C6** — A chave do `BTreeMap` é `(!igual, nº de palavras, entidade, relação)`: primeiro o valor igual, depois o de
menos palavras, depois por entidade. "Igual" compara as palavras normalizadas, não o texto bruto, de modo que
`mnr servicos` é igual a `MNR Serviços`. `c6_...` confere a ordem `b, a, d, c`.

**C7** — `GET /buscar` em `porta/src/lib.rs` monta `{"achados": [...], "cortado": ...}`, com `maximo` padrão
`50usize`. `Achado` serializa `entidade`, `relacao` e `valor`. `cortado` é `achados.len() > maximo`, calculado sobre
todos os que casam antes do corte, como pede o contrato. `porta/tests/busca.rs::c7_...` confere o JSON exato,
`maximo=2` com `cortado: true` e 3 achados com `cortado: false`.

**C8** — `relacao` vai até `buscar`, que pula as chaves de outra relação. `c8_...` confere que só o `apelido` sai.

**C9** — A rota entrou na lista de leituras de `responder` e chama `quem.concedido(proposito)` antes de buscar.
`c9_...` confere 401 sem token e 403 com um propósito não concedido.

**C10** — `Leitura::Atrasos` passou a devolver também `busca.atraso`, `/saude` expõe `atraso.busca`, e o laço dos
leitores chama `busca.processar_pendentes` a cada volta. `c10_...` escreve 50 valores, espera `atraso.busca`
chegar a 0 e acha `cliente:49`.

**C11** — `atravessar` em `nucleo/src/consulta.rs` marca `origem_sem_ligacoes` quando nenhuma ligação da origem tem
sensibilidade que o propósito alcança. O campo vai no JSON da travessia (`resultado_json`).
`nucleo/tests/consulta.rs::spec44_c11_...` confere que uma origem citada dá `false`, que uma inexistente dá `true`, e
o caso de sensibilidade: a mesma origem dá `true` para `atendimento` e `false` para `medico`.
`porta/tests/busca.rs::c11_...` confere `false` e `true` pela porta.

**C12** — `tests/test_camara.py::test_spec44_c12_...` afirma exatamente o critério: `Acácio Favacho` →
`deputado:204379` em primeiro, e `REQ 3015/2024` com `relacao=sigla` → `proposicao:2452555` em primeiro. Se ele
passa depende de duas coisas fora do diff: o conteúdo do recorte em `tests/dados/camara/` e se o token
`t-agente-camara` tem o propósito `consultar`. O teste não foi executado.

**C13** — `Ecossistema.definicoes` ganha `buscar`, e `_executar` chama `GET /buscar` com `texto`, `proposito` e, se
vierem, `relacao` e `maximo`. O texto de sistema (`agente.BASES["ecossistema"]`) diz: "Para achar uma entidade de
que você só sabe o nome, use `buscar`". `tests/test_agente_camara.py` confere a lista de ferramentas, um achado
por `Ricardo Salles` e a frase no texto de sistema.

**C14** — Ao ler um `titular_esquecido`, o índice grava uma linha com `valor: None`, e `aplicar` tira todas as
`(titular, *)` vigentes, inclusive na releitura do arquivo. `c14_...` confere que `souza` acha só `cliente:bia` e
que `aninha` não acha nada.

Ressalva: o efeito depende da ordem de leitura. Valores do titular lidos depois do esquecimento voltam ao índice,
porque `aplicar` não guarda que o titular foi esquecido. O esquecimento vem da partição `cofre`, e os valores vêm
de outra. O contrato só garante ordem dentro de uma mesma `(entidade, relação)`, e não entre o esquecimento e os
valores. O teste passa num cenário de passada única em que `banco` é lido antes de `cofre`. Um valor gravado antes
do esquecimento mas lido depois dele — por exemplo, com mais de 10 000 entradas pendentes por partição na porta,
ou com outra ordem entre partições — não está coberto e não foi verificado.

## Execução como prova (ROTEIRO, decisão 5)

- `cargo test -p nucleo --test busca`: 7 passaram; `cargo test -p porta --test busca`: 5 passaram;
  `nucleo/tests/consulta.rs` (C11 no núcleo) passou. Suíte Rust inteira verde, com `cargo clippy -D warnings`.
- C12, rodado: `uv run --group agente pytest tests/test_camara.py` (15 passaram, inclusive
  `test_spec44_c12_acha_deputado_e_proposicao_pelo_nome`) sobe um nó real com `exemplos/camara/no.json`, em que o token
  `t-agente-camara` tem o propósito `consultar`, carrega o recorte e acha `deputado:204379` e `proposicao:2452555` em
  primeiro.
- Depois deste veredito (C14): a busca guarda os titulares esquecidos, também no disco, e um valor do titular lido
  depois do esquecimento não entra mais. O teste `c14_titular_esquecido_some_da_busca` escreve um valor novo do titular
  depois do esquecimento, processa de novo, reabre, e não o acha.
