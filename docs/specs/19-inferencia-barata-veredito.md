# Veredito — 19-inferencia-barata

Base: a spec e `git diff 4ef10fc..1962861 -- nucleo/`. Os critérios foram julgados pela leitura do código e dos testes do diff. Os testes não foram executados.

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
- **C14** — atendido
- **C15** — atendido

## Porquê

- **C1**: `acrescentar_inferencia` (em `dominio.rs`) percorre todas as relações de todos os componentes e devolve `Err("... relação desconhecida ...")` quando uma não está em `self.relacoes`. É chamada por `de_json`. O teste `c1_chave_com_relacao_desconhecida_falha` cobre o caso.
- **C2**: `inferir` grava o tipo `entendimento` (ou uma variante por sensibilidade), criado por `tipo_interno` com a fonte `FONTE_DA_INFERENCIA` (`"inferencia"`). O autor é `AUTOR_DA_INFERENCIA` (`"agente:inferencia"`) e os papéis são `entendimento`, `a` e `b`, com `a < b`. Os candidatos vêm do índice por (chave, valor). Teste: `c2_...`.
- **C3**: os dados trazem `relacao = "mesma_que"`, `certeza = quantia(chave.certeza, "milesimos")`, `degrau` e `evidencia`. A evidência é formada pelas `origem` dos fatos, isto é, os `entrada.id` dos acontecimentos que deram os valores comparados. Ela é gravada como texto separado por vírgulas. O teste `c3_...` confere a evidência contra `origem_de` das duas entidades.
- **C4**: o único efeito dos tipos de entendimento é `situacao_do_entendimento` sobre o papel `entendimento`, e essa relação pertence a `inferencia`. As entidades `a` e `b` não recebem efeito. O teste `c4_...` confere que os efeitos tocam só a entidade do par.
- **C5**: `normalizar` mantém só os caracteres `is_alphanumeric` e passa tudo para minúsculas. A normalização vale só para `Degrau::Estrutura`, tanto no valor quanto no índice. Teste: `c5_...`, com `01310-100` e `01310100`.
- **C6**: `inferir` ordena as chaves por degrau (`Identificador < Estrutura`). Um par que já tem entendimento vivo de degrau menor ou igual não é entendido de novo. Todos os fatos do trecho entram antes de inferir, então a ordem dentro do trecho não muda o resultado. Testes: `c6_par_que_casa...` e `c6_ordem_dentro_do_trecho_nao_importa`, que esperam um entendimento só, do degrau `identificador`. Há uma ressalva. Se a estrutura casa num processamento e o identificador só casa num processamento posterior, o registro fica com dois acontecimentos de entendimento para o par: a geração 0, de estrutura, e a geração 1, de identificador. O estado vigente fica com um só, do identificador (teste `c6_identificador_que_chega_depois...`). A leitura adotada é que o par "casa nos dois" só a partir do segundo trecho, e aí gera um entendimento só.
- **C7**: `comparacoes` só é incrementado para os candidatos de `indice[(chave, valor)]`, sem contar a própria entidade. O teste `c7_...` usa 1.000 clientes de CPF distinto e um aluno que compartilha o CPF de um deles, e espera uma comparação. Com várias chaves, a mesma entidade pode ser contada uma vez por chave. O critério e o teste tratam de um valor só.
- **C8**: há duas proteções. Um par com entendimento vivo de degrau menor ou igual é pulado, e o acontecimento leva a chave de idempotência `<par>/<geração>`, como diz o contrato. A reavaliação usa `<par>/reavaliacao/<geração>`. O teste `c8_...` apaga a posição do leitor, reprocessa e espera um entendimento só.
- **C9**: o fato guarda a sensibilidade da entrada que deu o valor. O tipo escolhido é `entendimento_<s>` quando há exatamente uma sensibilidade diferente de `comum`. Com duas ou mais, o par é pulado, como manda o contrato. As variantes são criadas no domínio para cada sensibilidade declarada. O teste `c9_...` confere o tipo `entendimento_saude` com sensibilidade `saude`. A travessia com o propósito `atendimento` não alcança o aluno, e com `medico` alcança.
- **C10**: quando uma entidade muda, `reavaliar` recalcula a chave do entendimento para `a` e `b`. Se os valores deixaram de casar, grava `reavaliacao` com `situacao = a_reavaliar`, cujo efeito atribui `situacao_do_entendimento`. Teste: `c10_...`.
- **C11**: os autores do tipo `promocao` são as `autoridades`. O efeito do tipo atribui `promovido` à situação. Ao ler a promoção no fluxo, `acompanhar_promocao` marca o entendimento como promovido, e `mesma_que` percorre os entendimentos promovidos. Teste: `c11_...`.
- **C12**: a permissão de `promocao` lista só as autoridades, mais o agente quando há `promover_a_partir_de`. O teste `c12_...` confere que um autor fora da lista tem a escrita recusada (`!aceita()`) e que o grupo não se junta.
- **C13**: com `promover_a_partir_de`, o agente entra entre os autores de `promocao`. `inferir` grava uma `promocao` do agente quando `certeza >= limite`. Testes: `c13_...`, com exatamente uma promoção, de autor `agente:inferencia`, e o grupo junto, e `c13_promocao_automatica_vale_ja...`.
- **C14**: o tipo `compensacao_de_promocao` é escrito pelas autoridades e leva a situação a `desfeito`. `acompanhar_promocao` desmarca `promovido`, e `mesma_que` deixa de incluir `b`. O teste `c14_...` confere que o registro da inferência guarda, em ordem, `entendimento`, `promocao` e `compensacao_de_promocao`.
- **C15**: o estado (fatos e entendimentos) é gravado por troca atômica em `<dir>/inferencia/estado.json` antes de `leitor.confirmar()`. Ao abrir, o índice é reconstruído a partir do estado, e o leitor retoma da posição confirmada. No teste `c15_...`, depois de reabrir, `processar` lê uma entrada só e gera o entendimento com o cliente antigo.

## Execução como prova (ROTEIRO, decisão 5)

O primeiro veredito, em 35053aa, deu C6 como não atendido: uma estrutura que casava num trecho anterior ficava como entendimento do par. A correção está em 1962861. Os fatos de um trecho entram todos antes de inferir, e um identificador que casa depois gera nova geração do entendimento, que mantém a promoção. A promoção automática passa a valer em memória na hora. Este veredito é o segundo, sobre o código corrigido.

`cargo test -p nucleo --test inferencia`: `test result: ok. 18 passed; 0 failed`, com os testes acrescentados `c6_identificador_que_chega_depois_supera_a_estrutura`, `c6_ordem_dentro_do_trecho_nao_importa` e `c13_promocao_automatica_vale_ja_no_mesmo_processamento`. Workspace inteiro verde; `uv run pytest -q`: 72 passed.
