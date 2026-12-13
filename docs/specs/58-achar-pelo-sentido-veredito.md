# Veredito — 58-achar-pelo-sentido

Base: `docs/specs/58-achar-pelo-sentido.md` e o diff `592c264..HEAD` (só leitura do código; nenhum teste foi rodado).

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
- **C14** — atendido
- **C15** — não verificável

## Por quê

**C1.** Em `porta/src/lib.rs`, `semelhantes` começa com `let Some((vetores, servidor)) = &contexto.vetores else`, que
devolve `(404, "os vetores não estão configurados neste nó")`. `Configuracao.vetores` é `Option<String>` com
`#[serde(default)]`. O teste `c1_sem_vetores_e_404` confere o 404 e que o erro fala de "vetores".

**C2.** A rota devolve `{"semelhantes": [...]}` com `entidade`, `relacao`, `valor`, `semelhanca` e `rotulo`.
`Vetores::semelhantes` ordena com `b.semelhanca.total_cmp(&a.semelhanca)` e, no empate, pela entidade. O teste
`c2_em_ordem_de_semelhanca_com_os_campos` confere os campos e a ordem decrescente.

**C3.** `semelhantes` junta os resultados num `HashMap` por entidade e só troca a entrada quando acha uma semelhança
maior. O teste `c3_uma_vez_por_entidade_pelo_valor_mais_semelhante` confere que a entidade aparece uma vez só, pela
relação mais próxima (`observacao_do_pedido`).

**C4.** O filtro `especie.is_some_and(|e| especie_de(entidade) != e)` deixa de fora as outras espécies. O teste
`c4_especie_restringe` confere que só vem a pessoa, com `rotulo` nulo porque a espécie não declara rótulo.

**C5.** `numero(pedido, "maximo", 10usize)?.clamp(1, 50)`, e depois `saida.truncate(maximo)`. O teste
`c5_maximo_padrao_e_teto` confere 10 sem o parâmetro, 3 com `maximo=3` e 50 com `maximo=1000`.

**C6.** Cada valor guarda a `sensibilidade` do acontecimento que o escreveu (`entrada.sensibilidade` em `preparar`), e
`semelhantes` pula o valor quando `alcancadas` (os propósitos do domínio) não contém essa sensibilidade. O teste
`c6_o_que_o_proposito_nao_alcanca_nao_aparece` mostra que a nota `saude` fica fora de `atendimento` e aparece em
`medico`.

**C7.** O propósito passa por `quem.concedido(&proposito)?` antes de qualquer outra coisa. O 401 vem da autenticação
comum a todas as rotas, e `/semelhantes` está na lista de rotas. O teste `c7_sem_token_401_e_proposito_nao_concedido_403`
confere os dois códigos.

**C8.** `indexadas` só aceita relações com `!r.pessoal` e do tipo texto, e `preparar` só põe na fila valores de
relações indexadas. Ao servidor só vão os `lote.textos` e o texto da consulta. O teste
`c8_conteudo_pessoal_nunca_vai_ao_servidor` confere, pelo servidor falso, que não chegam nem a referência do cofre nem
o documento.

**C9.** `titular_esquecido` grava uma linha com `valor: None`. Ao aplicá-la, `esquecer` tira os valores vigentes da
entidade e a põe em `esquecidos`, e os valores que chegam depois para ela são ignorados (`aplicar` e `textos_novos`).
A linha fica no disco, então reabrir a porta refaz o esquecimento. O teste `c9_titular_esquecido_some` confere que a
consulta volta vazia.

**C10.** `vigentes` é indexado por `(entidade, relacao)`, e o valor novo toma o lugar do antigo. O teste
`c10_valor_novo_substitui_o_antigo` confere que o valor antigo não aparece mais.

**C11.** `por_texto` reaproveita os vetores, e `textos_novos` deixa de fora os textos já conhecidos e os repetidos
dentro da mesma entrega. Ao abrir, `vetores.jsonl` é relido e `por_texto` volta a ser montado. O teste
`c11_texto_vetorizado_nao_volta_ao_servidor` confere que "aberto" foi uma vez só ao servidor e que nada voltou depois
de `reabrir`. Fica de fora uma exceção que o critério não cita: `esquecer` apaga de `por_texto` os textos que só o
titular esquecido tinha, e um texto igual escrito depois por outra entidade vai ao servidor de novo.

**C12.** Se vetorizar falha, `volta` chama `desfazer` e tenta de novo em `ESPERA_DEPOIS_DE_FALHA`, sem confirmar a
posição. A consulta vetoriza na thread da conexão, e a falha vira 503. As escritas não dependem dessa thread. O teste
`c12_servidor_fora_do_ar` confere que a escrita é aceita, que a consulta dá 503 com atraso maior que 0 e que, com o
servidor de volta, o índice alcança o fluxo e acha o pedido.

**C13.** `/saude` preenche `saude["atraso"]["vetores"]` com `PedidoDeVetores::Atraso` quando o nó tem vetores. O
teste `c13_saude_traz_o_atraso_dos_vetores` confere o campo, e o `em_dia` de todos os testes espera que ele chegue a 0.

**C14.** `vetores/servir.py` define `HF_HUB_OFFLINE` e `TRANSFORMERS_OFFLINE` antes de importar o `transformers`, toma o
`[CLS]` (`last_hidden_state[:, 0]`), normaliza com `normalize(dim=-1)` e responde `POST /vetores` com `modelo`,
`dimensao` e `vetores`. A dimensão é a mesma para todos (`hidden_size`). O grupo `vetores` está no `pyproject.toml`.
`tests/test_vetores.py` cobre a norma 1, a mesma dimensão e o modo offline. Esse teste precisa do modelo no cache e não
foi rodado aqui: o veredito vem da leitura do código.

**C15.** O diff só traz `"vetores": "127.0.0.1:7410"` em `exemplos/camara/no.json`. Não há registro de uma execução no
nó da Câmara com o `BAAI/bge-m3`, nem de uma resposta a `reforma tributária` com `especie=proposicao`. Sem rodar a
consulta, o diff não mostra se a proposição do IBS fica entre as 5 primeiras.

## Execução como prova (ROTEIRO, decisão 5)

- **C1 a C13:** `cargo test -p porta --test semelhantes` deu 14 de 14. Um teste a mais, do C10, veio de um defeito que
  a consulta real mostrou: ementas vazias apareciam nos resultados, e um valor que passava a branco deixava o antigo
  vigente. Agora:
  - texto em branco não ganha vetor;
  - o valor antigo da relação sai do índice;
  - um vetor de texto em branco gravado antes é ignorado ao reabrir.
- **C14:** `uv run --group agente --group vetores pytest tests/test_vetores.py` deu 5 de 5 com o `BAAI/bge-m3` real lido
  do cache local. Os vetores têm norma 1 e dimensão 1024; o mesmo texto dá o mesmo vetor; "reforma tributária" fica
  mais perto da ementa do IBS do que da de pesca; um pedido malformado leva 400; um acima de 1024 textos, 413.
- **C15 — não atendido na execução.** O índice da Câmara foi construído com a porta no ar: 30.729 textos distintos,
  `atraso.vetores` chegou a 0, e `/saude` respondeu em 0,3 s a 1,5 s durante a construção. Com "reforma tributária" e
  `especie=proposicao`, as 5 primeiras são emendas à regulamentação da reforma (PLP 68/2024) e um requerimento sobre a
  PEC 31/2007. Nenhuma ementa que cite o Imposto sobre Bens e Serviços aparece entre as 5, nem entre as 50 primeiras.
  As paráfrases acham o alvo no topo: "armazenar gás carbônico no subsolo" traz a emenda de captura de carbono ao PL
  528/2020, e "multas de pedágio sem cancela" traz a emenda ao PL 7452/2010 em segundo. Saídas em
  `docs/medicoes/2026-12-13-sentido.md`. O critério não foi mudado: fica para o humano decidir.
- **A ressalva do C11** (texto de titular esquecido que volta ao servidor se outra entidade o escrever depois) é o
  comportamento pretendido: o índice não guarda vetor de texto que só um titular esquecido tinha.
- **Núcleo sem dependência nova:** a regra da spec do cofre (o núcleo tem só `crc32fast`, `serde` e `serde_json`)
  reprovou o `base64` da primeira versão. A codificação passou a ser feita no módulo, e um teste a confere contra o
  base64 padrão.
