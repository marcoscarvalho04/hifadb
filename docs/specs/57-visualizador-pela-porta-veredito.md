# Veredito: 57-visualizador-pela-porta

Base: spec e diff `6c4c647..HEAD`. Nada foi executado: nem os testes, nem a página no navegador.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — não verificável
- **C5** — não verificável
- **C6** — não verificável
- **C7** — não verificável
- **C8** — não verificável
- **C9** — não verificável
- **C10** — não verificável

## Por quê

**C1.** Em `porta/src/lib.rs`, `PAGINA_DO_VISUALIZADOR = include_str!("ver.html")`. `atender_conexao` responde `GET /ver`
antes de `rotear`, o que deixa a rota fora da autenticação. `http::responder_pagina` envia status 200 com
`Content-Type: text/html; charset=utf-8`. O teste `porta/tests/ver.rs::c1_ver_serve_a_pagina_sem_token` pede a página
sem `Authorization`, confere o 200 e o `text/html`, e exige `corpo == include_str!("../src/ver.html")`. A rota não lê
o disco em tempo de execução.

**C2.** O teste `c2_nada_de_fora` procura no texto servido `<script src`, `<link ` (que inclui `<link href`),
`@import`, `url(http` e `fetch(` seguido de `"http`, `'http` ou `` `http ``. Uma busca no `ver.html` confirma que
nenhum deles aparece. O único `fetch` é `fetch(c.endereco + caminho, …)`, sem endereço absoluto no código. Os dois
`http://` que existem no arquivo são a base de `new URL(caminho, "http://demo")`, usada para interpretar o caminho na
demonstração, e o texto de um `placeholder`. Nenhum dos dois faz pedido. A CSP `default-src 'none'; connect-src 'self'`
de `responder_pagina` reforça o critério.

**C3.** O teste `c3_o_token_so_fica_na_memoria` procura `localStorage`, `sessionStorage`, `document.cookie` e
`indexedDB`, e a busca no arquivo também não acha nenhum. O token fica apenas em `estado.conexao.token`.

**C4 a C10.** O contrato técnico diz que o comportamento no navegador se prova pela execução: a página aberta num
navegador sem janela, contra a porta da Câmara e contra a demonstração, com a árvore lida do DOM. O diff não traz
teste, script nem registro dessa execução. O teste Python novo (`test_spec56_c11_…`) cobre só a rota `/entidades`,
não a página. Pela leitura, o código parece atender a cada critério, mas isso não substitui a prova que a spec exige:
- C4: `carregarEspecies` chama `GET /especies` ao conectar (linhas 1482 e 1498). `especiesHtml` desenha uma linha por
  espécie com a contagem em `aux`, dentro do nó "Entidades".
- C5: na primeira abertura de uma espécie, `alternarNo` chama `carregarEntidades`. `nomeNaLista` usa o rótulo quando
  ele existe e o identificador quando não existe.
- C6: quando `lista.proximo` não é nulo, aparece o nó "mais…" com a ação `mais-entidades`. A ação pede `depois=proximo`
  e acrescenta o resultado com `lista.itens.push(...)`.
- C7: cada entidade tem a ação `abrir-ficha`, que chama `abrirFicha(entidade)`.
- C8: quando o rótulo é texto que começa com `cofre:`, `nomeNaLista` mostra o identificador próprio da entidade com o
  ícone de cadeado e "protegido", e não mostra a referência.
- C9: um `change` em `#proposito` chama `carregarEspecies`, que limpa `estado.listas`.
- C10: a demonstração responde `GET /especies` e `GET /entidades` (`especies()` e `entidades(q)`) com os campos e a
  paginação por `depois`/`proximo` que a porta usa.

## Execução como prova (ROTEIRO, decisão 5)

- **A prova que o veredito não encontrou no diff** agora está no repositório:
  - o roteiro `porta/tests/navegador/provar57.mjs`, que abre `GET /ver` num Edge sem janela e lê a árvore pelo DOM;
  - a saída das duas rodadas, em `docs/medicoes/2026-12-10-visualizador-no-navegador.md`.
- **Contra a porta da Câmara** (`t-agente-camara`, `consultar`):
  - **C4:** nove espécies na pasta Entidades, com a contagem: deputado 581, fornecedor:pj 22.162 e as demais.
  - **C5:** abrir `deputado` traz 50 linhas, com o nome e o identificador ("Hildo do Candango 100689").
  - **C6:** **mais…** leva a lista a 100, sem repetir nenhuma.
  - **C7:** clicar abre a aba "deputado:100689 — Ficha".
  - **C8:** fornecedor:pf aparece como "030b7bc2… protegido", com cadeado, e nenhuma linha da árvore contém `cofre:`.
  - **C9:** trocar para `marketing` recarrega as espécies e mostra a recusa da porta; voltar a `consultar` as traz de
    novo.
- **C10, na demonstração** (`/ver?demo`, `atendimento`):
  - as espécies aparecem, e `pessoa` lista Beatriz, Carlos e Ana pelo apelido;
  - clicar numa delas abre a ficha.
- **Console:** só o 404 do `favicon.ico` e o 403 esperado do C9.
- **Suítes:** Rust 480 passaram e 0 falharam, com clippy limpo; Python 133 passaram. `porta/tests/ver.rs`: 3 de 3.
