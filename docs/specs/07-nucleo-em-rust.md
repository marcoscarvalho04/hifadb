# 07-nucleo-em-rust

## Intenção
O núcleo de partição passa a existir em Rust, com o mesmo comportamento da implementação de referência, provado pela suíte de conformidade e pela leitura de um registro gravado pelo Python (ARQUITETURA 3, 4, 14).

## Depende de
06-suite-de-conformidade

## Critérios
- [ ] **C1** `[dominio]` — `cargo test` em `nucleo/` executa cada arquivo de `conformidade/cenarios/` como um caso próprio, e todos passam.
- [ ] **C2** `[dominio]` — O executor Rust lê os domínios e cenários diretamente de `conformidade/`, sem cópia dentro de `nucleo/`.
- [ ] **C3** `[dominio]` — Uma divergência no executor Rust falha com uma mensagem que contém o nome do cenário, o índice do passo, o esperado e o obtido.
- [ ] **C4** `[persistencia]` — O núcleo Rust, aberto sobre um registro gravado pelo Python, devolve em `ler` os valores esperados pela implementação de referência.
- [ ] **C5** `[dominio]` — Depois de reiniciar, `processar_prazos` expira uma reserva vencida mesmo sem nenhuma leitura prévia da partição dela, nas duas implementações.
- [ ] **C6** `[dominio]` — Uma chamada de `processar_prazos` lê o relógio uma única vez, qualquer que seja o número de partições, nas duas implementações.

## Contrato técnico
- Crate `nucleo/`, biblioteca. Dependências só `serde`, `serde_json` e `crc32fast`; sem rede e sem runtime assíncrono.
- Uma escrita só devolve "aceita" depois de a entrada estar sincronizada com o disco.
- Todas as partições de cada fonte são abertas ao criar o ecossistema.
- O relógio é um parâmetro do ecossistema, para os cenários controlarem o tempo.
- `conformidade/registros/` guarda registros gravados pelo Python e o que se espera ler deles; são gerados pelo executor Python e versionados.

## Fora de escopo
- Fotografia e segmentos: spec 04, que vem depois desta.
- Leitores do fluxo, vizinhança, avisos, consulta: continuam no Python e leem o registro, cujo formato é o mesmo.
- Ler, no Python, um registro gravado pelo Rust: o formato é um só; esta spec prova um sentido, e a fotografia na spec 04 vai exercitar o outro na recuperação.

## Plano
1. Python: `Ecossistema.processar_prazos` abre todas as partições e lê o relógio uma vez (C5, C6); cenário de prazo depois de reiniciar em `02-compromisso.json`; `conformidade/LEIAME.md` atualizado.
2. `conformidade/registros/`: registro gravado pelo Python e leituras esperadas (C4).
3. `nucleo/src/valor.rs`, `dominio.rs`, `regras.rs`, `particao.rs`, `ecossistema.rs`, `lib.rs`.
4. `nucleo/tests/conformidade.rs`: executor dos cenários e leitura do registro do Python (C1–C4).

## Perguntas em aberto
