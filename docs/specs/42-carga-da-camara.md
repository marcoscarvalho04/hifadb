# 42-carga-da-camara

## Intenção
Os dados abertos da Câmara dos Deputados de 2024 (deputados, partidos, proposições votadas, autorias, votações,
votos, orientações e despesas da cota parlamentar) entram no ecossistema pela porta, e os mesmos dados entram num SQLite, para
que um agente possa ser posto à prova nos dois (spec 43).

## Depende de
41-varias-regioes

## Critérios
- [ ] **C1** `[dominio]` — `exemplos/camara/dominio.json` abre com `Dominio::carregar` e declara as fontes `cadastro`,
  `legislativo` e `despesas`.
- [ ] **C2** `[dados]` — `exemplos/camara/baixar.py` baixa os sete arquivos de 2024 (votações, objetos, votos, orientações, autorias, deputados e a
  cota parlamentar) para `dados/camara/2024/`, e
  `dados/` está no `.gitignore`.
- [ ] **C3** `[dados]` — Cada deputado que votou em 2024 vira a entidade `deputado:<id da API>`, com `nome`, `uf` e
  `partido` (referência a `partido:<sigla>`) lidos por `/ler`.
- [ ] **C4** `[dados]` — Cada voto nominal de 2024 vira um acontecimento com os papéis `votacao` e `deputado`, e
  `/atravessar` a partir de `votacao:<id>` alcança todos os deputados que votaram nela.
- [ ] **C5** `[dados]` — Cada troca de partido vista nos votos (a sigla do voto muda de um voto para o seguinte) vira um
  acontecimento `filiacao` da fonte `cadastro`, com a data do primeiro voto na sigla nova, e o `partido` vigente é a
  sigla do último voto do ano.
- [ ] **C6** `[dados]` — Cada despesa vira um acontecimento com os papéis `deputado` e `fornecedor`, e o
  `total_de_despesas` lido de um deputado é a soma do `valorLiquido` das despesas dele, em centavos de BRL.
- [ ] **C7** `[dados]` — A despesa de um parlamentar sem deputado correspondente (lideranças e nomes que não casam) não
  é carregada, e o carregador conta quantas ficaram de fora e diz os nomes.
- [ ] **C8** `[privacidade]` — Nenhum CPF entra no ecossistema nem no SQLite: o fornecedor pessoa física vira
  `fornecedor:pf:<nome normalizado>`, e o CPF do deputado não é lido.
- [ ] **C9** `[dados]` — Cada proposição objeto de uma votação nominal vira `proposicao:<id>` com `sigla` (ex.: `PL
  2597/2024`) e `ementa`, ligada à votação e, quando é de 2024, aos deputados autores.
- [ ] **C10** `[dados]` — A data do mundo de cada acontecimento (do voto, da votação, da despesa) fica no campo `data`
  dos dados, como instante em milissegundos.
- [ ] **C11** `[dados]` — `exemplos/camara/carregar.py` escreve pela porta em lotes, e uma segunda execução sobre o
  mesmo ecossistema não duplica nada: cada acontecimento leva uma chave de idempotência derivada da sua origem.
- [ ] **C12** `[dados]` — `exemplos/camara/sqlite.py` gera `dados/camara/camara.sqlite` dos mesmos arquivos, com as
  mesmas junções e exclusões, e a contagem de votos, despesas e deputados é igual à do carregador.
- [ ] **C13** `[medicao]` — `docs/medicoes/<data>-camara.md` registra quantos acontecimentos entraram por tipo, quanto
  tempo a carga levou e quantas escritas por segundo deu.

## Contrato técnico
- Python só com a biblioteca padrão (`urllib`, `json`, `sqlite3`), como o resto de `implantacao/` e `nuvem/`.
- A porta roda local, um nó, `cargo run --release -p porta -- exemplos/camara/no.json`; o ecossistema fica em
  `dados/camara/eco/`.
- O casamento despesa→deputado é pelo nome normalizado (sem acento, maiúsculo) contra `deputados.json`, restrito aos
  deputados da legislatura 57.
- Valores em centavos de BRL (`quantia`, `u: "BRL"`); datas como `instante`.

## Fora de escopo
- Autores de proposições anteriores a 2024: o arquivo de autorias é por ano de apresentação.
- O tempo do mundo (`válido_de`, MODELO 3.1) como campo do núcleo: a data vai nos dados; se a spec 43 mostrar que pesa,
  vira spec própria.
- Anos além de 2024 e votações simbólicas (sem voto nominal): o recorte já passa de 400 mil acontecimentos.
- Inferência de identidade entre a planilha de despesas e os deputados: a junção é do carregador.

## Plano
1. `exemplos/camara/baixar.py` e `.gitignore`.
2. `exemplos/camara/dominio.json`: tipos `deputado_registrado`, `proposicao_apresentada`, `autoria`, `votacao_realizada`,
   `voto_registrado`, `orientacao_registrada`, `despesa_declarada`; propósito `consultar` com sensibilidade `comum`.
3. `exemplos/camara/fontes.py`: lê os arquivos, faz junções e exclusões, devolve os registros normalizados (um lugar
   só, usado pelos dois destinos).
4. `exemplos/camara/carregar.py` (pela porta) e `exemplos/camara/sqlite.py`.
5. `exemplos/camara/no.json`; testes em `tests/test_camara.py` com um recorte pequeno dos arquivos reais.
6. Carga completa e medição.

## Perguntas em aberto
