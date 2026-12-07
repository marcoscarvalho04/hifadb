# Veredito — 38-mover-particao

Base: spec `docs/specs/38-mover-particao.md` e o diff `9b40670..9b00a77` (só leitura; os testes não foram executados).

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
- **C14** — não verificável

## Por quê

**C1** — `POST /mover` chama `so_nos(&quem)?`, que devolve 403 ("rota dos nós") para `Quem::Participante`. O teste
`c1_mover_so_com_o_token_dos_nos` manda o token de um participante (`t-emissor`), espera 403 e confere que o mapa segue
na versão 0. Um token que não é de nó nem de participante passa por `autenticar`, que fica fora do diff. Por isso o 403
só está demonstrado para o token de um participante.

**C2** — O destino abre a partição (`Ordem::Receber`, que a põe em `recebendo`). O puxador traz o fluxo da origem
(`/fluxo?...&mudanca=1`) e o aplica com `Ordem::Replicar`, que o decisor aceita quando todas as entradas são de partições
em `recebendo`. O mapa novo só vale depois que `copia >= total` com a partição congelada. O teste
`c2_b_tem_as_entradas_de_a_nas_mesmas_posicoes` compara o fluxo inteiro de B com o de A (20 entradas, ids iguais).

**C3** — Com `Ordem::Adotar`, B tira a partição de `recebendo` e passa a decidi-la sobre o total copiado. O teste `c3_...`
confere que a escrita seguinte tem a posição `ultima + 1` e que o fluxo em B tem 6 entradas.

**C4** — `mudando()` só tira do lote as escritas cuja partição está congelada, em `recebendo` ou fechada. As outras
partições seguem no lote. O teste `c4_...` põe um escritor na outra partição do banco durante `POST /mover` e exige 200
em todas as respostas.

**C5** — Fora do congelamento, a partição aceita escritas e o puxador as copia. Congelada, ela responde 503 (`INDISPONIVEL`).
Depois do mapa novo, a escrita é levada a B. Se B ainda tem o mapa velho, o 421 com `versao_do_mapa` leva A a mandar o
mapa (`reconciliar_mapa` → `mandar_mapa`) e a escrita é repetida uma vez. O teste `c5_...` exige:
- toda resposta 200 ou 503;
- os 503 numa janela de menos de 1 s;
- todo id aceito com 200 presente no fluxo de B.

**C6** — Em A, depois do mapa novo, `decidir_nos_donos_com` agrupa a escrita pelo dono novo (B) e a leva até lá. O teste
`c6_...` confere que a escrita mandada a A é aceita e que o id dela é o último do fluxo de B.

**C7** — C, com o mapa de versão 0, leva a escrita a A. A responde 421 com `versao_do_mapa: 1`. C busca `GET /mapa`,
adota o mapa (`reconciliar_mapa`) e repete uma vez no dono novo. O teste `c7_...` sobe C depois da mudança, ainda na
versão 0. Ele confere que a escrita chega ao fim do fluxo de B e que `GET /mapa` em C dá a versão 1.

A repetição depende de `levar_lote` passar por `levar`, que é quem marca `mapa_reconciliado`. `levar_lote` fica fora do
diff, mas o `match` novo em `decidir_nos_donos_com` só faz sentido com essa marca, e o teste cobre esse caminho.

**C8** — `Vigente::adotar` grava `<diretorio>/mapa.json` de forma atômica. Ao subir, `Vigente::abrir` usa o arquivo se a
versão dele é maior, e o decisor abre as partições por `mapa.atual().locais()`. O teste `c8_...` reabre A e B e confere:
- versão 1 nos dois;
- a partição no mapa de B;
- o fluxo de B igual ao de antes;
- A, reiniciado, leva uma escrita a B.

**C9** — `Vigente::adotar` devolve `None` quando `versao <= atual.versao`, sem gravar nem trocar nada, e a rota responde 409.
O teste `c9_...` manda as versões 0 e 1 a um nó na versão 1 e confere 409 e o mapa igual ao de antes.

**C10** — Em `mover` estão as quatro recusas:
- uma partição de outro nó: 409;
- um nó de destino fora do mapa: 400;
- o cartório (`FONTE_DO_CARTORIO`): 400;
- origem ou destino com réplica: 400.

Todas acontecem antes de qualquer `/receber` ou congelamento. O teste `c10_...` cobre os quatro casos com destino com
réplica e um caso separado com origem com réplica. Depois de cada um, `nada_mudou` confere a versão 0 do mapa e que A
segue aceitando escritas na partição.

**C11** — Com o destino parado, `receber(false)` falha em `chamar_no` e `mover` responde 503 antes de congelar. Se o
destino responde mas não alcança a origem em `PRAZO_DA_MUDANCA` (30 s), `alcancou` dá 503. Nesse caso a partição é
descongelada e o destino recebe `cancelar: true`. O teste `c11_...` sobe só A, com B no mapa. Ele confere o 503, a versão
0 e uma escrita aceita em A na partição. O caso do prazo de 30 s esgotado com o destino de pé não tem teste.

**C12** — O guarda de `Ordem::Replicar` recusa quando o processo decide e alguma entrada não é de partição em `recebendo`.
O teste unitário `spec38_c12_aplica_so_o_fluxo_da_particao_que_recebe` mostra o destino aplicando o fluxo enquanto recebe.
Depois de `Adotar`, o mesmo fluxo é recusado ("decide agora").

**C13** — `andar_prazos` usa `processar_prazos_exceto`, que deixa de fora as partições em `recebendo` e as congeladas. A
partição que saiu é fechada por `Adotar`/`fechar_particao` e some de `particoes`. O teste unitário
`spec38_c13_prazos_so_onde_a_particao_e_decidida` usa uma reserva que vence em 300 ms. Ele confere que, depois de 700 ms,
nem a origem congelada nem o destino que recebia expiraram a reserva. Depois do mapa novo, só o destino a expira, uma vez,
e a origem não tem mais a partição.

**C14** — O diff não altera `porta/tests/entre_nos.rs`, `nos.rs`, `leitores_entre_nos.rs` nem `replica_entre_nos.rs`.
Mas mexe no código que eles usam: o mapa passa a ser `Vigente`, `chamar_no` muda, e há o 421 com versão e o guarda de
`Replicar`. Saber se esses testes passam pede rodá-los, e isso não foi feito.

## Execução como prova (ROTEIRO, decisão 5)

- **C14** — atendido por execução, no commit 9b00a77:
  `entre_nos` 12/12, `nos` 15/15, `leitores_entre_nos` 9/9, `replica_entre_nos` 11/11.
- **C1–C13** — os testes executados passam:
  - `mover_particao` 11/11, rodado três vezes seguidas sem falha;
  - `decisor::testes::spec38_c12_*` e `spec38_c13_*` 2/2.
- **Suíte completa** — `cargo test --workspace --no-fail-fast`: 342 passaram, 0 falharam.
  - Numa rodada anterior, `leitores_acordados` C2 (spec 35, limite de 20 ms) falhou uma vez, com um `docker build` da rodada da spec 37 ocupando a CPU.
  - Isolado, esse teste passou três vezes.
- **Ressalva do C1** — um token desconhecido recebe 401 ("participante não identificado") em toda rota, antes e depois desta spec.
  - O 403 vale para um token conhecido que não é o dos nós; é o caso que o teste c1 cobre.
- **Ressalva do C11** — o teste cobre o destino parado, que é o caso que o critério nomeia.
  - O destino que responde e não alcança em 30 s segue o mesmo caminho de falha (descongela e cancela), sem teste próprio.
- **Defeitos achados na execução, antes do commit e já corrigidos:**
  - `Receber` marcava como "recebendo" uma partição já decidida aqui.
  - Um `/fluxo?esperar` estacionado, ou uma leitura ou escrita que chega depois de a partição sair, fazia o decisor entrar em pânico ou falhar o lote inteiro. Agora responde 503 ("a partição não é mais deste nó; repita").
- **Hashes** — depois do rebase sobre `metas`, o commit 9b00a77 virou 317856c, com o mesmo conteúdo.
- **Vazão local** — o decisor passou a conferir a partição de cada escrita. `medicao_final`, em execuções intercaladas sem outra carga, escritas/s:
  - antes (9b40670): 12458, 13751, 12651 — mediana 12651;
  - depois (9b00a77): 13344, 13574, 11238 — mediana 13344.
  - A diferença fica dentro do ruído desta máquina (11,8k a 13,8k).
