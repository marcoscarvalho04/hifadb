# Veredito — 07-nucleo-em-rust

Base: `docs/specs/07-nucleo-em-rust.md` e `git diff ca70bc3..6a3a5e2 -- .`. Nada foi executado (nem `cargo test` nem `pytest`); o veredito vem da leitura do diff.

- **C1** — não verificável
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido

## Por quê

**C1.** A estrutura está no diff. `nucleo/build.rs` lista os `.json` de `conformidade/cenarios/` e gera um `#[test]` por arquivo (`c_<nome>`), que `nucleo/tests/conformidade.rs` inclui com `include!(concat!(env!("OUT_DIR"), "/casos.rs"))`. Cada cenário vira, portanto, um caso próprio. A outra metade do critério, "todos passam", depende do resultado da execução. Ela também depende de cenários que não estão no diff: só `07-prazos.json` é novo, e os demais já existiam e não foram lidos. Sem rodar `cargo test`, não dá para afirmar que todos passam.

**C2.** `raiz()`, no executor, e a raiz usada em `build.rs` apontam para `CARGO_MANIFEST_DIR/../conformidade`. Domínios (`raiz().join("dominios")`) e cenários (`raiz().join("cenarios")`) são lidos de lá. O diff não traz nenhum arquivo de domínio ou de cenário dentro de `nucleo/`. A única cópia feita é a de `conformidade/registros/<x>/dados` para um diretório temporário, durante o teste de C4. São registros, não domínios nem cenários, e a cópia fica fora de `nucleo/`.

**C3.** Em `Executor::executar`, quando uma expectativa diverge, o teste falha com `panic!("{} passo {indice} ({operacao}): esperado {esperado}, obtido {obtido}", self.nome)`. A mensagem traz o nome do arquivo do cenário, o índice do passo, o esperado e o obtido. O teste `divergencia_nomeia_cenario_passo_esperado_e_obtido` roda a fixture `tests/fixtures/cenario-divergente.json` e confere as quatro partes da mensagem.

**C4.** `conformidade/registros/02-compromisso` e `05-valores` contêm registros gravados pela referência em Python (`tests/gerar_registros.py`) e um `esperado.json` com as leituras da própria referência. `build.rs` gera um teste por diretório. Esse teste chama `ler_registro_de_referencia`, que abre o `Ecossistema` Rust sobre os dados e compara `ler` com cada valor esperado. Segui à mão as entradas versionadas e os valores batem:
- 02: `limite_disponivel` 320000, `limite_comprometido` 0, `limite_utilizado` 180000, as duas reservas em 0 e `pedido_vigente` false.
- 05: texto, booleano, registro aninhado, referência e instante.

A desserialização de `Entrada` aceita a forma gravada: `chave: null` e efeitos como array de três elementos. Pelo `.gitignore`, os `.jsonl` de `conformidade/registros/` ficam versionados.

**C5.** No Python, `Ecossistema.processar_prazos` agora abre todas as partições de cada fonte antes de processar, com `self.particao(fonte, indice)` para cada índice. No Rust, `Ecossistema::abrir` já abre todas as partições.

O cenário `conformidade/cenarios/07-prazos.json` cria uma reserva de prazo 10 em `cartao:4411` (banco p1). Depois reinicia, avança o relógio e chama `processar_prazos` sem nenhuma leitura entre o reinício e essa chamada. Ele espera `aceitas: 1` e, em seguida, `limite_disponivel` de volta a 500000. O cenário distingue as implementações: na versão anterior do Python, a partição ainda não aberta ficaria de fora e haveria 0 aceitas. A mesma pasta de cenários alimenta as duas suítes, então isso vale "nas duas implementações". O pytest já itera `conformidade/cenarios/`, pelo critério C2 da spec 06.

**C6.** Nas duas implementações, `processar_prazos` lê o relógio uma vez e passa o mesmo `agora` a todas as partições:
- Python: `agora = self._relogio()`, depois `particao.processar_prazos(agora)`.
- Rust: `let agora = (self.relogio)()`, depois `particao.processar_prazos(..., agora, ...)`.

O cenário 07 tem 3 partições. Ele espera a expiração no instante 105: leitura do "agora" em 104 e escrita aceita em 105. Se o relógio fosse lido uma vez por partição, a expiração cairia em 106, então o passo distingue os dois comportamentos.

Ressalva de leitura: a expiração aceita lê o relógio de novo, para o instante da entrada. Então, quando há expiração, uma chamada lê o relógio mais de uma vez no total. O critério foi julgado como "uma leitura de 'agora' por chamada, independente do número de partições". Essa é a redação do LEIAME atualizado e da spec 06, que continua exigindo uma leitura por escrita aceita. Numa leitura literal de "uma única vez", o caso com expiração aceita não cumpre.

## Decisão humana (2026-12-06)

C1 fechado: a execução de `cargo test` é aceita como prova de "todos passam". Saída real na homologação: 28 testes, 28 passam.
