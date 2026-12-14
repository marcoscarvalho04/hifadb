# Veredito: 69-memoria-saneador-ampliado

Repo avaliado: micelio (único da spec). Base: a spec e o diff `micelio.diff`. Leitura estática: nenhum teste foi executado, nem o código fora do diff foi lido. "Atendido" quer dizer que o código e os testes do diff cumprem o critério pela leitura; onde o resultado depende de medir ou de código que o diff não mostra, está dito.

- **C1** — atendido

`senha_de_uri_em` começa no `://`, exige esquema alfanumérico ou `+-.` antes, delimita a autoridade em `/ ? # espaço aspa` (máx. 2.048 bytes) e troca o que fica entre o primeiro `:` depois do usuário e o último `@`. Esquema, usuário e host ficam. Os seis esquemas da spec estão na tabela de testes, com a saída exata de `mongodb+srv`. O caso `redis://:senha@` (usuário vazio) e `u:p@ss@` (último `@`) também.

- **C2** — atendido

`NOMES_DE_SEGREDO` traz todos os nomes da spec, comparados sem diferença de caixa e como fim de nome. `chave_de_segredo` exige início de palavra (começo, separador ou maiúscula depois de minúscula ou dígito): `ConductorIntegrationOption__AccessToken` e `DB_PWD` casam, `mypwd` não (o `p` é minúscula depois de `y`). Ressalva: valores `null`, `none`, `true`, `false`, `undefined`, `xxx…`, `$X` e `%X%` depois da chave não saem, porque `e_marcador` os trata como marcador. C10 lista só cinco marcadores.

- **C3** — atendido

`valor_de_chave_entre_aspas_em` roda antes dos outros, aceita chave entre aspas duplas ou simples, pula espaço antes e depois dos dois pontos e vai até a aspa que fecha o valor. Os testes cobrem `ClientSecret`, `'token':'abc'`, `"password":"com espaco"`, `"apiKey" : "k3y"` e chave aninhada. Ressalva: uma aspa escapada dentro do valor (`"ab\"cd"`) encerra o valor na primeira aspa, e o resto (`cd`) fica no texto. A spec não trata esse caso.

- **C4** — atendido

Com `:`, o valor sem aspas só sai com 6 caracteres ou mais (`MINIMO_DO_VALOR_EM_YAML`), e o nome da chave e o `: ` ficam. `senha_do_banco_password: abc12345` e `password: hunter22` estão nos testes, e `token: o valor muda` fica (a primeira palavra tem 1 caractere). Ressalva: o "valor" é a primeira palavra até um espaço. Em `password: correct horse`, sai `correct` e `horse` fica, onde a spec fala de valor "sem nenhum espaço".

- **C5** — atendido

`autorizacao_em` aceita `Authorization` em qualquer caixa, com ou sem aspas e `:` ou `=`, os esquemas `bearer|basic|token`, e valor com 8 caracteres ou mais, trocado por `[removido:autorizacao]`. A ordem dos achadores põe `jwt_em` antes: o JWT já virou `[removido:jwt]`, e o achador de autorização não vê valor de 8 caracteres (o `[` não entra no conjunto do valor). O teste `c5_jwt_depois_de_authorization_segue_jwt` confere o texto e a contagem (`jwt: 1`). `Authorization: Bearer curto` e `Digest …` ficam.

- **C6** — atendido

Os 17 prefixos da spec estão em `PREFIXOS_DE_TOKEN` (24 no total, com os 7 antigos), com mínimo de 10 caracteres depois do prefixo e a mesma exigência de `comeca_palavra` de `ghp_`. `npm_` e `ASIA` têm corpo mais estreito, o que o "Contrato técnico" declara. `ya29.` e `SG.` aceitam `.` no corpo, e o ponto final da frase não entra. Há um positivo por prefixo nos testes, e `npm_config_registry` e `ASIA-PACIFIC-REGION` ficam.

- **C7** — atendido

`cartao_em` exige primeiro dígito de 2 a 6, de 13 a 19 dígitos, espaço ou hífen entre grupos, Luhn, início sem letra ou dígito antes (checado em `documento_em`) e fim sem alfanumérico depois (`termina_sozinho`). Os quatro exemplos da spec estão nos testes. Ressalva: cada grupo precisa de 3 dígitos ou mais. Um número como `4222 2222 2222 2` (13 dígitos com último grupo de 1) não casa, e a spec não faz essa exigência.

- **C8** — atendido

`cpf_em` aceita `NNN.NNN.NNN-NN` ou 11 dígitos, exige fim isolado, rejeita dígitos todos iguais e calcula os dois dígitos verificadores com pesos 10..2 e 11..2 e `soma*10%11%10`. `529.982.247-25` e `52998224725` são positivos, e `…-26`, `…26` e `111.111.111-11` ficam.

- **C9** — atendido

`cnpj_em` aceita a forma pontuada com letras maiúsculas nos 12 primeiros caracteres, ou 14 dígitos soltos, rejeita todos iguais e valida os dois dígitos com valor = ASCII − 48, pesos de 5 a 2 e de 6 a 2, e módulo 11. Refiz o cálculo à mão para `12.ABC.345/01DE-35`: o primeiro dígito dá 3 (soma 459, resto 8) e o segundo dá 5 (soma 424, resto 6), como no exemplo. Não conferi o exemplo contra a norma da Receita (pergunta em aberto da spec); a conferência é só consistência com o cálculo descrito. `11.222.333/0001-81` e os 14 dígitos soltos estão nos testes, e o dígito errado fica.

- **C10** — atendido

O corpus `negativos()` traz todos os itens que a spec lista: URI sem senha, hash de 40 hex, UUID, tag de imagem com hash, instante de 13 dígitos começado por 1, 16 dígitos sem Luhn, cartão mascarado, CPF e CNPJ com dígito errado, `token: o valor muda` e os cinco marcadores. Refiz o caminho de cada um pelos achadores (por exemplo, a UUID, em que cada trecho numérico cai em grupo com menos de 3 dígitos, ou 12 dígitos, ou fim não isolado, e o CNPJ errado pontuado, que não casa como CPF nem como cartão) e nenhum é trocado.

- **C11** — atendido

`sanear_com_contagem` repete a sequência até o texto parar de mudar, com no máximo 8 rodadas. Valor que começa por `[removido:` não é trocado de novo em nenhum achador (URI, autorização, chave, marcador). `c11_idempotencia` testa entrada e saída de cada positivo e cada negativo, e `c12_sem_panico_ao_acaso` confere idempotência em 3.000 textos aleatórios. Pela leitura, as saídas esperadas dos positivos não casam em nenhum achador na segunda passada. Fora do corpus, a garantia é limitada às 8 rodadas, e a spec só exige o corpus.

- **C12** — atendido

Todo achador começa em byte ASCII e termina em byte ASCII ou no fim do texto, então os cortes de `trocar` caem em fronteira de caractere. A URI termina no `@`, a chave em separador ASCII, e o valor em aspa, espaço ou separador. Os índices dos vetores de dígitos têm guarda (`quantos == digitos.len()`, `bytes.len() >= i + 14` e `i + 18`), e a subtração `u32::from(b) - 48` só roda sobre dígitos e maiúsculas. Os testes `c12_sem_panico_com_utf8` (vizinhos de 2, 3 e 4 bytes, e cortes em cada caractere de todos os positivos) e `c12_sem_panico_ao_acaso` cobrem o critério.

- **C13** — não verificável

Nada no material mede o tempo. Pela leitura, o custo por passada é linear: a autoridade da URI para no próximo `/`, a volta atrás da chave para no separador anterior (máx. 128 bytes), e o valor que não é trocado tem no máximo 256 bytes (`MAIOR_MARCADOR`), com os marcadores por começo decididos antes da varredura. A passada se repete no máximo 8 vezes. Os testes `c13_um_mebibyte_adversarial` e `c13_formas_que_nao_consomem_o_valor` montam o texto pedido (`://`, dígitos longos, `password=`) e afirmam menos de 2 s, mas só um teste rodado no perfil da spec diz se o limite vale.

- **C14** — atendido

`PADRAO` ganha os nove padrões (`*.pfx`, `*.p12`, `*.key`, `*.jks`, `*.tfvars`, `.netrc`, `.npmrc`, `kubeconfig*`, `credentials*`), e `Ignorar::do_arquivo` sem arquivo existente é a base dos testes. `spec69_c14_padroes_novos` confere casamentos e não casamentos (`key.rs`, `tfvars.md`, `netrc`). `spec69_c14_caminhos_novos_nos_dois_agentes` chama `capturar` com `PostToolUse` do Claude Code (`Read` com `file_path`) e do Codex (`apply_patch` com `*** Update File:`) por padrão e espera nenhuma observação. Ressalvas: o diff não mostra `do_arquivo` nem como o hook o chama, e o teste dos dois agentes é unitário em `src/captura.rs`, e não em `memoria/tests/captura.rs` e `codex.rs`, como o Plano da spec previa.

- **C15** — atendido

`removidos_na_escrita` soma `sanear_com_contagem` do título e do corpo, e `resposta_da_escrita` acrescenta uma linha `N trechos removidos (tipo: n, …)` com os tipos em ordem alfabética (`BTreeMap`). Sem remoção, devolve a frase de antes, também com `expira_segundos`. Testes: unitário em `ferramentas.rs` (`3 trechos removidos (cartao: 1, cpf: 1, segredo: 1)`), um caso de plural e singular em `saneador.rs`, e um de ponta a ponta em `tests/mcp.rs`, que confere a resposta e que a página lida não traz a senha nem o CPF. Ressalva: o diff não mostra se `titulo` e `corpo` em `escrever_pagina` já chegam saneados naquele ponto (o que zeraria a contagem). Só o teste de ponta a ponta, que não rodei, responderia a isso.
