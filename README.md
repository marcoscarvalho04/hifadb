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
| `Dockerfile`, `implantacao/` | A imagem da porta e três nós em containers |

## Rodar

```sh
uv run pytest                 # referência em Python, inclusive os cenários de conformidade
cd nucleo && cargo test       # núcleo em Rust contra os mesmos cenários e registros
uv run python tests/gerar_registros.py   # regenera conformidade/registros/ a partir da referência
python implantacao/cenario.py # três nós em containers, conferidos de fora (precisa do Docker)
```

Para deixar os três nós no ar, use `python implantacao/cenario.py --manter` ou
`docker compose -f implantacao/docker-compose.yml up -d --build`. Os nós ficam em `localhost:7001`, `7002` e `7003`,
e o mapa de partições está em `implantacao/config/`.

No Windows, o Rust usa o linker MSVC e precisa das bibliotecas x64 do Visual Studio (componente "MSVC x64/x86 build
tools"). Se `cargo` falhar com `LNK1104: msvcrt.lib`, rode-o num prompt `x64 Native Tools` de uma instalação completa.
