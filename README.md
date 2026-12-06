# Ecossistema de informação

Um modo de guardar dados pensado para sistemas **e** agentes: o estado vigente é verdade a priori, com histórico; os
dados carregam suas ligações; regras são locais e explicáveis; a escala vem de partições com decisor único.

## Onde está cada coisa

| Caminho | O que é |
|---|---|
| `MANIFESTO.md` | Os princípios |
| `MODELO-DE-REPRESENTACAO.md` | Como a informação é representada |
| `ARQUITETURA.md` | Como o sistema escala |
| `docs/formato-do-registro.md` | O formato gravado em disco: o contrato entre implementações |
| `docs/specs/` | Specs e vereditos de cada demanda |
| `conformidade/` | Domínios, cenários e registros de referência, independentes de linguagem |
| `src/ecossistema/`, `tests/` | Implementação de referência, em Python |
| `nucleo/` | Núcleo de partição em Rust |
| `porta/`, `cofre/` | A porta HTTP (cada processo é um nó) e o cofre por titular |
| `Dockerfile`, `implantacao/` | A imagem da porta, três nós em containers e a réplica do nó b |
| `nuvem/` | Terraform e rodada de medição dos nós em VMs spot do GCP |

## Rodar

```sh
uv run pytest                 # referência em Python, inclusive os cenários de conformidade
cd nucleo && cargo test       # núcleo em Rust contra os mesmos cenários e registros
uv run python tests/gerar_registros.py   # regenera conformidade/registros/ a partir da referência
python implantacao/cenario.py # três nós em containers, conferidos de fora (precisa do Docker)
python implantacao/troca.py   # o nó b com réplica em outro container, e a troca de decisor
cargo run --release --example medicao_nos -p porta -- --containers   # vazão com 1, 2 e 3 nós, e nos containers
python nuvem/rodar.py         # mede os três nós em VMs spot do GCP e derruba tudo (gcloud, Terraform, Docker)
```

Para deixar os três nós no ar, use `python implantacao/cenario.py --manter` ou
`docker compose -f implantacao/docker-compose.yml up -d --build`. Os nós ficam em `localhost:7001`, `7002` e `7003`,
e o mapa de partições está em `implantacao/config/`. Para subir também a réplica do nó b (porta `7004`), some
`-f implantacao/docker-compose.replica.yml` ao comando.

No Windows, o Rust usa o linker MSVC e precisa das bibliotecas x64 do Visual Studio (componente "MSVC x64/x86 build
tools"). Se `cargo` falhar com `LNK1104: msvcrt.lib`, rode-o num prompt `x64 Native Tools` de uma instalação completa.
