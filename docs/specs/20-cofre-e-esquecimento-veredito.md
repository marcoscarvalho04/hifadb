# Veredito — 20-cofre-e-esquecimento

Base: diff `cf7c787..HEAD` (sem `Cargo.lock` e `docs`). Análise estática do diff: a execução de `cargo test -p cofre` foi negada pelo ambiente, então nenhum teste foi rodado.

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

## Porquês

**C1** — `Cargo.toml` do workspace passa a `members = ["nucleo", "porta", "cofre"]`, e `cofre/Cargo.toml` é um crate novo. `nucleo/Cargo.toml` não aparece no diff, então as dependências continuam as mesmas. `chacha20poly1305` entra só no `cofre`. O teste `c1_...` confere `["crc32fast", "serde", "serde_json"]`.

**C2** — `Cofre::guardar` devolve `format!("cofre:{titular}/{}", linhas + 1)`. No disco só se grava `chaves.json` (chaves em hex) e `conteudo.jsonl` (nonce e cifrado em hex, mais referência e finalidade). O texto nunca é gravado em claro, nem no `.tmp` da troca atômica. A assinatura tem um quarto parâmetro, `validade`, que não muda a referência.

**C3** — `ler` acha a linha pela referência, pega a chave da finalidade no guardião e decifra com XChaCha20-Poly1305 e com os dados associados `titular|referencia|finalidade`, os mesmos usados para cifrar. Devolve `Some(texto)`.

**C4** — Em `regras::decidir`, `relacao.pessoal && !referencia_do_cofre(valor)` recusa com `conteudo_pessoal_fora_do_cofre`. `referencia_do_cofre` exige `cofre:<titular em [a-z0-9:_-]>/<n inteiro positivo sem zero à esquerda>`, então uma referência válida passa. `pessoal` é lido do JSON da relação (`#[serde(default)]`).

**C5** — As chaves ficam por finalidade em `Guardiao.chaves`. `esquecer` remove só as finalidades pedidas. Em `ler`, sem a chave da finalidade o resultado é `Ok(None)`, e a outra finalidade continua decifrável.

**C6** — `esquecer` regrava só `chaves.json`. Não toca `conteudo.jsonl` nem as partições do registro. O teste `c6_...` confere que o número de entradas é o mesmo e que a relação continua com a referência.

**C7** — O guardião é regravado sem a chave por `gravar_atomicamente` (tmp, `sync_all`, `rename`). Como o estado vem do arquivo e não de memória, reabrir com `Cofre::abrir` lê o guardião já sem a chave, e `ler` devolve `None`.

**C8** — Uma falha de `decrypt` (tag AEAD) vira `io::Error` `InvalidData`. Hex ou nonce malformados também viram erro. Não existe caminho que devolva texto sem autenticar.

**C9** — `acrescentar_cofre` cria `titular_esquecido` com `tipo_interno(..., FONTE_DO_COFRE, &["titular"], &[AUTOR_DO_COFRE], "esquecer")` e `dados_permitidos = {finalidades, base}`. `decidir` recusa com `dado_nao_permitido` qualquer chave de `dados` fora dessa lista. O tipo só existe se alguma relação é pessoal, como manda o contrato.

**C10** — `Esquecedor::abrir` usa `Leitor::abrir(eco, "esquecimento")`. `processar_pendentes` chama `cofre.esquecer(titular, finalidades)` para cada `titular_esquecido`, com as finalidades separadas da vírgula, e só confirma a posição depois.

**C11** — `vencer` percorre `cofre.vencidas(agora)` (`validade <= agora`). Para cada uma, escreve `titular_esquecido` com base `retencao_vencida` e chave `<titular>/vencimento/<finalidade>`, e destrói a chave se a escrita for aceita.

**C12** — Em `Inferidor::tratar`, `titular_esquecido` chama `descartar`. Ele tira o titular do índice e dos fatos, põe `DESCARTADO` e `promovido = false` em todo entendimento com `a` ou `b` igual ao titular, e escreve a `reavaliacao` correspondente. `vivo()` passa a excluir `descartado`. Ressalvas: `mesma_que` não mudou no diff, e o resultado depende de ela se basear em `promovido` ou no índice. A ordem das entradas dentro de um trecho não é forçada aqui, ao contrário de `avisos.rs`. Se um fato sobre o titular vier depois do esquecimento no mesmo trecho, ou em trecho posterior, ele reindexa o titular, e como `descartado` não conta como vivo, pode nascer uma nova geração de entendimento. Isso não foi verificado em execução.

**C13** — `Avisos` passa a recolher `titular_esquecido` e o processa por último no trecho. Cada caixa com aviso anterior sobre o titular, nas caixas persistidas ou nos novos do mesmo trecho, recebe um `Aviso` com `relacao: "esquecimento"`, `entidade: titular` e as finalidades como valor.

**C14** — `Cofre::pasta` valida `titular_valido` (não vazio, `[a-z0-9:_-]`) antes de montar o caminho, e é chamada por `guardar`, `ler`, `esquecer` e `finalidades`. Fora do padrão volta `InvalidInput`. `finalidade_valida` aplica a mesma regra à finalidade.

**C15** — O aviso de esquecimento é deduplicado contra `caixa.vistos` e contra a fila do trecho pela `chave(&aviso)`. O vencimento tem chave idempotente por (titular, finalidade) e, depois de destruída a chave, `vencidas` não volta a listá-la, então não há uma segunda escrita. `Esquecedor::processar_pendentes` é idempotente porque `esquecer` ignora chaves ausentes. A dedupe por `chave()` e `vistos` depende de código fora do diff. O teste `c15_...` cobre isso, mas não foi executado.

## Execução como prova (ROTEIRO, decisão 5)

O primeiro veredito, em db032b4, deu C4 como não atendido: bastava o prefixo `cofre:`. A correção está em da6751e. A referência é validada por inteiro (`cofre:<titular>/<n>`, com titular em `[a-z0-9:_-]` e `n` inteiro positivo). Na mesma correção, os avisos passam a tratar os esquecimentos depois dos fatos do mesmo trecho.

Depois deste veredito, o risco apontado em C12 foi fechado: o inferidor guarda os titulares esquecidos no estado, e um fato posterior sobre eles não volta ao índice. Isso vale também depois de reabrir (teste `c12_fato_depois_do_esquecimento_nao_reagrupa`).

`cargo test -p cofre`: `test result: ok. 17 passed; 0 failed`. Esse número inclui `c13_fato_e_esquecimento_no_mesmo_trecho` e o teste de C4 com as referências disfarçadas. Workspace inteiro (`cargo test --workspace`): nenhuma falha. `cargo clippy --workspace --all-targets -- -D warnings`: limpo.
