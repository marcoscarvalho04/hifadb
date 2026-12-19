# Contributing to Hifa

Thank you for your interest in Hifa. Issues and pull requests are welcome in English or Portuguese.

## Before you start

- For a bug, open an issue with what you ran, what you expected and what happened. Include your OS and the output of
  `cargo --version`.
- For a new feature or a change in behaviour, open an issue first. Hifa grows one spec at a time (see below), so it
  helps to agree on the criteria before writing code.
- For a security problem, do **not** open a public issue. Follow [SECURITY.md](SECURITY.md).

## How changes are made

Every change starts as a spec in `docs/specs/NN-short-name.md`, with at most 15 falsifiable criteria. The
implementation comes with tests that point to the criteria they cover (for example `c3_...` in Rust or
`test_spec58_c14_...` in Python). An independent review then judges the change criterion by criterion and records a
verdict in `docs/specs/NN-short-name-veredito.md`. The order of the specs and the decisions made along the way are in
[docs/ROTEIRO.md](docs/ROTEIRO.md).

Small fixes (typos, a clear bug with a test that reproduces it, documentation) do not need a spec.

The core's behaviour is also described as data in `conformidade/`. If you change what the core does, update the
scenarios there so that the Python reference and the Rust core keep agreeing.

## Development setup

You need stable Rust (edition 2024), Python 3.12+ and [uv](https://docs.astral.sh/uv/). Docker is only needed for the
multi-node scenarios.

Run the same checks as CI before opening a pull request:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
uv run pytest -q --ignore=tests/test_vetores.py
```

`tests/test_vetores.py` needs the embedding model in the local Hugging Face cache
(`uv run --group vetores pytest tests/test_vetores.py`), and `tests/test_camara.py` needs the Chamber of Deputies data
excerpt in `tests/dados/camara/`. Both are optional.

## Style

- Code, identifiers, comments and specs are in Portuguese, so the project reads as one language. Keep new code
  consistent with the files around it.
- Rust is formatted with `rustfmt` and must pass `clippy` with warnings denied.
- No personal data in fixtures, examples or test corpora: use synthetic names and opaque identifiers.
- Keep each pull request to one change, and describe what a reader would see before and after it.

## License

By contributing, you agree that your contributions are licensed under the [MIT license](LICENSE), the same as the
rest of the project.
