# Security policy

Hifa stores data, keeps personal content in an encrypted vault and enforces access by purpose, so security problems
matter here even before a 1.0 release.

## Supported versions

Hifa has not had a stable release yet. Security fixes go to the `main` branch.

## Reporting a vulnerability

Please do **not** open a public issue, discussion or pull request for a security problem.

Report it privately through GitHub: open the repository's **Security** tab and choose **Report a vulnerability**. This
creates a private advisory that only the maintainers can see.

Please include:

- what an attacker can do (for example read data outside a request's purpose, read vault content without the key,
  write as another participant, or crash a node);
- the version or commit, and how to reproduce it;
- any logs or a proof of concept, with no real personal data in them.

You should get an acknowledgement within 7 days. Once a fix is ready, we will agree with you on when to publish the
advisory, and we will credit you if you want to be credited.

## Scope

In scope: the gate (`porta/`), the core (`nucleo/`), the vault (`cofre/`), the agent memory (`memoria/`), the Python
reference (`src/hifadb/`) and the Docker image built from this repository.

Out of scope: the examples and measurement scripts in `exemplos/`, `implantacao/` and `nuvem/`, which use fixed demo
tokens on purpose and are not meant to be exposed to the internet.
