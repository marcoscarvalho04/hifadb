# 12-vizinhanca

## Intenção
A partir de qualquer entidade chega-se, em Rust, aos acontecimentos que a citam (o sentido de volta das ligações), mantidos por um leitor do fluxo, gravados em disco, com marca de frescor e consultados por fatias de tipo e período, para que um supernó não seja lido inteiro (ARQUITETURA 6, 6.1).

## Depende de
11-fluxo-de-mudancas

## Critérios
- [ ] **C1** `[dominio]` — Depois de a vizinhança processar uma compra, `ligacoes_de("pessoa:Maria")` contém o acontecimento da compra, com o papel de Maria nele.
- [ ] **C2** `[dominio]` — Antes de a vizinhança processar, a escrita já está aceita e legível em `ler`, e `ligacoes_de` ainda não a contém.
- [ ] **C3** `[dominio]` — Uma referência dentro dos `dados` gera ligação com o caminho do campo como papel, como em `docs/formato-do-registro.md`.
- [ ] **C4** `[dominio]` — Cada ligação traz o tipo, o instante e a sensibilidade do acontecimento.
- [ ] **C5** `[dominio]` — `frescor` da vizinhança dá, por partição, a posição e o instante do último acontecimento processado.
- [ ] **C6** `[persistencia]` — Depois de reabrir o ecossistema e a vizinhança, `ligacoes_de` devolve as mesmas ligações, e o atraso do leitor é 0.
- [ ] **C7** `[persistencia]` — Um acontecimento processado duas vezes (queda depois de gravar as ligações e antes de gravar a posição) não duplica ligações.
- [ ] **C8** `[dominio]` — Uma consulta filtrada por tipo devolve só ligações desse tipo.
- [ ] **C9** `[dominio]` — Uma consulta filtrada por período devolve só ligações com instante dentro dele, limites incluídos.
- [ ] **C10** `[performance]` — Numa entidade com 10.000 ligações, uma consulta por tipo e período que devolve 10 examina no máximo 11 ligações, contadas por `ligacoes_examinadas()`.
- [ ] **C11** `[persistencia]` — A posição do leitor da vizinhança só é gravada depois de as ligações do trecho estarem sincronizadas com o disco.
- [ ] **C12** `[dominio]` — `docs/formato-do-registro.md` descreve os arquivos da vizinhança.

## Contrato técnico
- `nucleo/src/vizinhanca.rs`. Leitor do fluxo com o nome `vizinhanca`.
- Arquivos em `<diretório>/vizinhanca/v<i>.jsonl`, uma ligação por linha. A ligação vai para a parte `i` da entidade citada, pelo mesmo CRC-32 da chave de agrupamento, para o sentido de volta morar com a entidade (ARQ 6).
- Em memória, por entidade e por tipo, as ligações em ordem de instante: o período é achado por busca binária.
- `Leitor` ganha `entregar` (avança em memória) e `confirmar` (grava a posição); `processar_pendentes` passa a ser os dois.

## Fora de escopo
- Ligações inferidas: entram pela spec 19, como acontecimentos de agente, e a vizinhança as indexa como qualquer outra.
- Vizinhança em camadas (só o recente em memória): a spec 22 trata as camadas.
- Filtro de propósito: é da consulta (spec 13); a vizinhança devolve a sensibilidade para ela filtrar.

## Plano
1. `nucleo/src/fluxo.rs`: `entregar` e `confirmar`.
2. `nucleo/src/vizinhanca.rs`: leitura dos arquivos ao abrir, sem duplicatas; processar; `ligacoes_de` com filtro; contador; frescor.
3. `nucleo/tests/vizinhanca.rs`: C1–C11.
4. `docs/formato-do-registro.md` (C12).

## Perguntas em aberto
