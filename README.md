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

## Rodar

```sh
uv run pytest                 # referência em Python, inclusive os cenários de conformidade
cd nucleo && cargo test       # núcleo em Rust contra os mesmos cenários e registros
uv run python tests/gerar_registros.py   # regenera conformidade/registros/ a partir da referência
```

No Windows, o Rust usa o linker MSVC e precisa das bibliotecas x64 do Visual Studio (componente "MSVC x64/x86 build
tools"). Se `cargo` falhar com `LNK1104: msvcrt.lib`, rode-o num prompt `x64 Native Tools` de uma instalação completa.
