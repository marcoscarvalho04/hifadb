# 55-camara-com-titulares

## Intenção
A base da Câmara para de usar o nome de uma pessoa física como identificador. O fornecedor pessoa física ganha um
identificador opaco emitido pelo cofre, e o nome dele fica no cofre, legível só com a finalidade de prestação de contas.

## Depende de
54-cofre-pela-porta

## Critérios
- [ ] **C1** `[dados]` — `exemplos/camara/dominio.json` declara `"titulares": ["fornecedor:pf",
  "fornecedor:sem_documento"]`.
- [ ] **C2** `[dados]` — O domínio da Câmara tem a relação `nome_da_pessoa_fornecedora`, marcada `pessoal`, com
  significado.
- [ ] **C3** `[dados, seguranca]` — Depois da carga, nenhuma entidade `fornecedor:pf:` ou `fornecedor:sem_documento:`
  do ecossistema tem letra maiúscula, espaço ou acento.
- [ ] **C4** `[dados, seguranca]` — Depois da carga, nenhum arquivo sob `dados/camara/eco` contém às claras o nome de
  um fornecedor pessoa física da planilha de despesas, conferido numa amostra de 50 nomes.
- [ ] **C5** `[dados]` — O fornecedor pessoa física é identificado pelo CPF, como chave entregue a `POST /titular`.
  Duas despesas com o mesmo CPF e grafias de nome diferentes caem na mesma entidade.
- [ ] **C6** `[dados]` — O fornecedor sem documento é identificado pelo nome normalizado, entregue como chave a
  `POST /titular`.
- [ ] **C7** `[dados]` — Para os 20 deputados de `docs/medicoes/2026-12-09-camara-antes-dos-titulares.md`,
  `total_de_despesas` por `GET /ler` é igual ao anotado ali.
- [ ] **C8** `[seguranca]` — Com `t-agente-camara`, `GET /cofre` de uma referência de `nome_da_pessoa_fornecedora`
  responde 403.
- [ ] **C9** `[seguranca]` — Com `t-carga-camara` e o propósito `prestacao_de_contas`, a mesma leitura devolve o nome.
- [ ] **C10** `[dados]` — `sqlite.py` monta a base SQLite com os mesmos identificadores opacos e sem o nome do
  fornecedor pessoa física.
- [ ] **C11** `[dados]` — O fornecedor pessoa jurídica continua `fornecedor:pj:<CNPJ>`, com `nome_do_fornecedor` às
  claras.

## Contrato técnico
- **`fontes.py` continua puro, sem acesso à porta.** Para pessoa física e sem documento, ele devolve um marcador com a
  chave natural e o nome. Quem troca o marcador pelo identificador (`POST /titular`) e o nome pela referência
  (`POST /cofre`) é `carregar.py`, e só ele toca a chave natural.
- **`sqlite.py` pede os identificadores à porta, como a carga faz.** Os dois destinos têm os mesmos dados (spec 42), e
  nenhum arquivo intermediário liga CPF a identificador.
- **O propósito `prestacao_de_contas` é dado a `t-carga-camara`, e não a `t-agente-camara`**, em
  `exemplos/camara/no.json`. O agente continua a ver o fornecedor e as despesas, mas não o nome da pessoa.
- **O ecossistema atual (`dados/camara/eco`) é apagado e recarregado.** Ele tem nomes em identificadores, e o registro
  imutável não permite corrigi-los no lugar.

## Fora de escopo
- Rodar de novo a avaliação dos agentes: as 25 perguntas não citam fornecedor pessoa física (`perguntas.json`), e a
  rodada custa dinheiro.
- O CPF do deputado, que já não entra na carga.

## Plano
1. `exemplos/camara/dominio.json` e `exemplos/camara/no.json`: os titulares, a relação pessoal e o propósito
   (C1, C2).
2. `exemplos/camara/fontes.py`: o marcador para pessoa física e sem documento (C5, C6, C11).
3. `exemplos/camara/carregar.py`: a emissão e a guarda pela porta. `exemplos/camara/sqlite.py`: os mesmos
   identificadores (C10).
4. Apagar `dados/camara/eco`, recarregar e anotar em `docs/medicoes/` a busca por nomes e a comparação dos 20 totais
   (C3, C4, C7, C8, C9).

## Perguntas em aberto
