# 69-memoria-saneador-ampliado

## Intenção
O saneador da memória passa a remover também credenciais embutidas em URI, em JSON e em YAML, cabeçalhos de
autorização, mais formatos de token e os dados de cartão, CPF e CNPJ, para que nada disso chegue em claro ao
registro, que é imutável e guarda o corpo das páginas sem cifra.

## Depende de
62-memoria-captura, 68-memoria-no-codex

## Critérios
- [ ] **C1** `[privacidade]` — Uma URI com usuário e senha tem só a senha trocada por `[removido:senha_uri]`; o
  esquema, o usuário e o host ficam. Vale para `mongodb+srv`, `postgres`, `amqp`, `redis`, `https` e `sftp`: de
  `mongodb+srv://usuario:S3nh4Forte@cluster0.abc.mongodb.net/db` sai
  `mongodb+srv://usuario:[removido:senha_uri]@cluster0.abc.mongodb.net/db`.
- [ ] **C2** `[privacidade]` — Com `=`, o valor sai também depois de `pwd`, `passwd`, `apikey`, `api_key`, `api-key`,
  `accesskey`, `access_key`, `accesstoken`, `access_token`, `privatekey`, `private_key` e `credential`, em qualquer
  caixa e como fim de nome (`ConductorIntegrationOption__AccessToken=abc` e `DB_PWD=abc` perdem o valor; `mypwd=abc`
  não). Só os marcadores de C10 ficam: `null`, `none`, `true`, `false` e `undefined` depois da chave também saem.
- [ ] **C3** `[privacidade]` — Em JSON, o valor entre aspas sai quando o nome da chave termina em um dos nomes de C2 ou
  em `password`, `secret` ou `token`, com aspas duplas ou simples e com ou sem espaço depois dos dois pontos:
  `{"ClientSecret": "abc123"}` vira `{"ClientSecret": "[removido:segredo]"}`. Uma aspa escapada (`\"`) dentro do valor
  não o encerra.
- [ ] **C4** `[privacidade]` — Em YAML e em arquivos `.env` com dois pontos (`senha_do_banco_password: abc12345`), o
  valor sem aspas sai quando a primeira palavra tem 6 caracteres ou mais (`password: correct horse` vira
  `password: [removido:segredo] horse`); o que vem depois do primeiro espaço fica. O nome da chave fica.
- [ ] **C5** `[privacidade]` — Em `Authorization: Bearer <valor>`, `Authorization: Basic <valor>` e
  `Authorization: Token <valor>` (em qualquer caixa), o valor de 8 caracteres ou mais sai e vira
  `[removido:autorizacao]`. Um JWT é a exceção: sai do mesmo jeito, mas segue sendo `[removido:jwt]`, como na spec 62
  (`Authorization: Bearer <JWT>` vira `Authorization: Bearer [removido:jwt]`).
- [ ] **C6** `[privacidade]` — Os prefixos `ghs_`, `gho_`, `ghu_`, `ghr_`, `AIza`, `ya29.`, `xapp-`, `xoxa-`, `xoxs-`,
  `ASIA`, `ATATT`, `ATBB`, `sk_live_`, `rk_live_`, `npm_`, `pypi-` e `SG.`, seguidos de 10 caracteres ou mais, viram
  `[removido:token]`, com a mesma regra de início de palavra de `ghp_`.
- [ ] **C7** `[privacidade]` — Um número de cartão vira `[removido:cartao]` quando tem de 13 a 19 dígitos, com um
  espaço ou um hífen opcional entre grupos (só o último grupo pode ter 1 ou 2 dígitos: `4222 2222 2222 2`), começa por um dígito de 2 a 6 e passa na verificação de Luhn: `4111 1111
  1111 1111`, `4111-1111-1111-1111`, `5555555555554444` e `378282246310005`.
- [ ] **C8** `[privacidade]` — Um CPF, com pontuação (`529.982.247-25`) ou só com os 11 dígitos, vira `[removido:cpf]`
  quando o dígito verificador confere e os dígitos não são todos iguais.
- [ ] **C9** `[privacidade]` — Um CNPJ, com pontuação (`11.222.333/0001-81`), só com os 14 dígitos ou alfanumérico
  (`12.ABC.345/01DE-35`), vira `[removido:cnpj]` quando o dígito verificador confere e os caracteres não são todos
  iguais.
- [ ] **C10** `[privacidade]` — O que não é segredo fica idêntico. O corpus de negativos do teste inclui: URI sem senha
  (`https://github.com/a/b`, `ssh://git@host:22/a/b`), hash de commit de 40 hexadecimais, UUID, tag de imagem com
  hash, instante em milissegundos de 13 dígitos começado por 1, 16 dígitos que não passam em Luhn, número de cartão
  mascarado (`411111******1111`), CPF e CNPJ com dígito verificador errado, `token: o valor muda` e os marcadores
  `${DB_PASS}`, `{{ senha }}`, `<senha>`, `changeme` e `******` depois de uma chave de segredo.
- [ ] **C11** `[confiabilidade]` — `sanear(sanear(x)) == sanear(x)` para todo texto do corpus de positivos e de
  negativos de C1 a C10.
- [ ] **C12** `[confiabilidade]` — `sanear` não entra em pânico com texto UTF-8 em que cada padrão de C1 a C9 vem
  grudado em caracteres de 2, 3 e 4 bytes, e com cada padrão cortado no meio.
- [ ] **C13** `[performance]` — `sanear` de 1 MiB de texto adversarial (`://` repetido, dígitos longos sem separador e
  `password=` repetido) termina em menos de 2 s no perfil de teste.
- [ ] **C14** `[privacidade]` — Um `PostToolUse` sobre um caminho de nome `*.pfx`, `*.p12`, `*.key`, `*.jks`, `*.tfvars`,
  `.netrc`, `.npmrc`, `kubeconfig*` ou `credentials*` não gera observação, nos eventos do Claude Code e nos do Codex,
  quando não existe `<dir>/ignorar`.
- [ ] **C15** `[observabilidade]` — A resposta de `memoria_escrever_pagina` diz quantos trechos o saneador removeu do
  título e do corpo, por tipo (`2 trechos removidos (cartao: 1, cpf: 1)`). Sem remoção, a resposta é a de hoje.

## Contrato técnico
- **Sem expressões regulares e sem dependência nova**, como na spec 62: cada padrão é uma varredura por prefixo e
  formato, em `memoria/src/saneador.rs`. Os testes que já existem no módulo continuam passando sem edição.
- **Os tipos de marca** são `senha_uri`, `segredo`, `token`, `jwt`, `chave_privada`, `autorizacao`, `cartao`, `cpf` e
  `cnpj`. A forma é sempre `[removido:<tipo>]`. Um valor que já começa por `[removido:` nunca é removido de novo, e é
  isso que garante C11.
- **A ordem dos achadores:** chave privada, JWT, URI, autorização, JSON, token por prefixo, valor de segredo com `=` e
  com `:`, CNPJ, CPF e cartão. Cada achador só olha o que ainda não foi trocado, e o primeiro que reconhece um trecho
  fica com ele. Um número de 14 dígitos que passa como CNPJ não é testado como cartão.
- **URI:** a autoridade vai de `://` ao primeiro `/`, `?`, `#`, espaço ou aspa, com no máximo 2.048 bytes. A senha é o
  que fica entre o primeiro `:` depois do usuário e o último `@` da autoridade.
- **Cartão:** o primeiro dígito entre 2 e 6 e o tamanho de 13 a 19 existem para derrubar instantes em milissegundos e
  identificadores numéricos que passam em Luhn por acaso. O número não pode vir colado a letra ou a outro dígito.
- **CNPJ alfanumérico:** cada caractere vale o código ASCII menos 48, com os pesos de 5 a 2 e de 6 a 2 e módulo 11 da
  norma da Receita (Instrução Normativa RFB 2.229/2024). O exemplo `12.ABC.345/01DE-35` é o da própria norma.
- **O corpo de dois prefixos é mais estreito** (esclarecido na implementação, depois de medir): `npm_` só aceita letras
  e dígitos, e `ASIA` só maiúsculas e dígitos, como o ID de chave da AWS. Sem isso, `npm_config_registry` e
  `ASIA-PACIFIC-REGION` virariam `[removido:token]`. Os outros prefixos seguem a regra de C6 sem restrição.
- **A sequência de achadores se repete até o texto parar de mudar**, com no máximo 8 rodadas. Trocar um trecho muda o
  que um achador anterior enxerga (um `/` que sai alonga a autoridade de uma URI), e só a repetição garante C11 para
  qualquer texto, e não só para o corpus.
- **`sanear` continua com a assinatura atual.** Nasce `sanear_com_contagem(&str)`, que devolve o texto e a contagem por
  tipo; `sanear` é o primeiro elemento dele. Só `memoria_escrever_pagina` usa a contagem.
- **`ignorar`:** os padrões novos entram em `PADRAO`. Quem já tem `<dir>/ignorar` continua com o arquivo dele, sem
  mudança.
- **Os fixtures são inventados.** Números de cartão e CPF são os públicos de teste, válidos em Luhn e no dígito
  verificador, e nenhum valor vem de trabalho real.

## Fora de escopo
- Detecção por entropia: o hash de commit e a tag de imagem são comuns demais, e o ruído vence o ganho.
- E-mail, telefone, endereço e nome de pessoa.
- Senha passada em argumento de linha de comando sem nome de chave (`curl -u usuario:senha`, `mysql -p…`).
- Segredo codificado (base64 de um JSON com credenciais, por exemplo).
- Corrigir o que já foi gravado: o registro é imutável (spec 64), e não há varredura de páginas antigas nesta spec.
- Cartão de teste que não passa em Luhn: não é cartão.

## Plano
1. `memoria/src/saneador.rs`: os achadores de C1 a C9, os prefixos de C6, `sanear_com_contagem`, e os testes de C1 a
   C13 em tabela (positivos e negativos).
2. `memoria/src/ignorar.rs`: os padrões de C14 e o teste de C14.
3. `memoria/src/ferramentas.rs`: a mensagem de C15 e o teste.
4. `memoria/tests/captura.rs` e `memoria/tests/codex.rs`: um `PostToolUse` por padrão de C14 nos dois agentes.
5. `docs/ROTEIRO.md`: a linha da spec 69.

## Perguntas em aberto
- CPF e CNPJ só com dígitos (11 e 14 soltos) entram no corte, como está em C8 e C9? Um número aleatório de 11 dígitos
  passa no dígito verificador de CPF em cerca de 1% das vezes, e esses casos seriam removidos sem ser CPF. A proposta
  é aceitar esse custo.
- O CNPJ alfanumérico `12.ABC.345/01DE-35` fecha com o cálculo descrito em "Contrato técnico" (dígitos 3 e 5), mas
  as duas coisas vêm da mesma lembrança da norma da Receita. Conferir o exemplo e os pesos na norma antes de virar
  fixture, porque o teste não pode validar o cálculo com ele mesmo.
