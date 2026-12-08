# Veredito — 49-grupos-primeiro-e-filtro-por-dado

Base: diff `61d387c..262a2d2`, limitado a `.`.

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
- **C11** — não atendido

## Porquê

- **C1** — `nucleo/src/consulta.rs` exige `chave(d).as_ref() == Some(v)` para cada par de `onde`, com
  `chave = entrada.dados.get(d).and_then(Valor::chave)`. Se falta o dado, `chave` dá `None` e o acontecimento não passa.
  O teste `spec49_c1_onde_so_os_que_tem_o_valor` verifica os dois casos.
- **C2** — `exceto` usa `chave(d).is_some_and(|c| &c != v)`, então o dado tem de existir e ter outro valor. Coberto por
  `spec49_c2_exceto_so_os_que_tem_outro_valor`.
- **C3** — O `continue` do filtro vem antes de `vistos += 1` e de `agrupar`, e por isso o acontecimento barrado não é
  listado nem contado. `spec49_c3_c4_...` confirma que `deputado:b` não aparece nos grupos nem nas entidades.
- **C4** — `fechar` atribui `resultado.atravessados = vistos`, e `vistos` conta todos os acontecimentos que passaram,
  não só a página. O teste usa página de 1 e espera `atravessados == 2`.
- **C5** — `resultado_json` monta o objeto começando por `grupos`. As listas e `frescor` só são inseridas depois.
  `spec49_c5_a_c8_...` confere que `grupos` é a primeira chave e que vem antes de `entidades` e `detalhe` quando há
  `listar`. Essa ordem só se mantém se `serde_json` preservar a ordem de inserção. O diff não altera essa configuração,
  e o teste falharia se ela faltasse.
- **C6** — `listas = travessia.agrupar.is_none() || p.listar`. Com `listas` falso, `entidades`, `acontecimentos`,
  `acontecimentos_cortados` e `detalhe` não são inseridos. O teste da porta confirma que as três chaves faltam.
- **C7** — Com `listar: true`, as mesmas quatro chaves que vêm sem agrupamento são inseridas a partir de `Resultado`, sem
  alteração. O teste confere que `acontecimentos` traz os 2 esperados.
- **C8** — `onde` e `exceto` são desserializados como `BTreeMap<String, String>`. O teste envia `{"v": 3}` em `exceto` e
  `["v"]` em `onde` e espera 400 nos dois casos.
- **C9** — `test_spec49_c9_votos_sim_pelo_filtro_por_dado`, em `tests/test_camara.py`, conta no recorte os votos
  `Sim` de `VOTACAO` e compara com `atravessados` para a consulta pedida (`tipos`, `onde`, `agrupar_por`).
- **C10** — O schema de `atravessar` em `exemplos/camara/ferramentas.py` ganhou `onde`, `exceto` (pares dado e valor,
  convertidos no mapa da porta) e `listar`. O texto de sistema em `agente.py` diz "Agrupando, as listas de entidades e
  acontecimentos só vêm com `listar`." Coberto por `test_spec49_c10_onde_exceto_e_listar`.
- **C11** — O diff não traz `docs/medicoes/2026-12-08-agente-4.md` nem outro arquivo de medição com a rodada
  `2026-12-08-4`.

## Execução como prova (ROTEIRO, decisão 5)

- `cargo test -p nucleo --test travessia_seletiva`: 14 passaram; `cargo test -p porta --test busca`: 9 passaram,
  inclusive `spec49_c5_a_c8_grupos_primeiro_listar_e_filtro_por_dado`, que confere `grupos` como primeira chave do JSON
  recebido. A ordem é preservada porque o `serde_json` do workspace tem `preserve_order` (em `nucleo/Cargo.toml`,
  unificado para a porta). Suíte Python: 114 passaram.
- A suíte Rust inteira passou, com uma exceção: `leitores_acordados::c2_atraso_dos_avisos_zera_em_menos_de_20_ms`
  falhou em 2 de 5 execuções. No código de antes da spec 44 (`a6da27f`, num worktree à parte), o mesmo teste também
  falha 2 vezes em 6. É instabilidade de tempo anterior a estas specs, e não defeito delas.
- C11, rodado depois do commit: `avaliar.py --rodada 2026-12-08-5 --anterior 2026-12-08-4` escreveu
  `docs/medicoes/2026-12-08-agente-4.md`. Resultado: 25/25 nas duas bases; no ecossistema, 2,2 chamadas por pergunta e
  US$ 0,54.
