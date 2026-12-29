# Hifa

[English](README.md) · **Português**

> Um modo de guardar dados pensado para sistemas **e** agentes. Cada dado é verdade no presente, existe em suas
> ligações, lembra como chegou lá e carrega as regras e o significado que o governam.

Bancos de dados nasceram num mundo em que guardar era caro e só quem já conhecia o esquema fazia perguntas. Este projeto
parte do contrário. Guardar é barato, o recurso escasso é a atenção, e quem lê muitas vezes é um agente que sabe *o que
quer saber*, mas não *onde* está a resposta.

O Hifa guarda **acontecimentos**. Deles saem o estado vigente, o histórico, as ligações entre entidades e o
"por quê" de cada valor. Sistemas leem o dado literal e direto. Agentes navegam pelo que o conecta, e o próprio domínio
explica a eles o significado de cada relação, sem manual escrito à mão.

## Destaques

- **O registro é o banco.** Escritas são acontecimentos imutáveis com tempo do mundo e tempo do registro. O estado
  vigente é uma projeção, e `GET /por-que` responde qual acontecimento, autor e fonte produziram cada valor.
- **Partições com decisor único.** Cada partição decide suas escritas sem transação distribuída. A escala vem de
  dividir, e não de coordenar.
- **Leitores do fluxo.** Vizinhança, avisos, inferência, projeção colunar, índice de palavras e índice de sentido
  acompanham o registro de forma assíncrona, e o atraso de cada um é visível em `/saude`.
- **Consulta com orçamento.** Travessias e buscas declaram quanto podem gastar e devolvem o que examinaram, o que
  cortaram e onde continuar.
- **Acesso por propósito.** Todo pedido declara um propósito. O que ele não alcança fica oculto, e não apenas
  filtrado na apresentação.
- **Conteúdo pessoal fora da estrutura.** Titulares têm identificadores opacos. O conteúdo pessoal vive num cofre,
  cifrado por titular e por finalidade, e esquecer um titular é apagar a chave dele.
- **Achar pelo sentido.** `GET /semelhantes` acha entidades pelo significado do texto. O modelo de embeddings roda
  localmente na CPU, sem rede, e nunca recebe conteúdo pessoal.
- **Distribuição provada.** Nós em containers e em VMs, réplica com troca de decisor por arrendamento, réplica em outra
  região e partição que muda de nó sem parar nenhum.

## Arquitetura em uma tela

```
  sistemas ─┐                                          ┌─ leitores do fluxo
            │   ┌────────────────────────────────┐     │   vizinhança · avisos · inferência
  agentes ──┼──▶│ porta HTTP (token + propósito) │     │   colunar · palavras · sentido
            │   └───────────────┬────────────────┘     │
            │                   ▼                      │
            │   ┌────────────────────────────────┐     │
            │   │ partições, cada uma com decisor│─────┘ fluxo de mudanças
            │   │ registro em segmentos,         │
            │   │ fotografias e índices          │
            │   └───────────────┬────────────────┘
            │                   ▼
            └──────────▶ cofre por titular (conteúdo pessoal cifrado)
```

Os princípios estão no [MANIFESTO](MANIFESTO.md), a representação no
[MODELO DE REPRESENTAÇÃO](MODELO-DE-REPRESENTACAO.md), e o desenho e os números na [ARQUITETURA](ARQUITETURA.md).

## Números

Medidos em Rust, numa máquina com disco local, salvo indicação. A tabela completa e as fontes estão na
[ARQUITETURA, seção 12](ARQUITETURA.md#12-metas-de-desenho).

| Operação | Medido |
|---|---|
| Leitura do estado vigente | 0,5 µs de mediana, com 1 milhão de entradas |
| Escrita pela porta | 0,53 ms de mediana, 2,0 ms de p99 |
| Vazão de uma partição pela porta, com lote | 21.908 escritas/s |
| Aviso entregue depois da escrita | 2,44 ms de mediana |
| Recuperação com fotografia | 122 ms, com 1 milhão de entradas |
| Três nós em VMs separadas (GCP) | 1,92 vez a vazão de um nó |
| Troca de decisor entre regiões | 7,0 s, sem perder escrita confirmada |

### Um agente sobre dados reais

Os dados abertos da Câmara dos Deputados de 2024 (cerca de 420 mil acontecimentos: deputados, votações, votos,
proposições e despesas) foram carregados no Hifa e num SQLite com esquema relacional comum. Um agente com Claude
respondeu às mesmas perguntas com gabarito nas duas bases
([medição mais recente](docs/medicoes/2026-12-13-sentido.md)).

| Base | 25 perguntas por nome | 13 perguntas por sentido |
|---|---|---|
| Hifa com `semelhantes` | 25/25, 1,6 chamadas | 13/13, 3,5 chamadas |
| Hifa | 25/25, 1,7 chamadas | 13/13, 5,2 chamadas |
| SQLite | 25/25 | 12/13 |
| RAG comum (top 10 por embedding) | 5/25 | 7/13 |

## Estrutura do repositório

| Caminho | O que é |
|---|---|
| `nucleo/` | Núcleo de partição em Rust: decisão, registro, segmentos, fotografias, índices, leitores e vetores |
| `porta/` | A porta HTTP. Cada processo é um nó, e `GET /ver` serve o visualizador |
| `cofre/` | O cofre por titular e por finalidade |
| `memoria/` | A memória dos agentes: o binário `memoria`, um servidor local por diretório com ferramentas MCP e hooks para o Claude Code e o Codex |
| `src/hifadb/`, `tests/` | Implementação de referência em Python e testes de ponta a ponta |
| `conformidade/` | Domínios, cenários e registros de referência, independentes de linguagem |
| `vetores/` | Servidor local de embeddings (BAAI/bge-m3, CPU, sem rede) |
| `exemplos/camara/` | Carga dos dados abertos da Câmara, o agente e a avaliação |
| `Dockerfile`, `implantacao/` | Imagem da porta, três nós em containers e a réplica do nó b |
| `nuvem/` | Terraform e rodada de medição em VMs spot do GCP |
| `docs/formato-do-registro.md` | O formato gravado em disco, o contrato entre implementações |
| `docs/specs/` | Cada demanda como spec, com o veredito independente ao lado |
| `docs/medicoes/` | Medições datadas, de onde saem os números acima |
| `docs/ROTEIRO.md` | A ordem das specs e as decisões tomadas pelo caminho |

## Começando

### Requisitos

- Rust estável (edição 2024) e Cargo
- Python 3.12+ e [uv](https://docs.astral.sh/uv/)
- Docker, só para os cenários com vários nós
- gcloud e Terraform, só para a medição na nuvem

### Testes

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                          # núcleo, porta e cofre, inclusive os cenários de conformidade
uv run --group agente --group vetores pytest -q # referência em Python e testes de ponta a ponta
```

Os testes do servidor de vetores usam o modelo real e precisam dele no cache local do Hugging Face. Os testes da
carga da Câmara (`tests/test_camara.py`) precisam do recorte em `tests/dados/camara/` e são pulados sem ele.
O recorte não vem no repositório porque contém CPFs e nomes de pessoas físicas tirados dos dados abertos.

### Subir uma porta

A porta lê um arquivo de configuração com endereço, diretório, domínio, partições por fonte e participantes, cada
participante com seu token e seus propósitos:

```sh
cargo run --release -p porta -- exemplos/camara/no.json
```

Todo pedido leva o token de um participante e declara um propósito:

```sh
curl -H "Authorization: Bearer <token>" \
  "http://127.0.0.1:7400/ler?entidade=deputado:220633&relacao=nome&proposito=consultar"
```

As rotas cobrem escrita (`/escrever`, `/lote`), leitura (`/ler`, `/por-que`, `/buscar`, `/semelhantes`,
`/atravessar`, `/agregar`), o domínio (`/dominio`, `/especies`, `/entidades`), avisos (`/inscrever`, `/avisos`),
titulares (`/titular`, `/cofre`, `/esquecer`), a operação (`/saude`, `/mapa`, `/mover`, `/cotas`) e o visualizador
(`/ver`).

### O exemplo da Câmara

```sh
python exemplos/camara/baixar.py 2024               # baixa os dados abertos para dados/camara/2024/
cargo run --release -p porta -- exemplos/camara/no.json
python exemplos/camara/carregar.py                  # carrega pela porta, de forma idempotente
python exemplos/camara/sqlite.py                    # monta o SQLite de comparação
uv run --group vetores python vetores/servir.py     # opcional: o índice de sentido
uv run --group agente python exemplos/camara/avaliar.py --base ecossistema,sqlite
```

A avaliação chama a API da Anthropic e precisa de credencial (`ANTHROPIC_API_KEY`). Uma rodada completa custa poucos
dólares.

### Vários nós

```sh
python implantacao/cenario.py        # três nós em containers, conferidos de fora
python implantacao/troca.py          # o nó b com réplica em outro container, e a troca de decisor
cargo run --release --example medicao_nos -p porta -- --containers
python nuvem/rodar.py                # mede três nós em VMs spot do GCP e derruba tudo no fim
```

Para deixar os três nós no ar, use `python implantacao/cenario.py --manter` ou
`docker compose -f implantacao/docker-compose.yml up -d --build`. Os nós ficam em `localhost:7001`, `7002` e `7003`,
e o mapa de partições está em `implantacao/config/`. Para subir também a réplica do nó b (porta `7004`), acrescente
`-f implantacao/docker-compose.replica.yml` ao comando.

## Como o projeto é desenvolvido

Cada mudança começa como uma spec em `docs/specs/`, com no máximo 15 critérios falsificáveis. A implementação vem com
testes, e um revisor independente, que não viu a implementação acontecer, julga critério por critério num veredito
gravado ao lado da spec. Quando o critério depende do mundo real (rede, nuvem, um modelo, um navegador), a execução
real faz parte da prova. As decisões tomadas pelo caminho ficam no [ROTEIRO](docs/ROTEIRO.md).

O comportamento do núcleo também é descrito como dado em `conformidade/`. As implementações em Python e em Rust
executam os mesmos cenários, e o núcleo em Rust abre os registros gravados pela referência e lê deles o que
`esperado.json` pede.

## Privacidade

- Identificadores nunca carregam conteúdo pessoal. Titulares recebem identificadores opacos emitidos pelo cofre.
- Nenhum CPF ou nome de pessoa física entra na estrutura. O conteúdo pessoal fica cifrado no cofre e só é decifrado
  quando o propósito do pedido alcança aquele titular.
- O índice de sentido não vetoriza conteúdo pessoal, e o modelo roda local, sem enviar texto a serviços externos.

## Notas para Windows

O Rust usa o linker MSVC e precisa das bibliotecas x64 do Visual Studio (componente "MSVC x64/x86 build tools"). Se
`cargo` falhar com `LNK1104: msvcrt.lib`, rode-o num prompt `x64 Native Tools` de uma instalação completa.

No terminal do Windows, acentos numa URL passada ao `curl` podem sair na codificação do console, e a porta recusa o
pedido como malformado. Codifique os parâmetros em UTF-8, ou faça o pedido a partir de um script.

## Contribuindo

Veja [CONTRIBUTING](CONTRIBUTING.md), o [código de conduta](CODE_OF_CONDUCT.md) e a
[política de segurança](SECURITY.md). As mudanças estão no [CHANGELOG](CHANGELOG.md).

## Licença

O Hifa é distribuído sob a licença MIT. Veja [LICENSE](LICENSE).
