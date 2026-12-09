# Veredito — 52-significado-sem-manual

Base: `docs/specs/52-significado-sem-manual.md` e o diff `c9f6257..5dfe7b2`, limitado a `.`. Nenhum teste foi rodado.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — não verificável
- **C6** — atendido
- **C7** — não verificável
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — não atendido

## Por quê

**C1.** `nucleo/src/dominio.rs` acrescenta `significado`, `significado_dos_papeis` e `significado_dos_dados` a
`TipoDeclarado` (com `#[serde(default)]`) e a `TipoDeAcontecimento`, e os passa adiante na conversão.
`nucleo/tests/dominio_com_significado.rs::c1_o_dominio_guarda_os_tres_significados` confere os três valores no tipo
carregado.

**C2.** A conversão procura uma chave de `significado_dos_papeis` que não esteja em `papeis` e devolve
`Err("<tipo>: significado de papel que o tipo não tem: <papel>")`. O teste `c2_...` confere que o erro traz o nome
`fantasma`.

**C3.** Só quando `dados_permitidos` é `Some`, um campo de `significado_dos_dados` fora dele produz
`Err("...: significado de campo fora dos dados permitidos: <campo>")`. O teste `c3_...` confere que o erro nomeia
`segredo` e que o domínio é aceito quando o campo está na lista.

**C4.** `porta/src/lib.rs` acrescenta `/dominio` às rotas e `("GET", "/dominio")`, que devolve `dominio_json`. Para as
relações, vêm nome, significado, tipo e dona. Para os tipos, vêm nome, significado, fonte, papéis (papel e
significado), dados (`significado_dos_dados`), efeitos e `permissao.texto`. `porta/tests/dominio.rs::c4_...` confere
esses campos com o token `t-risco`.

**C5.** O braço `("GET", "/dominio")` não faz nenhuma verificação própria de token. A recusa com 401 depende de uma
autenticação comum que fica fora do diff, e o diff não a mostra. O teste `c5_sem_token_e_401` afirma o 401, mas não foi
rodado. Por isso o diff sozinho não prova este critério.

**C6.** Em `exemplos/camara/dominio.json` de `5dfe7b2`, conferido nos 10 tipos: todos têm `significado` não vazio, e as
chaves de `significado_dos_papeis` são exatamente as de `papeis`, todas com texto. `tests/test_camara.py::test_spec52_c6_...`
cobre o critério.

**C7.** Todo `campo` citado nos efeitos dos 10 tipos tem significado. `autoria` e `objeto_votado` não têm nenhum
significado de dado. Para saber quais campos a carga realmente grava em `dados`, é preciso olhar o código da carga, que
o diff não traz, ou rodar `test_spec52_c7_todo_dado_gravado_tem_significado`, o que não foi feito.

**C8.** No modo sem manual, `texto_de_sistema` devolve `COMO_RESPONDER + SEM_MANUAL[base]`, sem `DOMINIO` e sem
`BASES`. Os textos novos falam de "relações" e "tipos" apenas de forma genérica e não trazem nenhuma lista. O teste
`test_spec52_c8_...` cobre o critério.

**C9.** `Ecossistema(endereco, sem_manual=True)` põe a definição `dominio` à frente das outras, e `_executar("dominio")`
faz `GET /dominio`. O teste `test_spec52_c9_...` confere a ferramenta, a ausência dela no modo normal e a resposta com
`relacoes` e `tipos`.

**C10.** `Sqlite` não muda no diff. `SEM_MANUAL["sqlite"]` cita `esquema` e `consultar_sql`, e
`test_spec52_c10_...` confere que as definições são exatamente essas duas.

**C11.** `avaliar.py` ganha `--sem-manual`, que chega a `Ecossistema`, a `rodar` (e dali a `agente.responder`) e a
`relatorio`. O relatório ganha a linha "**Sem manual** (spec 52)…". O teste `test_spec52_c11_...` confere que a linha
aparece com a opção e some sem ela.

**C12.** O diff não traz `docs/medicoes/2026-12-09-sem-manual.md`, e o arquivo também não existe na árvore de `5dfe7b2`.

## Execução como prova (ROTEIRO, decisão 5)

- C5, rodado: `cargo test -p porta --test dominio` passou, inclusive `c5_sem_token_e_401`. A autenticação comum a
  todas as rotas recusa com 401 o pedido sem token.
- C7, rodado: `tests/test_camara.py::test_spec52_c7_todo_dado_gravado_tem_significado` passou. Ele percorre todo
  acontecimento da carga do recorte e confere que cada campo de `dados` tem significado.
- Suítes: Python, 122 passaram. Rust, 439 passaram, com clippy limpo; a spec 52 não toca o caminho da réplica.
  - Em 2 de 5 execuções da suíte inteira, um teste falhou. Numa delas foi
    `leitores_acordados::c3_fluxo_aplicado_na_replica_acorda_os_leitores_dela`, pela mediana acima de 20 ms; na
    outra, a saída não guardou qual foi.
  - Isolado, o c3 passou 20 de 20.
- C12, rodado: `avaliar.py --sem-manual --rodada 2026-12-09-sem-manual --anterior 2026-12-08-5b` escreveu
  `docs/medicoes/2026-12-09-sem-manual.md`. Resultado: ecossistema 25/25, SQLite 24/25.
