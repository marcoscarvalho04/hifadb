# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html) once it reaches 1.0.

## [Unreleased]

### Added

- First public version of Hifa (formerly Micélio): the partition core in Rust (`nucleo`), the HTTP gate (`porta`),
  the per-subject vault (`cofre`), memory for coding agents (`memoria`) and the reference implementation in Python
  (`hifadb`), as described by specs 01 to 70 in `docs/specs/`.
- Continuous integration on GitHub Actions: formatting, clippy, Rust tests on Linux and Windows, the Python reference
  tests and a build and smoke test of the Docker image.
- README in English, with the Portuguese version in `README.pt-BR.md`.
- Contribution guide, security policy, code of conduct and this changelog.

### Fixed

- The Docker image builds again: the `Dockerfile` now copies the `memoria` crate, which the workspace requires.
- On Linux, `memoria consolidar` now stops an executor that passes its time limit, together with its child
  processes. The group kill was missing a `--`, so `kill` from procps read the negative pid as an option and stopped
  nothing.
- `memoria consolidar` and the `SessionStart` hook wait for the neighbourhood reader to catch up with the log before
  traversing it, so a busy machine no longer makes them miss events that were just written (spec 71).
- `tests/test_camara.py` is skipped when the data excerpt in `tests/dados/camara/` is missing, instead of failing.
