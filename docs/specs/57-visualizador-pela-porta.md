# 57-visualizador-pela-porta

## Intenção
O visualizador passa a ser servido pela própria porta, em `GET /ver`, e o Explorador ganha a pasta **Entidades**: as
espécies com quantas há de cada uma e, ao abrir uma espécie, as entidades com o rótulo de cada uma, página por página.
Ninguém precisa saber um identificador para começar a consultar.

## Depende de
56-especies-e-entidades

## Critérios
- [ ] **C1** `[porta]` — `GET /ver` responde 200, `text/html`, com o conteúdo de `porta/src/ver.html`, sem pedir
  token.
- [ ] **C2** `[seguranca]` — A página servida não carrega nada de fora: nenhum `<script src`, `<link href`, `@import`,
  `url(http` nem `fetch` a endereço absoluto escrito no código.
- [ ] **C3** `[seguranca]` — A página não guarda o token fora da memória da aba: nenhum `localStorage`,
  `sessionStorage`, `document.cookie` nem `indexedDB` no código.
- [ ] **C4** `[experiencia]` — Conectado, o Explorador mostra a pasta **Entidades** com uma linha por espécie de
  `GET /especies`, com a contagem ao lado.
- [ ] **C5** `[experiencia]` — Abrir uma espécie mostra as entidades de `GET /entidades`, cada uma com o rótulo
  quando ele existe e com o identificador quando não.
- [ ] **C6** `[experiencia]` — Com `proximo` não nulo, a lista termina numa linha **mais…** que traz a página
  seguinte e a acrescenta à lista.
- [ ] **C7** `[experiencia]` — Clicar numa entidade da lista abre a ficha dela.
- [ ] **C8** `[seguranca]` — Um rótulo que é referência ao cofre aparece como conteúdo protegido, e nunca como o texto
  da referência no lugar do nome.
- [ ] **C9** `[experiencia]` — Trocar o propósito na barra recarrega as espécies com o novo propósito.
- [ ] **C10** `[experiencia]` — No modo demonstração, `/especies` e `/entidades` respondem no formato da porta, e a
  pasta Entidades funciona igual.

## Contrato técnico
- **A página entra no binário com `include_str!`** e é servida como está. A rota não lê arquivo do disco.
- **C4 a C10 são de comportamento no navegador**, e a prova é a execução: a página aberta num navegador sem janela,
  contra a porta da Câmara e contra a demonstração, com a árvore lida do DOM.
- **A conexão real usa a mesma origem**: com o endereço vazio, os pedidos vão para caminhos relativos, e a porta não
  precisa de CORS.

## Fora de escopo
- Abrir o conteúdo do cofre pela página: a página só mostra a referência. Ler com `GET /cofre` fica para quando houver
  um participante de leitura com finalidade, e a decisão é humana.
- Descobrir quais propósitos o token tem: a porta não diz isso, e dizer seria uma rota nova.
- Fechar o portão de design do impeccable: segue aberto, com as diferenças do protótipo para o comp à espera do humano.

## Plano
1. `porta/src/lib.rs`: a rota `GET /ver`, sem autenticação (C1). Teste em `porta/tests/ver.rs`, com as buscas de C2 e
   C3 no texto servido.
2. `porta/src/ver.html`: a pasta Entidades, as páginas, a troca de propósito e as rotas da demonstração (C4 a C10).
3. Execução: a página contra a porta da Câmara e contra a demonstração, num navegador sem janela.

## Perguntas em aberto
