# 11-fluxo-de-mudancas

## Intenção
O registro de cada partição passa a ser lido em Rust como um fluxo ordenado, por leitores com nome e posição gravada em disco: a base de todo componente assíncrono, que nunca atrasa a escrita (ARQUITETURA 5).

## Depende de
10-indices-em-memoria

## Critérios
- [ ] **C1** `[dominio]` — Um leitor recebe as entradas de cada partição na ordem do registro.
- [ ] **C2** `[persistencia]` — Um leitor reaberto com o mesmo nome, depois de reabrir o ecossistema, recebe só as entradas posteriores à posição em que parou.
- [ ] **C3** `[dominio]` — Um leitor novo recebe o registro desde o início, inclusive o que está em segmentos fechados.
- [ ] **C4** `[dominio]` — Um leitor aberto "desde o fim" recebe só as entradas gravadas depois de ele ser aberto.
- [ ] **C5** `[performance]` — Uma chamada de `processar_pendentes` com máximo N entrega no máximo N entradas por partição; as demais vêm na chamada seguinte.
- [ ] **C6** `[persistencia]` — Se o tratamento de uma entrada falha, a posição fica na última tratada com sucesso e a chamada seguinte entrega de novo a que falhou.
- [ ] **C7** `[performance]` — Com um leitor parado, 1.000 escritas são aceitas, e `atraso` do leitor passa a ser 1.000.
- [ ] **C8** `[dominio]` — `frescor` dá, por partição, a posição e o instante da última entrada tratada.
- [ ] **C9** `[persistencia]` — A posição é gravada por troca atômica de arquivo: um arquivo temporário deixado por uma queda não é lido como posição.
- [ ] **C10** `[performance]` — Entregar um trecho que está num só segmento fechado lê um só arquivo de segmento.
- [ ] **C11** `[dominio]` — Dois leitores com nomes diferentes têm posições independentes.
- [ ] **C12** `[seguranca]` — Um nome de leitor com caractere fora de letras minúsculas, dígitos, `-` e `_` é recusado ao abrir.
- [ ] **C13** `[dominio]` — `docs/formato-do-registro.md` descreve o arquivo de posições de um leitor.

## Contrato técnico
- `nucleo/src/fluxo.rs`, tipo `Leitor`; posições em `<diretório do ecossistema>/leitores/<nome>.json`.
- Entrega pelo menos uma vez: a posição é gravada depois do tratamento, então quem trata precisa ser idempotente pela posição ou pelo id da entrada.
- O leitor só lê: nenhuma chamada do fluxo passa pela escrita da partição.
- Ordem entre partições: (fonte, índice), a mesma de `Ecossistema::particoes`.

## Fora de escopo
- Leitores em threads ou processos próprios: a chamada explícita deixa os testes controlarem o atraso; rodar em segundo plano é da porta (spec 18).
- Notificação ativa de entradas novas: o leitor pergunta; empurrar é da spec 17.

## Plano
1. `nucleo/src/segmentos.rs` e `particao.rs`: `trecho(posicao, maximo)`, lendo só os segmentos que o cobrem.
2. `nucleo/src/fluxo.rs`: `Leitor` (abrir, abrir desde o fim, processar pendentes, frescor, atraso); `lib.rs`.
3. `nucleo/tests/fluxo.rs`: C1–C12.
4. `docs/formato-do-registro.md` (C13).

## Perguntas em aberto
