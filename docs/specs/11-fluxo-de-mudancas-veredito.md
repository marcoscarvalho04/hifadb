# Veredito — 11-fluxo-de-mudancas

Base: `docs/specs/11-fluxo-de-mudancas.md` e `git diff 4af0e59..aedec61 -- .`. Nada foi executado; o veredito vem da leitura do diff.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — atendido

## Porquê

**C1.** `processar_pendentes` percorre `eco.particoes()` e, em cada partição, entrega o que `Particao::trecho` devolve. `Segmentos::trecho` lê primeiro os fechados, na ordem de `fechados`, e depois o aberto, pulando as entradas até `posicao`. O teste `c1_entradas_na_ordem_do_registro` espera `banco/p0/1..5` nessa ordem.

**C2.** Depois de tratar, `processar_pendentes` chama `gravar` quando `tratadas > 0`. `Leitor::abrir` lê `leitores/<nome>.json` e refaz as marcas. O teste `c2_reaberto_continua_de_onde_parou` lê 1–3, escreve 4–5, chama `mundo.reiniciar()`, reabre o leitor e espera só 4–5.

**C3.** Sem arquivo de posições (`NotFound`), as marcas ficam vazias, e a marca padrão tem `posicao` 0. Com isso, `trecho(0, …)` passa por todos os fechados que cobrem o trecho. O teste `c3_…` usa segmentos de 3 entradas e 8 escritas, e espera 1–8.

**C4.** Quando o leitor é novo (marcas vazias), `abrir_desde_o_fim` põe em cada partição existente uma marca com `posicao = particao.total()` e grava. Uma partição que surge depois começa em 0, e tudo nela é posterior à abertura. O teste `c4_…` escreve 1, abre desde o fim, escreve 2 e espera só a 2.

**C5.** `trecho(posicao, maximo)` limita cada partição com `take(faltam)`, onde `faltam = maximo - entradas.len()`. Como a marca avança uma entrada por vez, a chamada seguinte continua de onde a anterior parou. O teste `c5_maximo_por_chamada` (segmentos de 3, 7 escritas) espera 1–4 com máximo 4 e depois 5–7.

**C6.** Quando `tratar` falha, o laço sai (`break 'particoes`) antes de avançar a marca daquela entrada. As tratadas antes dela são gravadas, e o erro volta ao chamador. O teste `c6_…` falha na `banco/p0/3`, reabre o leitor do disco e espera 3–4.

**C7.** O leitor não participa da escrita: nenhuma chamada de `fluxo.rs` passa pelo caminho de escrita da partição. `atraso` soma `total - posicao` por partição. O teste `c7_…` abre desde o fim, confere que cada uma das 1.000 escritas é `aceita()` e espera `atraso == 1000`.

**C8.** `frescor()` devolve o mapa `(fonte, índice) → Marca { posicao, instante }`, e `instante` é atualizado com o de cada entrada tratada. O teste `c8_frescor_por_particao` espera `(2, Some(instante da última))`.

**C9.** `gravar` usa `gravar_atomicamente`, de `segmentos.rs`. Essa função já existia e não aparece no diff. `docs/formato-do-registro.md` diz que ela grava um temporário `.tmp` e depois troca o nome. `abrir` só lê `<nome>.json`, então nenhum temporário é lido como posição. O teste `c9_…` deixa um `atomico.tmp` truncado, reabre e espera a posição 3 e um `atomico.json` válido. Ressalva: a atomicidade da troca vem dessa função pré-existente, e não dá para confirmá-la só por este diff.

**C10.** `Segmentos::trecho` filtra os fechados com `f.ultima() > posicao && f.primeira <= posicao + maximo` e soma 1 a `segmentos_lidos` para cada arquivo que lê. Em `trecho(3, 2)` com segmentos de 3, só passa o segmento 4–6: o 1–3 cai porque `ultima` é 3, e o 7–9 porque `primeira` é 7 > 5. O teste `c10_…` espera as entradas 4–5 e um aumento de exatamente 1 em `segmentos_lidos`.

**C11.** Cada nome tem seu próprio arquivo (`leitores/<nome>.json`) e suas próprias `marcas`. O teste `c11_leitores_independentes` faz o leitor `a` ler tudo e espera que `b` receba 1–3.

**C12.** `nome_valido` recusa o nome vazio e qualquer caractere fora de `a-z` ASCII, `0-9`, `-` e `_`. `abrir` devolve `InvalidInput` antes de montar o caminho, e `abrir_desde_o_fim` passa por `abrir`. O teste `c12_…` cobre `../fora`, `a/b`, `Maiuscula`, o nome vazio e `com espaço`.

**C13.** `docs/formato-do-registro.md` ganhou a seção "Posição de um leitor do fluxo", com o caminho, a troca atômica, os nomes aceitos, um exemplo de JSON e o significado de `posicao`, de `instante` (inclusive `null`) e de uma partição ausente. O texto bate com as structs `Arquivo` e `Posicao` de `fluxo.rs`.

## Execução como prova (ROTEIRO, decisão 5)

`cargo test` em `nucleo/`: os 12 testes de `tests/fluxo.rs` passam, entre eles o de C9.
