# 51-busca-parcial

## Intenção
Quando nenhum valor tem todas as palavras pedidas, a busca devolve os que têm mais delas e diz quais faltaram, em
vez de voltar vazia; o agente corrige a busca de uma vez, sem tentar palavras às cegas.

## Depende de
50-avisos-em-thread-propria

## Critérios
- [ ] **C1** `[nucleo]` — Com ao menos um valor que tem todas as palavras, `Busca::buscar` devolve só esses, cada um
  com `faltaram` vazio.
- [ ] **C2** `[nucleo]` — Sem nenhum valor com todas, e com duas palavras ou mais pedidas, a busca devolve os valores
  que têm ao menos uma, em ordem de menos palavras faltando; cada achado traz em `faltaram` as que ele não tem.
- [ ] **C3** `[nucleo]` — Com uma palavra só pedida e nenhum valor que a tenha, a busca volta vazia.
- [ ] **C4** `[nucleo, privacidade]` — O parcial respeita `relacao`, o propósito (sensibilidade), `com` e `maximo`
  como a busca completa.
- [ ] **C5** `[porta]` — `/buscar` traz `parcial: true` quando os achados são parciais e `parcial: false` quando não.
- [ ] **C6** `[porta]` — No JSON, `faltaram` só aparece num achado parcial.
- [ ] **C7** `[dados]` — No nó carregado com o recorte de `tests/dados/camara/`, buscar em `descricao_da_votacao` duas
  palavras de uma descrição mais uma palavra ausente devolve primeiro um achado em que só a ausente faltou.
- [ ] **C8** `[agente]` — A descrição da ferramenta `buscar` fala de `parcial` e `faltaram`, e o texto de sistema diz
  para usar `faltaram` em vez de tentar palavras às cegas.
- [ ] **C9** `[medicao]` — `docs/medicoes/2026-12-09-agente-5.md` traz a rodada das 25 perguntas nas duas bases, com a
  coluna da rodada `2026-12-08-5`.

## Contrato técnico
- O índice não muda: o parcial une os conjuntos das palavras pedidas que existem no índice, em vez de cruzá-los.
- Ordem: menos palavras faltando, depois valor igual ao texto, depois menos palavras no valor, depois entidade.
- Emenda à spec 44: o teste de C1 dela esperava vazio para "acacio souza"; agora vêm os parciais, marcados.

## Fora de escopo
- Corrigir erro de grafia (distância entre palavras): o parcial só casa palavras iguais depois de normalizar.
- Peso por raridade da palavra: "de" conta o mesmo que "aglutinativa".

## Plano
1. `nucleo/src/busca.rs`: `faltaram` no `Achado` e o caminho parcial; `nucleo/tests/busca.rs` (C1–C4).
2. `porta/src/lib.rs`: `parcial`; `porta/tests/busca.rs` (C5, C6).
3. `exemplos/camara/ferramentas.py`, `agente.py`; `tests/test_camara.py` (C7), `tests/test_agente_camara.py` (C8).
4. Rodar a avaliação (C9).

## Perguntas em aberto
