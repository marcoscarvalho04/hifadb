# 70-memoria-consolidar-a-cada-n

## Intenção
A consolidação acontece sozinha durante a sessão, a cada N observações novas, em segundo plano, sem encerrar a sessão e
sem o humano pedir. Quem usa a memória como padrão não precisa lembrar de atualizá-la, e o fim da sessão não acumula
tudo de uma vez.

## Depende de
66-memoria-consolidar

## O que já se sabe (lido no código e medido)
- Hoje o único disparo automático é o `SessionEnd`, com `consolidar.automatico` (`hook.rs`, spec 66 C11).
- `memoria consolidar --sessao <id>` já roda com a sessão aberta: exige só o fato `projeto` da sessão e que ela não
  esteja esquecida. Medido em 2026-12-14, com 124 observações: cerca de 19 s e 4 páginas gravadas.
- Reconsolidar é seguro: página do consolidador com o mesmo corpo fica `inalterada`; página de outro autor é `alheia` e
  não é sobrescrita (spec 66 C8).
- **O que é uma observação** (`captura.rs`, `aplicar`): cada `UserPromptSubmit`, `PostToolUse` e `PreCompact` grava um
  evento `observacao_registrada` com o texto no cofre. `SessionStart` e `SessionEnd` não são observações.
- **Onde a contagem existe hoje:** `memoria estado` soma as observações de todas as sessões (`main.rs`). A contagem por
  sessão no servidor só sai de uma travessia dos eventos da sessão, que é o que `consolidar` faz (`atravessar`) e lê o
  cofre de cada uma. Isso é O(n) e não cabe no prazo do hook (`PRAZO_DO_PROCESSO` de 1,5 s).
- **O que o hook já faz em disco:** `Anotacoes` (`resumo.rs`) acrescenta uma linha por evento a
  `<dir>/sessoes/<id>/anotacoes.jsonl`, em modo de acréscimo, sem passar pelo servidor. Mas só anota prompt, arquivo
  editado e comando, não toda observação, então não serve como contador.
- **Armadilha achada na leitura:** `consolidar::pendentes` exclui qualquer sessão com `consolidada_em`. Uma sessão
  consolidada no meio nunca voltaria a ser pendente depois de encerrada, e as observações posteriores ao último corte
  ficariam de fora (C11).
- O pedido ao executor leva todas as observações da sessão e lê o cofre de cada uma a cada rodada, então o custo
  cresce a cada disparo (C8). A travessia que o `consolidar` faz tem teto de 5 s (`tempo_ms`) e de 1.000.000 de
  acontecimentos (`cliente.rs`): uma sessão longa pode estourar o tempo antes de estourar o executor.
- **O instante é do servidor, não do evento.** O `Acontecimento` que o hook manda não tem instante; a `Entrada` recebe
  `instante: relogio()` quando o servidor a grava (`nucleo/src/particao.rs`). Um evento que esperou na fila (servidor
  fora) é gravado só na drenagem, com o instante dessa hora, e entra na rodada seguinte, sem ser pulado.
- **O relógio é o de parede e não é monotônico.** O servidor liga `SystemTime::now()` em milissegundos
  (`porta/src/decisor.rs`, função `relogio`, passada a `Ecossistema::abrir_parte`). A partição só guarda o maior
  instante visto (`ultimo_instante = max(...)`, `particao.rs`); ela não corrige o instante de uma entrada nova. Um
  ajuste do relógio para trás dá a uma observação nova um instante menor que o de uma anterior, e duas no mesmo
  milissegundo têm o mesmo instante.
- **Confirmado em chamada real (2026-12-14, sessão aberta, 153 observações):** o `detalhe` do `/atravessar` traz o `id`
  de cada entrada (`memoria/p0/<n>`), únicos e crescentes com o instante, numa partição só (`p0`). Com `desde` igual ao
  instante máximo menos 60 s, voltaram 5 das 153; menos 600 s, 32. O filtro funciona no servidor.
- **O `/atravessar` aceita `desde`/`ate`** (instante, limites incluídos): o filtro de período se aplica às ligações
  (`nucleo/src/consulta.rs`), então o pedido incremental pode pedir só as observações novas ao servidor, em vez de trazer
  tudo e filtrar depois. Não medi o custo.
- **Cada `Entrada` tem `id` sequencial na partição** (`fonte/p<i>/<n>`, `particao.rs`), e a configuração atual tem uma
  partição só.

## Critérios
- [ ] **C1** `[dominio]` — `consolidar.a_cada_observacoes` é um inteiro em `configuracao.json`. O padrão do código é
  `0`, que desliga o disparo periódico, e nada muda para quem não configurar.
- [ ] **C2** `[confiabilidade]` — Um valor que não é inteiro maior ou igual a 0 (`-1`, `"abc"`, `1.5`) é tratado como
  `0`, e `memoria estado` mostra o valor efetivo.
- [ ] **C3** `[dominio]` — Conta uma observação por `UserPromptSubmit`, `PostToolUse` e `PreCompact`. `SessionStart` e
  `SessionEnd` não contam. Só conta o que o servidor aceitou: o evento que foi para a fila conta quando a fila drena.
  Se o servidor cortar a travessia (`interrompida` ou `acontecimentos_cortados`), o corte não avança.
- [ ] **C4** `[dominio]` — Com N maior que 0, quando a sessão acumula N observações desde o último corte (ou desde o
  início, se nunca foi consolidada), o hook dispara `memoria consolidar --sessao <id>` em segundo plano, em processo
  destacado, sem passar do prazo atual do hook.
- [ ] **C5** `[dominio]` — Com N−1 observações novas, nada é disparado.
- [ ] **C6** `[confiabilidade]` — Nunca há duas consolidações da mesma sessão ao mesmo tempo: com uma em andamento, o
  disparo seguinte não sobe outro processo. Teste com executor falso que demora mais que o intervalo entre dois
  eventos.
- [ ] **C7** `[dominio]` — Depois de uma consolidação bem-sucedida, a contagem recomeça do corte dela. Depois de uma
  falha, a nova tentativa só vem com mais N observações, para a falha não virar repetição a cada evento.
- [ ] **C8** `[dominio]` — O pedido de uma rodada leva só as observações novas desde a última consolidação, mais os
  corpos das páginas que o consolidador já gravou a partir da sessão. O corte guarda o instante **e o `id` sequencial**
  da observação mais nova incluída (e não o fim da rodada). O servidor recebe `desde` igual ao instante do corte menos
  uma margem fixa de 60 s (para o relógio que volta, C17); o `consolidar` descarta do resultado as de `id` igual ou
  menor ao do corte, na mesma partição. Com a margem, as observações já consolidadas dentro dela voltam do servidor
  mas não entram no pedido. O teste usa um executor falso que guarda o stdin e é lento: o da segunda rodada não
  contém o texto das observações da primeira e contém a que chegou durante a primeira.
- [ ] **C9** `[dominio]` — Consolidar a mesma sessão várias vezes não cria páginas repetidas e não sobrescreve página de
  outro autor, como em spec 66 C8, agora com a sessão aberta.
- [ ] **C10** `[confiabilidade]` — A consolidação disparada pelo hook roda com `MEMORIA_DESLIGADA=1`: ela não gera
  observações nem dispara outra consolidação.
- [ ] **C11** `[dominio]` — Uma sessão encerrada que já foi consolidada no meio, mas tem observações posteriores ao
  corte, volta a ser pendente: `memoria consolidar --pendentes` a inclui. Sem observações novas, não é pendente. No
  `SessionEnd`, com `consolidar.automatico = true`, a rodada final só é disparada se há observações novas.
  Uma sessão consolidada antes desta spec, sem o progresso local (`consolidado.json`), não volta a ser pendente: sem
  corte não há como saber o que é novo (regra deliberada; o `SessionEnd` já a trata como "nunca consolidada" e roda).
  A rodada final espera a rodada em andamento da sessão (`--esperar`) em vez de sumir; a periódica só pula.
- [ ] **C12** `[confiabilidade]` — Uma falha do disparo ou da consolidação não derruba o hook: ele sai com código 0, a
  falha vai para `ultima_falha` com o id da sessão, e o evento é gravado normalmente.
- [ ] **C13** `[observabilidade]` — `memoria estado` mostra `consolidacao.em_andamento` (quantas sessões têm uma
  consolidação rodando) e `consolidacao.a_cada_observacoes`.
- [ ] **C14** `[performance]` — Contar as observações novas não consulta o servidor nem varre a sessão: com 10.000
  observações gravadas, o hook continua dentro do prazo atual.
- [ ] **C15** `[confiabilidade]` — Com o servidor fora e o evento na fila, o hook não dispara consolidação. Quando a fila
  é drenada, as observações gravadas depois do corte entram na rodada seguinte, mesmo tendo sido geradas antes.
- [ ] **C16** `[privacidade]` — O texto da rodada incremental passa pelo saneador antes de ir ao executor, como em spec
  66 C9.

- [ ] **C17** `[confiabilidade]` — Se o relógio do servidor volta (uma observação nova com instante menor que o do
  corte), ela entra na rodada seguinte e não é pulada. Teste com instantes fabricados nos fixtures da sessão, dentro e
  fora da margem de 60 s; fora dela, o limite é conhecido e documentado (ver "Fora de escopo").

## Contrato técnico
- **Contador local, fora do servidor.** O hook acrescenta 1 byte por observação a um arquivo da sessão, como `Anotacoes`
  já faz com as linhas (`acrescentar`: uma escrita em modo de acréscimo, segura entre processos). A contagem é o
  tamanho do arquivo, em O(1). Um segundo arquivo guarda a contagem no início da última rodada bem-sucedida. Sessões
  abertas antes desta spec começam em 0 e disparam depois de N observações novas.
- **O corte do pedido não é a contagem.** A contagem local só decide *quando* disparar. O corte do que entra no pedido
  é o instante e o `id` da observação mais nova incluída. **Implementado em arquivo local, e não no fato
  `sessao_consolidada`:** `<dir>/sessoes/<id>/consolidado.json` guarda `instante`, `id`, a contagem do hook quando a
  rodada começou e os caminhos das páginas que o consolidador deixou. Mudar o fato exigiria versionar o `dominio.json`
  de um registro imutável. Se o arquivo se perde, a rodada seguinte lê a sessão inteira: custa mais, e não perde nada.
- **Arquivos por sessão** (`memoria/src/progresso.rs`): `contagem` (1 byte por observação), `tentativa` (a contagem do
  último disparo, escrita pelo hook), `consolidado.json` e `consolidando` (a trava).
- **Trava por sessão:** `File::try_lock` num arquivo da sessão, liberada quando o processo termina ou morre, como a do
  servidor (`servidor.rs`). Quem toma a trava é o próprio `consolidar`, então vale também para a chamada à mão; o hook
  só olha se está livre antes de disparar. Uma trava presa por um processo morto não pode bloquear a sessão para sempre.
- **Onde:** o disparo fica em `hook.rs`, no ponto onde hoje o `SessionEnd` dispara; o pedido incremental, a trava e a
  regra de pendentes ficam em `consolidar.rs`; a leitura de `a_cada_observacoes` e o `estado`, em `diretorio.rs` e
  `main.rs`.
- **Testes sem modelo:** executor falso no PATH do teste, como em spec 66, com variantes lenta, inválida e que guarda o
  stdin.
- **Independência do `automatico`:** `a_cada_observacoes` vale sozinho; `automatico` continua mandando só no
  `SessionEnd` (C11).

## Fora de escopo
- Consolidar por tempo ocioso ou por turno (`Stop`).
- Mudar o formato da resposta do executor ou os tipos de página.
- Reescrever páginas de outros autores.
- Corrigir o relógio do servidor para ser monotônico: é mudança no núcleo, maior que esta spec. Um retrocesso do
  relógio maior que 60 s pode pular observações; a margem é a mitigação desta spec, não uma garantia.
- Mudar a configuração de quem usa: o valor 40 é do Marcos e vai em `configuracao.json` depois da implementação, não
  no código.

## Plano
1. `memoria/src/resumo.rs` (ou módulo novo): o contador local e o arquivo de progresso.
2. `memoria/src/consolidar.rs`: pedido incremental, `ate_instante`, trava por sessão e a regra de pendentes (C11).
3. `memoria/src/hook.rs`: o disparo periódico e a regra do `SessionEnd`.
4. `memoria/src/diretorio.rs` e `memoria/src/main.rs`: `a_cada_observacoes` (C1, C2) e o `estado` (C13).
5. `memoria/tests/consolidar.rs` e `memoria/tests/captura.rs`: C3 a C16 com o executor falso.
6. `docs/ROTEIRO.md`: a linha da spec 70.

## Ajustes depois do veredito (2026-12-14)
- Corte não avança sobre travessia cortada pelo servidor; a rodada final espera a em andamento; a contagem só vale
  depois da entrega ao servidor, e a fila drenada conta; `travar` tenta 3 vezes antes de dar ocupada.
- `memoria consolidar --sessao <id> --tudo` ignora o corte e relê a sessão inteira (a repetida, sem ele, é incremental).
- `--esperar` é opção interna do disparo do `SessionEnd`.
- O disparo corre mais rápido que o índice: a observação que disparou a rodada pode não estar na leitura dela e entra na
  seguinte (o `id` passa do corte). Não se perde e não se repete; o teste C4 afirma isso, não que ela esteja na primeira.

## Decisões do Marcos (2026-12-14)
- O padrão do código é `0`: só consolida no fim. O valor dele é **40**.
- Contam todas as observações que o `estado` soma (C3).
- O pedido incremental entra na primeira versão (C8).
- A contagem foi lida no código, não suposta (seção "O que já se sabe").
- Contador local de 1 byte por observação, como proposto (Contrato técnico).
- O corte do pedido é pelo instante do servidor com o filtro `desde`, como proposto (C8).

## Perguntas em aberto
- **O custo do `desde` no servidor** (continua aberto depois da implementação). O filtro devolve só as entradas do período (5 de 153), mas não medi o tempo da
  chamada nem li se a travessia ainda percorre as ligações fora do período. Medir com uma sessão longa antes de fechar
  C14.
- **A margem de 60 s.** É um palpite sobre o tamanho de um ajuste de relógio comum; ajustar se houver dado melhor.
- **Mais de uma partição.** A configuração atual tem uma (`p0`). C8 compara o `id` só dentro da mesma partição; se o
  `memoria` passar a ter mais, o corte precisa guardar um `id` por partição.
