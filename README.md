# Hifa

**English** · [Português](README.pt-BR.md)

[![CI](https://github.com/marcoscarvalho04/hifadb/actions/workflows/ci.yml/badge.svg)](https://github.com/marcoscarvalho04/hifadb/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

> A way of storing data designed for systems **and** agents. Every piece of data is true in the present, lives in its
> connections, remembers how it got there, and carries the rules and the meaning that govern it.

Databases were born in a world where storage was expensive and only people who already knew the schema asked
questions. This project starts from the opposite premise. Storage is cheap, attention is the scarce resource, and the
reader is often an agent that knows *what it wants to know* but not *where* the answer lives.

Hifa stores **events**. From them come the current state, the history, the links between entities and the "why" behind
every value. Systems read the data literally and directly. Agents navigate what connects it, and the domain itself
explains to them what each relation means, with no hand-written manual.

> **Language note.** Hifa was designed and written in Brazilian Portuguese. Identifiers, HTTP routes, specs and most
> documentation are in Portuguese (`ler` = read, `escrever` = write, `porta` = gate, `cofre` = vault,
> `acontecimento` = event, `proposito` = purpose). This README and the contribution guides are in English; issues and
> pull requests are welcome in either language.

## Highlights

- **The log is the database.** Writes are immutable events with world time and record time. The current state is a
  projection, and `GET /por-que` ("why") answers which event, author and source produced each value.
- **Partitions with a single decider.** Each partition decides its own writes with no distributed transaction. Scale
  comes from splitting, not from coordinating.
- **Stream readers.** Neighbourhood, notifications, inference, columnar projection, keyword index and semantic index
  follow the log asynchronously, and the lag of each one is visible at `/saude` ("health").
- **Queries with a budget.** Traversals and searches declare how much they may spend and return what they examined,
  what they cut and where to continue.
- **Access by purpose.** Every request declares a purpose. Whatever that purpose does not reach stays hidden, not merely
  filtered at presentation time.
- **Personal content outside the structure.** Data subjects get opaque identifiers. Personal content lives in a vault,
  encrypted per subject and per purpose, and forgetting a subject means deleting their key.
- **Find by meaning.** `GET /semelhantes` ("similar") finds entities by the meaning of their text. The embedding model
  runs locally on the CPU, with no network, and never receives personal content.
- **Proven distribution.** Nodes in containers and in VMs, a replica with decider failover through a lease, a replica
  in another region, and partitions that move between nodes without stopping any of them.
- **Memory for coding agents.** The `memoria` binary gives Claude Code and Codex a local, per-directory memory built on
  Hifa, exposed as MCP tools and fed by session hooks.

## Architecture on one screen

```
  systems ──┐                                          ┌─ stream readers
            │   ┌────────────────────────────────┐     │   neighbourhood · notifications · inference
  agents ───┼──▶│ HTTP gate (token + purpose)    │     │   columnar · keywords · meaning
            │   └───────────────┬────────────────┘     │
            │                   ▼                      │
            │   ┌────────────────────────────────┐     │
            │   │ partitions, each with a decider│─────┘ change stream
            │   │ log in segments,               │
            │   │ snapshots and indexes          │
            │   └───────────────┬────────────────┘
            │                   ▼
            └──────────▶ per-subject vault (encrypted personal content)
```

The principles are in the [MANIFESTO](MANIFESTO.md), the representation in the
[MODELO DE REPRESENTAÇÃO](MODELO-DE-REPRESENTACAO.md), and the design and the numbers in the
[ARQUITETURA](ARQUITETURA.md) (all in Portuguese).

## Numbers

Measured in Rust, on a machine with a local disk, unless stated otherwise. The full table and its sources are in
[ARQUITETURA, section 12](ARQUITETURA.md#12-metas-de-desenho).

| Operation | Measured |
|---|---|
| Read of the current state | 0.5 µs median, with 1 million entries |
| Write through the gate | 0.53 ms median, 2.0 ms p99 |
| Throughput of one partition through the gate, batched | 21,908 writes/s |
| Notification delivered after the write | 2.44 ms median |
| Recovery from a snapshot | 122 ms, with 1 million entries |
| Three nodes on separate VMs (GCP) | 1.92× the throughput of one node |
| Decider failover across regions | 7.0 s, with no confirmed write lost |

### An agent over real data

The 2024 open data of Brazil's Chamber of Deputies (about 420 thousand events: deputies, roll calls, votes, bills and
expenses) was loaded into Hifa and into a SQLite database with an ordinary relational schema. An agent running Claude
answered the same questions, with an answer key, against both
([latest measurement](docs/medicoes/2026-12-13-sentido.md)).

| Database | 25 questions by name | 13 questions by meaning |
|---|---|---|
| Hifa with `semelhantes` | 25/25, 1.6 calls | 13/13, 3.5 calls |
| Hifa | 25/25, 1.7 calls | 13/13, 5.2 calls |
| SQLite | 25/25 | 12/13 |
| Plain RAG (top 10 by embedding) | 5/25 | 7/13 |

## Repository layout

| Path | What it is |
|---|---|
| `nucleo/` | The partition core in Rust: decision, log, segments, snapshots, indexes, readers and vectors |
| `porta/` | The HTTP gate. Each process is a node, and `GET /ver` serves the browser viewer |
| `cofre/` | The vault, per subject and per purpose |
| `memoria/` | Memory for coding agents: the `memoria` binary, a local server per directory with MCP tools and hooks for Claude Code and Codex |
| `src/hifadb/`, `tests/` | Reference implementation in Python and end-to-end tests |
| `conformidade/` | Language-independent domains, scenarios and reference logs |
| `vetores/` | Local embedding server (BAAI/bge-m3, CPU, no network) |
| `exemplos/camara/` | Loading the Chamber of Deputies open data, the agent and its evaluation |
| `exemplos/memoria/` | Evaluation of the agent memory, with a synthetic corpus |
| `Dockerfile`, `implantacao/` | The gate image, three nodes in containers and the replica of node b |
| `nuvem/` | Terraform and a measurement run on GCP spot VMs |
| `docs/formato-do-registro.md` | The on-disk format, the contract between implementations |
| `docs/specs/` | Every change as a spec, with the independent verdict next to it |
| `docs/medicoes/` | Dated measurements, the source of the numbers above |
| `docs/ROTEIRO.md` | The order of the specs and the decisions made along the way |

## Getting started

### Requirements

- Stable Rust (edition 2024) and Cargo
- Python 3.12+ and [uv](https://docs.astral.sh/uv/)
- Docker, only for the multi-node scenarios
- gcloud and Terraform, only for the cloud measurement

### Tests

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                          # core, gate, vault and memory, including the conformance scenarios
uv run --group agente --group vetores pytest -q # Python reference and end-to-end tests
```

The embedding server tests use the real model and need it in the local Hugging Face cache. The Chamber of Deputies
loading tests (`tests/test_camara.py`) need the data excerpt in `tests/dados/camara/` and are skipped without it.
The excerpt is not part of the repository because it contains CPFs and names of private individuals taken from the
open data. CI runs everything else on every pull request.

### Run a gate

The gate reads a configuration file with an address, a directory, a domain, partitions per source and participants,
each participant with its token and its purposes:

```sh
cargo run --release -p porta -- exemplos/camara/no.json
```

Every request carries a participant's token and declares a purpose:

```sh
curl -H "Authorization: Bearer <token>" \
  "http://127.0.0.1:7400/ler?entidade=deputado:220633&relacao=nome&proposito=consultar"
```

The routes cover writing (`/escrever`, `/lote`), reading (`/ler`, `/por-que`, `/buscar`, `/semelhantes`,
`/atravessar`, `/agregar`), the domain (`/dominio`, `/especies`, `/entidades`), notifications (`/inscrever`,
`/avisos`), data subjects (`/titular`, `/cofre`, `/esquecer`), operations (`/saude`, `/mapa`, `/mover`, `/cotas`) and
the viewer (`/ver`).

### Docker

The `Dockerfile` builds the gate. Each node is a container of the same image, with its configuration and domain
mounted under `/config` and its data in the `/dados` volume. To start one node with the example configuration:

```sh
docker build -t hifa-porta .
docker run --rm -p 7001:7000 -v "$PWD/implantacao/config:/config:ro" -v hifa-dados:/dados hifa-porta /config/no-a.json
```

Inside the container the configuration's `endereco` must listen on `0.0.0.0:7000` and its `diretorio` should be
`/dados`, as in `implantacao/config/`. `docker build --target testador .` builds the measurement client used by the
multi-node runs.

### The Chamber of Deputies example

```sh
python exemplos/camara/baixar.py 2024               # downloads the open data into dados/camara/2024/
cargo run --release -p porta -- exemplos/camara/no.json
python exemplos/camara/carregar.py                  # loads through the gate, idempotently
python exemplos/camara/sqlite.py                    # builds the SQLite baseline
uv run --group vetores python vetores/servir.py     # optional: the semantic index
uv run --group agente python exemplos/camara/avaliar.py --base ecossistema,sqlite
```

The evaluation calls the Anthropic API and needs a key (`ANTHROPIC_API_KEY`). A full round costs a few dollars.

### Several nodes

```sh
python implantacao/cenario.py        # three nodes in containers, checked from outside
python implantacao/troca.py          # node b with a replica in another container, and decider failover
cargo run --release --example medicao_nos -p porta -- --containers
python nuvem/rodar.py                # measures three nodes on GCP spot VMs and tears everything down at the end
```

To keep the three nodes running, use `python implantacao/cenario.py --manter` or
`docker compose -f implantacao/docker-compose.yml up -d --build`. The nodes listen on `localhost:7001`, `7002` and
`7003`, and the partition map is in `implantacao/config/`. To also start node b's replica (port `7004`), add
`-f implantacao/docker-compose.replica.yml` to the command.

### Memory for coding agents

```sh
cargo install --path memoria          # add --features sentido for search by meaning inside the binary
memoria instalar --mcp                # registers the MCP tools in Claude Code (add --codex for Codex)
memoria instalar --hooks              # captures sessions through the hooks
memoria estado                        # what the memory holds, starting the local server if needed
```

The memory lives only on your machine, in `~/.memoria` (or `MEMORIA_DIR`), and consolidation calls the `claude` or `codex`
command you already have installed. Specs 60 to 70 in `docs/specs/` describe it in full.

## How the project is developed

Every change starts as a spec in `docs/specs/`, with at most 15 falsifiable criteria. The implementation comes with
tests, and an independent reviewer, who did not watch the implementation happen, judges it criterion by criterion in
a verdict stored next to the spec. When a criterion depends on the real world (network, cloud, a model, a browser), the
real run is part of the proof. The decisions made along the way are in the [ROTEIRO](docs/ROTEIRO.md).

The core's behaviour is also described as data in `conformidade/`. The Python and Rust implementations run the same
scenarios, and the Rust core opens the logs written by the reference and reads from them what `esperado.json` asks
for.

## Privacy

- Identifiers never carry personal content. Data subjects get opaque identifiers issued by the vault.
- No personal tax number (CPF) or natural person's name enters the structure. Personal content stays encrypted in the
  vault and is decrypted only when the request's purpose reaches that subject.
- The semantic index does not embed personal content, and the model runs locally, without sending text to external
  services.

## Notes for Windows

Rust uses the MSVC linker and needs the Visual Studio x64 libraries (the "MSVC x64/x86 build tools" component). If
`cargo` fails with `LNK1104: msvcrt.lib`, run it from an `x64 Native Tools` prompt of a full installation.

In the Windows terminal, accented characters in a URL passed to `curl` may come out in the console encoding, and the
gate rejects the request as malformed. Encode the parameters as UTF-8, or make the request from a script.

## Contributing

See [CONTRIBUTING](CONTRIBUTING.md), the [Code of Conduct](CODE_OF_CONDUCT.md) and the
[security policy](SECURITY.md). Changes are listed in the [CHANGELOG](CHANGELOG.md).

## License

Hifa is distributed under the MIT license. See [LICENSE](LICENSE).
