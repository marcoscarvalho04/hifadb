# Veredito — 33-replica-entre-maquinas

Base: a spec e o diff `638a028..HEAD`. Nada foi executado; o julgamento vem do código, dos testes e do arquivo da rodada que estão no diff.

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
- **C15** — não verificável

## Por quê

**C1.** `ConfiguracaoDeArrendamento` tem `diretorio: Option<PathBuf>` e `gcs: Option<ConfiguracaoDoGcs>` (`balde`, `prefixo`). `Candidata::nova` aceita só `(Some, None)` ou `(None, Some)` e devolve `InvalidInput` nos outros casos. `Porta::iniciar` chama `Candidata::nova` antes de tomar a época, então a porta recusa na partida. O teste `c1_diretorio_e_gcs_juntos_ou_nenhum_sao_recusados` confere os dois casos com `Porta::iniciar` e o tipo `InvalidInput`.

**C2.** `Gcs::criar` envia com `ifGenerationMatch=0`, e o 412 vira `Ok(None)`. O teste `c2_so_uma_candidata_toma_a_epoca` põe quatro threads a disputar a época 1 contra o GCS falso, que responde 412 quando a geração não bate, e exige uma única vencedora.

**C3.** `renovar` chama `superado()` antes e depois de regravar. `superado()` lista o prefixo (`maior()`) e devolve `true` se há uma época maior; nesse caso `renovar` devolve `Ok(false)` e `renovar_enquanto` zera `pode_decidir_ate`. O teste `c3_epoca_maior_depoe_quem_renova` cobre o caso.

**C4.** `renovar` regrava com `ifGenerationMatch=<geração guardada>`, e o 412 vira `Ok(None)`, o que dá `Ok(false)`. A geração vem da resposta da criação e de cada regravação. O teste `c4_geracao_mudada_depoe_quem_renova` muda a geração por fora e confere a deposição.

**C5.** Em `renovar_enquanto`, um `Err` (transporte ou status que não é 412, inclusive 5xx) só gera um log: `pode_decidir_ate` fica com a validade anterior e o laço tenta de novo na volta seguinte. Só `Ok(false)` depõe. O teste `c5_falha_passageira_ao_renovar_nao_depoe` deixa o GCS respondendo 503 por 1,5 s, confere que uma escrita é aceita dentro da validade e que outra é aceita depois de o GCS voltar.

**C6.** Em `replicar`, a réplica só assume se `mais_alta()` der `Ok(Some(_))` e `tomar_se_livre()` der `Ok(Some(_))`. Com o GCS fora, os dois dão `Err`, e ela não assume. O teste `c6_sem_o_gcs_a_replica_nao_assume` para o decisor com o GCS fora, espera 1,5 arrendamento e confere que a réplica não decide; com o GCS de volta, confere que ela assume.

**C7.** `Gcs::token` pede o token a `{metadados}/computeMetadata/v1/instance/service-accounts/default/token` com `Metadata-Flavor: Google`; o padrão de `metadados` é `http://metadata.google.internal`. O token é guardado até `expires_in − 60 s` (`FOLGA_DO_TOKEN`). O teste `c7_token_reusado_ate_60_s_antes_de_vencer` confere que um token de 3600 s serve para três usos com uma única busca e que um de 30 s é buscado a cada uso.

**C8.** `nuvem/main.tf` cria `google_storage_bucket.arrendamento` e acrescenta `no-b-replica` a `local.nos`, de onde sai uma VM por entrada. As configurações de `no-b` e `no-b-replica` vêm de `implantacao/config/no-b-com-replica.json` e `no-b-replica.json`, com `arrendamento` trocado por `{gcs = {balde, prefixo = "no-b"}, duracao_ms = 6000, dono}`. O `merge` substitui a chave inteira, então não sobra `diretorio`. `rodar.py` sobe tudo isso pelo Terraform e passa a anunciar 5 VMs e um balde.

**C9.** O papel `roles/storage.objectAdmin` vem de um `google_storage_bucket_iam_member` no balde. O diff não acrescenta nenhum papel de Storage no projeto.

**C10.** A testadora roda com `--troca b` e manda a marca `DESLIGUE` para a porta serial. Ao ler a marca, `rodar.py` executa `gcloud compute instances stop no-b`. Depois a testadora repete a escrita para `banco/p1` no nó de entrada até ela ser aceita, e sai com erro se não houver aceite em 2 min. `docs/medicoes/2026-12-06-nuvem-3.md` registra a primeira escrita aceita pelo nó a depois do desligamento.

**C11.** O arquivo da rodada traz "Do nó b parar de responder à primeira escrita aceita | **6.1 s**". O valor vem de `aceita.duration_since(parou)`, em que `parou` é o primeiro `/saude` sem 200 do nó b.

**C12.** O arquivo traz "Valores de antes do desligamento lidos pelo nó a | 3 de 3". O código lê cada uma das três escritas aceitas antes do desligamento, pelo nó de entrada, e compara o valor com o que foi escrito.

**C13.** O arquivo traz "Posição da primeira escrita depois da troca | 2704 (a última antes: 2703; seguinte: sim)". O código compara `posicao(id) == ultima + 1` e sai com código 2 se a conferência falhar.

**C14.** O arquivo traz 13.74 ms de mediana e 18.09 ms de p99 para a escrita isolada mandada ao nó dono, numa rodada em que o rótulo diz que o nó B exige a cópia na réplica em outra VM. Que essa escrita vai para `banco/p1`, a partição de B, vem do comentário do diff ("O primeiro cartão de banco/p1 é o da escrita isolada"). A linha da tabela diz "o nó dono", e não nomeia B.

**C15.** O diff mostra `force_destroy = true` no balde, mas não traz o caminho do `terraform destroy` em `rodar.py`, nem a garantia de que ele roda quando a rodada falha (por exemplo, se o `gcloud ... stop` levantar uma exceção). Também não há registro de `terraform state list` vazio depois desta rodada. A frase "criadas para a rodada e derrubadas no fim" é texto fixo do gerador, e não serve de prova.

## Execução como prova (ROTEIRO, decisão 5)

- **C15:** `nuvem/rodar.py` roda o `terraform destroy` num `finally`, desde a spec 31, e depois confere
  `terraform state list`. Houve três rodadas nesta spec, e as três terminaram com `Destroy complete! Resources: 17
  destroyed.` e `estado vazio: nada ficou no ar`. Duas delas falharam e serviram de prova do destroy na falha:
  - **Rodadas 1 e 2:** a medição saiu com 101. Na rodada 2, a saída dos nós mostrou a causa: o GCS respondeu 429 à
    renovação. Ele aceita uma gravação por segundo no mesmo objeto, e a renovação regravava a cada 500 ms.
    - A correção:
      - o GCS passou a exigir uma duração mínima de 4 s;
      - a nuvem passou a usar 6 s;
      - a renovação começa ao tomar a época;
      - a réplica olha a época a cada intervalo, e não a cada volta.
    - Essas mudanças estão no diff julgado.
  - **Rodada 3 (commit 2413f2a):** passou e gravou `docs/medicoes/2026-12-06-nuvem-3.md`.

  Depois da rodada 3, `terraform state list` saiu vazio. `gcloud compute instances list`, `gcloud storage buckets
  list`, `gcloud artifacts repositories list` e `gcloud compute networks list` não mostram nada do `novo-db` no
  projeto.
- **C14, a ressalva:** a escrita isolada da medição vai para um cartão de `banco/p1` (`isoladas`, em
  `porta/examples/medicao_nos.rs`). Em `implantacao/config`, `banco/p1` é do nó B, e é a configuração com a réplica
  exigida (`no-b-com-replica.json`, `replicas_exigidas: 1`) que o Terraform usa para `no-b`. Então "o nó dono" da
  tabela é B.
- **Suíte:**
  - `cargo test --workspace --offline` passou com 310 testes e nenhum falhou. Rodei a suíte mais de uma vez: numa das
    execuções, dois testes de `leitores_entre_nos` falharam ao subir a porta. Isolados, passaram, e duas execuções
    completas seguidas passaram inteiras. A falha parece vir da porta TCP escolhida pelo teste, e é anterior a esta
    spec.
  - `clippy -D warnings`: limpo.
- **Sem as correções, os testes falham:**
  - C5 falha quando uma falha ao renovar volta a depor o decisor.
  - C1 recusa uma configuração GCS com menos de 4 s de duração.
- **Localmente:** com os containers da spec 29 (arrendamento em diretório), `medicao_nos --troca b` teve a troca em
  2,1 s, 3 de 3 valores lidos e a posição seguinte. Na primeira tentativa local, o nó B perdeu o arrendamento logo no
  começo, e isso não se repetiu em três rodadas seguintes. A causa provável é a mesma das rodadas 1 e 2 da nuvem:
  antes da correção, a renovação só começava depois de abrir o ecossistema.
