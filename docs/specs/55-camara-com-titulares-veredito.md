# Veredito: 55-camara-com-titulares

Base: a spec e o diff de `4f24263..HEAD`, limitado a `.`. Não rodei os testes; os critérios de dados medidos contam
pelo que as medições do diff registram.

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

## Por quê

- **C1**: `exemplos/camara/dominio.json` ganhou `"titulares": ["fornecedor:pf", "fornecedor:sem_documento"]`, com os
  dois valores na ordem pedida. `test_spec55_c1_dominio_declara_os_titulares` compara a lista exata.
- **C2**: a relação `nome_da_pessoa_fornecedora` existe em `dominio.json`, tem `"pessoal": true` e um `significado` não
  vazio. O teste `test_spec55_c2_...` confere as duas coisas.
- **C3**: `docs/medicoes/2026-12-09-camara-com-titulares.md` registra, depois da recarga, 211 fornecedores pessoa física
  ou sem documento e 0 fora do formato `<espécie>:<32 hexadecimais>`. Esse formato não tem maiúscula, espaço nem
  acento. No recorte, o teste `test_spec55_c3_...` aplica a mesma regex (`[0-9a-f]{32}`).
- **C4**: a medição procurou 50 de 216 nomes, na forma declarada e na normalizada, em todos os arquivos de
  `dados/camara/eco`, e achou 0. A busca foi pelo valor inteiro, como texto JSON entre aspas. Como trecho solto,
  aparecem 2 formas ('MARCOS JOSE', 'SN'), e a medição diz que as duas estão só dentro de nomes de pessoa jurídica.
  Isso não é o nome da pessoa física às claras, então o critério fica atendido. Mas uma busca de substring pura acharia
  essas duas formas.
- **C5**: com 11 dígitos, `fontes.fornecedor_de` passa a devolver o marcador com o CPF como chave, e
  `carregar.resolver` entrega essa chave a `POST /titular`. `fontes.montar` agrupa os fornecedores pelo marcador, que
  depende só do CPF. O teste `test_spec55_c5_...` acrescenta uma linha com o mesmo CPF e outra grafia e confirma que as
  despesas caem numa entidade só.
- **C6**: sem documento, o marcador leva `normalizar(nome)` como chave para `POST /titular`. O teste `test_spec55_c6_...`
  mostra que "José da Silva" e "JOSÉ  DA SILVA" viram a mesma chave, `JOSE DA SILVA`, e o mesmo identificador opaco.
- **C7**: a medição compara os 20 deputados de `2026-12-09-camara-antes-dos-titulares.md`, antes e depois, e dá 20 de 20
  iguais. Os valores da coluna "antes" batem com o arquivo de base.
- **C8**: a medição registra `t-agente-camara` lendo `GET /cofre` da referência
  `cofre:fornecedor:pf:030b.../1` com `prestacao_de_contas` e recebendo 403. Em `no.json`, o propósito não foi dado ao
  agente. O teste `test_spec55_c8_...` faz a mesma leitura e espera 403.
- **C9**: na mesma referência, `t-carga-camara` com `prestacao_de_contas` recebe 200, e o texto devolvido está entre os
  nomes da planilha. `no.json` concede o propósito à carga, e o teste `test_spec55_c9_...` faz a mesma conferência.
- **C10**: `sqlite.py` agora monta a base a partir de `carregar.resolver(..., guardar=False)`, ou seja, pede os
  identificadores à porta. Ele grava `pessoa_fornecedora_registrada` com nome `NULL` e recusa qualquer marcador que
  sobre. O teste `test_spec55_c10_...` verifica três coisas: os ids pf e sem_documento do SQLite são os mesmos do
  ecossistema, todos os nomes estão `NULL` e nenhum nome da planilha aparece no dump. A medição diz que o SQLite real
  foi remontado, mas não registra uma conferência dele.
- **C11**: para 14 dígitos, `fornecedor_de` continua devolvendo `fornecedor:pj:<CNPJ>`, e o evento continua
  `fornecedor_registrado`, com efeito em `nome_do_fornecedor`. O teste `test_spec55_c11_...` confere o formato e lê o nome
  às claras pela porta.

## Execução como prova (ROTEIRO, decisão 5)

- **Testes rodados:**
  - `uv run --group agente pytest -q tests/test_camara.py tests/test_agente_camara.py`: 60 passaram, entre eles os 10 `test_spec55_*`.
  - Suíte Python inteira: 132 passaram.
- **Carga real:** `dados/camara/eco` foi apagado e recarregado com `carregar.py` (binário release).
  - Foram 420.577 acontecimentos aceitos e 0 recusados.
  - A medição está em `docs/medicoes/2026-12-09-camara-com-titulares.md`.
- **C4, sobre a ressalva:** a busca procura o nome como valor inteiro, porque um nome de pessoa gravado seria um valor JSON próprio.
  - Como trecho solto, só aparecem `MARCOS JOSE` e `SN`.
  - Os dois aparecem só dentro de nomes de pessoa jurídica, como `MARCOS JOSE BIANCHINI E CIA LTDA` e `SISNETTI INTEGRADORA…`. A medição registra isso.
- **C10, rodado no SQLite real (`dados/camara/camara.sqlite`, remontado por `sqlite.py`):**
  - Há 211 fornecedores pessoa física ou sem documento. Nenhum está fora do formato opaco e nenhum tem nome.
  - Nenhum nome de pessoa física da planilha aparece como valor em `fornecedores` ou `deputados`.
  - Cada um dos 211 identificadores tem, na porta, `nome_da_pessoa_fornecedora` com a referência `cofre:fornecedor:<o mesmo id>/…`, ou seja, é a mesma entidade do ecossistema.
