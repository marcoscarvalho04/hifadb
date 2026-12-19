## What changes

Before:

After:

## Spec

<!-- The spec this change implements (docs/specs/NN-...), or "none" for a small fix. -->

## Checks

- [ ] `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `uv run pytest -q --ignore=tests/test_vetores.py`
- [ ] No personal data in fixtures, examples or logs
