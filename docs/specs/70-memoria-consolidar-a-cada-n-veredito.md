# Veredito: 70-memoria-consolidar-a-cada-n

Repo avaliado: micelio. Branch `spec-70-consolidar-a-cada-n`, commit `b7a1423`. Verificador independente (agente em
contexto isolado, sem ter escrito o código), somente leitura. A suíte foi rodada por ele: 200 testes passam, 0 falham,
1 ignorado (já era ignorado em `tests/codex.rs`); `clippy` sem avisos; `fmt` sem diferenças. Não houve fuzz nem mutação.

## Critérios
- **C1, C2** — atendido. `consolidar.rs`: `as_u64().unwrap_or(0)`; a chave não é gravada quando vale 0.
  Testes: `c1_c2_a_cada_observacoes_so_vale_inteiro_nao_negativo`, `c1_c2_c13_…`; `configuracao_do_consolidador_mantida`
  segue verde.
- **C3** — atendido. `hook.rs` conta `UserPromptSubmit`, `PostToolUse` e `PreCompact`. `PreCompact` não é exercitado
  por nenhum teste.
- **C4, C5** — atendido. `c3_c4_c5_c7_c8_…` e o unitário `c4_c5_devida_so_com_n_observacoes_novas`.
- **C6** — atendido. `try_lock` em `progresso.rs` e `consolidar.rs`; `c6_c13_uma_consolidacao_por_sessao`. A corrida
  de dois hooks quase simultâneos não é testada, e a trava a cobre.
- **C7** — atendido. `c7_c12_falha_nao_derruba_…`, `c3_c4_c5_c7_c8_…` e o unitário `c7_…`.
- **C8** — atendido, com ressalva. O teste confirma que a segunda rodada não reenvia o texto da primeira. Nenhum teste
  verifica que o servidor recebe `desde = instante − 60000`; o filtro por `id` esconde um `desde` errado, e com
  margem 0 os testes seguiriam verdes.
- **C9** — atendido, com ressalva. Sem teste de página `alheia` com a sessão aberta.
- **C10** — atendido. `c10_a_sessao_do_executor_nao_conta_observacoes`.
- **C11** — atendido, com ressalva. A sessão consolidada antes da spec (sem `consolidado.json`) é tratada como não
  pendente (`unwrap_or(false)`); esse ramo não tem teste.
- **C12** — parcial. A leitura confirma que o hook só usa `eprintln` e sai com sucesso; não há teste de falha do
  `spawn` nem de que o evento foi gravado.
- **C13** — atendido. `c1_c2_c13_…` e `c6_c13_…`.
- **C14** — atendido pela leitura; teste fraco. `contagem` é `metadata().len()`, O(1). O teste fabrica o arquivo com
  10.000 bytes sem gravar observações no servidor: passaria mesmo se o hook varresse a sessão.
- **C15** — parcial. Servidor fora não dispara: testado. A drenagem da fila entrar na rodada seguinte: não testada.
- **C16** — atendido. `montar_pedido` termina em `sanear`, inclusive para os corpos das páginas anteriores.
- **C17** — parcial. `entradas_novas` está correta e coberta em unitário; falta o teste com instantes fabricados
  passando pelo servidor, e nada falsifica o valor da margem.

## Defeitos, do mais grave ao menos grave
Nenhum causa perda certa de dados, hook travado ou regressão de formato. Não bloqueiam instalar com o padrão `0`; com
`a_cada_observacoes` maior que 0, vale tratar 1 a 3 antes.
1. **Corte sobre travessia possivelmente truncada.** A travessia tem teto de 5 s e de 1.000.000 de acontecimentos, e o
   servidor devolve também `cortado` e `parcial` (`porta/src/lib.rs`). Se a resposta vier cortada, `Lidas.ate` é o
   maior `id` do que voltou e a rodada seguinte nunca revisita o que ficou de fora. Não verificado se o servidor trunca
   por prefixo de `id` ou por subconjunto. Mitigação: não gravar o corte quando `parcial` ou `cortado`.
2. **A rodada final do `SessionEnd` some se coincide com uma rodada em andamento.** O `consolidar` recebe `OCUPADA` e
   sai calado; as observações pós-corte só são consolidadas se alguém rodar `--pendentes`. Atraso, sem perda. Sem teste.
3. **Corrida do contador contra a gravação.** O `consolidado.contagem` guarda a contagem do hook, não o que foi lido.
   Um evento contado e ainda em entrega pode ficar fora, e sem nova observação o `SessionEnd` e `pendentes` consideram a
   sessão completa. Janela estreita. Sem teste.
4. **`tem_observacoes_novas() == None` tratado de dois jeitos.** No `SessionEnd`, `!= Some(false)` dispara; em
   `pendentes`, `unwrap_or(false)` considera completa. Com `consolidado.json` perdido numa sessão consolidada no meio,
   as observações pós-corte não voltam a ser pendentes, ao contrário do que o Contrato técnico diz.
5. **`em_andamento` toma a trava por um instante.** Um `memoria estado` ou um hook no instante em que o `consolidar`
   abre a trava pode dar `OCUPADA` espúrio. Janela de microssegundos.
6. **Mesmo sem configurar a opção, `consolidar --sessao X` repetido passa a ser incremental** (`consolidado.json` é
   sempre gravado) e não há como forçar a releitura completa depois de mudar o `consolidar.md`.
7. **`contagem` apagada ou reduzida atrasa o disparo** (`saturating_sub` dá 0 até passar a base e mais N). Sem pânico.
8. **Testes fracos:** C14, C17/C8 (margem), C15 (drenagem), C12 (falha do `spawn`), C9 (alheia com sessão aberta), regra
   (f) e `PreCompact`.

Prazo do hook, stdout e segurança: sem defeito achado. O novo código só faz `stat`, `open`, escrita de 1 byte e um
`spawn` depois de `entregar`; só usa `eprintln`; a trava tem `O_CLOEXEC`; o pedido incremental passa por `sanear`, e
`consolidado.json` e `contagem` não guardam texto de observação.

## Veredito final
**Homologável com ressalvas.** Nenhuma ressalva bloqueia instalar o binário com `a_cada_observacoes = 0`. Antes de ligar
`a_cada_observacoes` com N maior que 0, tratar os defeitos 1 a 3 ou aceitá-los de forma explícita.
