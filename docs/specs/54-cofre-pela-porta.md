# 54-cofre-pela-porta

## Intenção
Quem precisa de um dado pessoal consegue lê-lo pela porta, desde que tenha o propósito com que o dado foi guardado. Cada
leitura fica registrada como acontecimento: o próprio banco responde quem viu o dado de quem, quando e por quê.

## Depende de
53-titulares-opacos

## Critérios
- [ ] **C1** `[porta, seguranca]` — `POST /cofre` com `{"titular", "finalidade", "texto", "proposito"}`, com o
  propósito igual à finalidade e concedido, responde 200 com `{"referencia": "cofre:<titular>/<n>"}`.
- [ ] **C2** `[seguranca]` — `POST /cofre` com o propósito diferente da finalidade responde 403.
- [ ] **C3** `[seguranca]` — `POST /cofre` para uma entidade com prefixo de titular que o cofre não emitiu responde
  400, com a regra `titular_nao_emitido`.
- [ ] **C4** `[porta]` — `POST /cofre` com `"validade"` (instante) grava a chave com essa validade; vencida, a leitura
  responde como esquecida.
- [ ] **C5** `[porta, seguranca]` — `GET /cofre?referencia=…&proposito=…`, com o propósito igual à finalidade da
  referência e concedido, responde 200 com `{"texto"}`.
- [ ] **C6** `[seguranca]` — `GET /cofre` com um propósito concedido, mas diferente da finalidade da referência,
  responde 403.
- [ ] **C7** `[seguranca]` — `GET /cofre` com um propósito que o participante não tem responde 403.
- [ ] **C8** `[seguranca]` — `GET /cofre` de uma referência cuja finalidade foi esquecida responde 410 com
  `{"esquecido": true}`.
- [ ] **C9** `[porta]` — `GET /cofre` de uma referência que não existe responde 404.
- [ ] **C10** `[seguranca]` — Toda leitura respondida com 200 grava um acontecimento `conteudo_lido`, de autor
  `sistema:cofre`, com os papéis `titular` e `leitor` e os dados `referencia` e `proposito`.
- [ ] **C11** `[seguranca]` — O `conteudo_lido` não contém o texto lido.
- [ ] **C12** `[seguranca, persistencia]` — Depois de `POST /cofre`, nenhum arquivo sob o diretório do ecossistema
  contém os bytes do texto às claras.
- [ ] **C13** `[seguranca]` — `GET /cofre` sem token responde 401.

## Contrato técnico
- **A finalidade de uma referência é a da linha do cofre.** `Cofre::finalidade_de(referencia)` a devolve sem decifrar.
  A porta compara com o propósito antes de chamar `Cofre::ler`.
- **O leitor é a entidade `participante:<nome do participante>`.** `conteudo_lido` é um tipo interno da fonte `cofre`,
  acrescentado ao domínio como `titular_esquecido`.
- **A leitura só responde depois de o `conteudo_lido` ser aceito.** Se a escrita do registro falha, a leitura falha
  com 500 e não entrega o texto: não existe leitura sem rastro.
- **O titular de um conteúdo sem prefixo de titular** segue a regra de nome do cofre (`titular_valido`: minúsculas,
  dígitos, `:`, `_` e `-`). Um nome fora dela responde 400 e nomeia a regra.

## Fora de escopo
- Registrar as leituras recusadas (403): o registro cobre o que foi visto, não o que foi tentado.
- Abrir o conteúdo no visualizador (`ver.html`): fica para a spec do visualizador, que consome esta rota.
- Indexar conteúdo do cofre no `/buscar`: o nome de um titular continua sem ser encontrado pela busca, por desenho.

## Plano
1. `cofre/src/lib.rs`: `Cofre::finalidade_de`. Teste em `cofre/tests/cofre.rs`.
2. `nucleo/src/dominio.rs`: o tipo interno `conteudo_lido`, presente quando há `titulares` ou relação `pessoal`.
3. `porta/src/lib.rs`: as rotas `POST /cofre` e `GET /cofre` (C1 a C9, C13), com a gravação de `conteudo_lido` antes de
   responder (C10, C11). Testes em `porta/tests/`, com a busca dos bytes sob o diretório (C12).

## Perguntas em aberto
