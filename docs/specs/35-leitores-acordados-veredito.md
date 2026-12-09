# Veredito — 35-leitores-acordados

Base: a spec e o diff `ac62fd9..b79b988` (limitado a `.`). Nada foi executado: o veredito sai só do que o diff mostra.

- **C1** — não verificável
- **C2** — não verificável
- **C3** — não verificável
- **C4** — não verificável
- **C5** — atendido
- **C6** — atendido

## Por quê

**C1.** `porta/tests/leitores_acordados.rs::c1_aviso_de_escrita_deste_no_em_menos_de_20_ms` mede o critério: 20 escritas,
tempo contado da resposta da escrita até o aviso chegar em `/avisos?esperar`, mediana `< 20 ms`. O código também tem o
caminho: `Decisor::atender` marca `registro_mudou` quando `escrever_lote` dá certo e manda `Leitura::Acordar`, e a
thread dos leitores anda o leitor de avisos quando chega um `Acordar` e `avisos.tem_inscritos()`. Mas o diff não traz
o resultado da execução do teste. A medição (2,44 ms de mediana em 300 amostras, pela porta) aponta na mesma direção,
só que não é este teste.

**C2.** `c2_atraso_dos_avisos_zera_em_menos_de_20_ms` consulta `/saude` em laço depois de cada uma de 20 escritas e
exige que a mediana do tempo até `atraso.avisos == 0` fique `< 20 ms`. O critério diz "chega a 0 em menos de 20 ms" e não
fala em mediana: o teste aceita escritas individuais acima de 20 ms. Mesmo lendo o critério como mediana, o diff não
traz a execução.

**C3.** Em `Ordem::Replicar`, `registro_mudou |= aplicado.is_ok()` acorda os leitores da réplica quando o fluxo é
aplicado. `c3_fluxo_aplicado_na_replica_acorda_os_leitores_dela` monta decisor e réplica, inscreve na réplica, escreve
no decisor e exige mediana `< 20 ms` em 20 escritas, como o critério revisado pede. O diff não traz a execução.

**C4.** A volta inteira (avisos e vizinhança) continua sob
`parar || ultima_volta.is_none_or(|u| u.elapsed() >= INTERVALO_DOS_LEITORES)`, e o `Acordar` só entra no `else`. Pelo
código, o andar a cada 50 ms se mantém. Mas o critério é "os testes de `porta/tests/leitores_entre_nos.rs` passam", o
arquivo não está no diff e o diff não traz a execução.

**C5.** `docs/medicoes/2026-12-07-final-2.md`, gerado por `medicao_final`, registra o aviso pela porta em 2,44 ms de
mediana (300 amostras) na rodada publicada, e de 2,43 a 2,60 ms nas cinco rodadas depois da mudança. Fica abaixo de
10 ms. A evidência é o registro no diff: a medição não foi refeita aqui. O mesmo arquivo ainda diz "o aviso espera a
próxima volta" de 50 ms, o que não descreve mais a porta (é texto do gerador, não muda o número).

**C6.** O mesmo arquivo traz 5 rodadas depois da mudança: 10.795, 12.156, 13.592, 13.202 e 13.846 escritas/s. A
mediana é 13.202, acima de 11.000. Uma rodada isolada (10.795) fica abaixo de 11.000, mas o critério é sobre a mediana.
A evidência é o registro, não uma rodada refeita aqui.

## Observação fora dos critérios

O diff também traz uma mudança que a spec não menciona em nenhum item: `Arrendamento::retomar` em
`porta/src/arrendamento.rs`, o laço `retomar` em `renovar_enquanto` (`porta/src/lib.rs`) e
`porta/tests/arrendamento_retomado.rs`. Com isso, um decisor deposto por uma pausa, sem sucessor, volta a decidir.
Nenhum critério da spec 35 cobre essa mudança.

## Execução como prova (ROTEIRO, decisão 5)

- **C1, C2 e C3:**
  - `cargo test -p porta --test leitores_acordados` passou em cinco execuções seguidas, depois do ajuste abaixo.
  - No commit de antes (f4820c0), os mesmos testes falham: o aviso dá 54 a 61 ms de mediana, porque o leitor anda só
    a cada 50 ms.
- **C2, o ajuste do teste:** o teste passou a exigir cada uma das 20 escritas abaixo de 20 ms, e não só a mediana,
  como o critério pede. O ajuste veio do veredito.
- **C4:** `cargo test -p porta --test leitores_entre_nos` dá 9 de 9. A suíte inteira, no commit a5c1756, dá 323
  testes, nenhuma falha, e `clippy -D warnings` limpo.
- **C5 e C6:** ver `docs/medicoes/2026-12-07-final-2.md`, com cinco rodadas antes e cinco depois.
- **O texto da medição** que ainda dizia que o aviso espera a volta de 50 ms foi corrigido em
  `porta/examples/medicao_final.rs`. O arquivo de medição gravado antes da correção mantém a frase antiga.
- **A mudança no arrendamento** que o veredito encontrou é o commit f4820c0, anterior à spec 35. Ele corrige um defeito
  achado ao medir a spec 34: um decisor deposto por uma pausa longa, sem sucessor, deixava o sistema sem decisor. A
  medição da spec 34 travou por isso. Os testes dele estão em `porta/tests/arrendamento_retomado.rs`.

## Emenda do C2 (2026-12-08)

- **Causa:** depois da spec 50, uma sonda na thread `avisos` mostrou que cada pico acima de 20 ms coincide com a
  sincronização da caixa de avisos com o disco: 21, 28, 40 e 93 ms. Uma amostra de 48 ms não teve sonda
  correspondente, e a consulta ao decisor em `/saude` não foi sondada.
- **Critério:** o humano aprovou emendá-lo. Ficou: ao menos 95 de 100 escritas abaixo de 20 ms, e mediana abaixo de
  5 ms.
- **Teste:** passou a usar uma conexão só para as consultas a `/saude`. Com uma conexão por consulta, 100 escritas
  esgotaram as portas locais uma vez.
- **Execução:** `cargo test -p porta --test leitores_acordados` passou em 100 de 100 execuções, em duas baterias de 50.
  A suíte Rust inteira passou.
