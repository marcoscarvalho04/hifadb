# Veredito 69-memoria-saneador-ampliado

Base: a spec e o diff do repo `micelio` (o único da spec). Leitura do diff, sem executar teste algum: "atendido" quer dizer que o código lido faz o que o critério pede e que há teste no diff para ele, não que o teste foi visto passar.

## Critérios

- **C1** — atendido
  - `senha_de_uri_em` começa no `://`, aceita esquema com `+`, `-` e `.` (cobre `mongodb+srv`), delimita a autoridade em `/ ? # espaço aspa` com teto de 2.048 bytes e troca só o que fica entre o primeiro `:` e o último `@`.
  - Esquema, usuário e host ficam. Os seis esquemas da spec e `mongodb://u:p@ss@host` estão nos positivos.

- **C2** — atendido
  - `NOMES_DE_SEGREDO` traz todos os nomes da spec (mais variantes com `-`), com `=` e comparação sem caixa.
  - `chave_de_segredo` exige início de palavra: `DB_PWD` e `...__AccessToken` casam, `mypwd` não (a letra antes do nome é minúscula e o nome começa em minúscula).

- **C3** — atendido
  - `valor_de_chave_entre_aspas_em` aceita aspas duplas ou simples na chave, espaço antes e depois dos dois pontos e valor entre aspas.
  - `{"ClientSecret": "abc123"}` sai como o esperado (`Secret` após minúscula, início de palavra por maiúscula).
  - Os nomes são os de C2 mais `password`, `secret` e `token`.

- **C4** — atendido
  - Sem aspas e com `:`, o valor só sai com 6 caracteres ou mais (`MINIMO_DO_VALOR_EM_YAML`) e para no primeiro espaço.
  - `senha_do_banco_password: abc12345` mantém a chave e troca o valor.

- **C5** — não atendido
  - Para valor que não é JWT o achador cumpre: `Bearer`, `Basic` e `Token` em qualquer caixa, valor de 8 caracteres ou mais, marca `[removido:autorizacao]`.
  - Para `Authorization: Bearer eyJ...` (JWT), `jwt_em` roda antes de `autorizacao_em` em `uma_rodada` (a ordem é a do "Contrato técnico"). O JWT vira `[removido:jwt]`.
  - Depois disso `autorizacao_em` não acha valor: o texto passa a começar por `[`, fora do conjunto aceito, e o tamanho é 0, menor que 8. O resultado é `Bearer [removido:jwt]`, e C5 diz `[removido:autorizacao]`, "seja ou não um JWT".
  - Nenhum positivo do teste usa JWT depois de `Authorization`. A conclusão supõe que o `jwt_em` já existente reconhece o JWT depois de `Bearer `, mas esse achador não aparece no diff.
  - O valor sai em claro de qualquer forma. Só o tipo da marca (e a contagem de C15) difere do critério.

- **C6** — atendido
  - Os 17 prefixos novos estão em `PREFIXOS_DE_TOKEN` com mínimo de 10 caracteres e a mesma regra de início de palavra de `ghp_` (`comeca_palavra`).
  - `npm_` (só alfanumérico) e `ASIA` (só maiúsculas e dígitos) são mais estreitos, como a seção "Contrato técnico" esclarece.
  - O ponto final de `ya29.` e `SG.` é aparado (`fim ghs_...` termina em `.`).

- **C7** — atendido
  - `cartao_em` aceita 13 a 19 dígitos, espaço ou hífen entre grupos de 3 dígitos ou mais, primeiro dígito de 2 a 6 e Luhn.
  - Exige não vir colado a alfanumérico antes (`documento_em`) nem depois (`termina_sozinho`).
  - Os quatro exemplos da spec estão nos positivos.

- **C8** — atendido
  - `cpf_em` aceita o formato pontuado (pontos nas posições 3 e 7, hífen na 11) ou 11 dígitos soltos.
  - Os pesos de `dv_do_cpf` são os de 10..2 e 11..2, e dígitos todos iguais são recusados.
  - `529.982.247-25` e `52998224725` estão nos positivos.

- **C9** — atendido
  - `cnpj_em` aceita pontuado com letras nos 12 primeiros caracteres ou 14 dígitos soltos.
  - O valor de cada caractere é o ASCII menos 48. Os pesos de `dv_do_cnpj` são 5..2,9..2 e 6..2,9..2 (módulo 11, resto menor que 2 vira 0), e caracteres todos iguais são recusados.
  - Conferi à mão o exemplo `12.ABC.345/01DE-35`: os dígitos verificadores dão 3 e 5, e o 11.222.333/0001-81 é o conhecido.
  - A pergunta em aberto da spec (conferir a norma antes de virar fixture) segue sem resposta no diff: a conta fecha com a descrição da própria spec, não com a norma.

- **C10** — atendido
  - O corpus `negativos()` traz todos os itens listados: URI sem senha, hash de 40 hex, UUID, tag de imagem com hash, milissegundos de 13 dígitos, 16 dígitos fora de Luhn, cartão mascarado, CPF e CNPJ com dígito errado, `token: o valor muda` e os cinco marcadores.
  - Tracei esses itens pelos achadores e nenhum troca. `e_marcador` cobre `${...}`, `{{ }}`, `<...>` e `******`.
  - `e_marcador` é mais largo que a spec: um valor real que comece por `{`, `[` ou `${`, ou que seja `null`, `true`, `none` ou só `x`, também fica. Isso vai além do corpus de C10 e não o contradiz.

- **C11** — atendido
  - `sanear_com_contagem` repete a sequência até o texto parar de mudar, com no máximo 8 rodadas.
  - Todo achador recusa valor que começa por `[removido:`, e `senha_de_uri_em` ignora os `:` de dentro de marca.
  - O teste `c11_idempotencia` cobre entradas e saídas dos positivos e os negativos, e há um teste de idempotência com texto pseudoaleatório.
  - Tracei os casos de URI, autorização, JSON, `=` e YAML e eles são estáveis.

- **C12** — atendido
  - Todo achador começa em byte ASCII e termina antes de byte ASCII ou no fim do texto, então `&texto[copiado_ate..i]` cai em fronteira de caractere.
  - As leituras fora de `[]` usam `get`, comprimento verificado ou `take_while`. Nos dígitos verificadores os índices são limitados, e o array de 19 dígitos de `cartao_em` é protegido por `quantos == digitos.len()`.
  - Os testes `c12_sem_panico_com_utf8` (vizinhos de 2, 3 e 4 bytes e cortes em cada fronteira) e `c12_sem_panico_ao_acaso` existem.

- **C13** — não verificável
  - O critério mede tempo no perfil de teste e o diff não traz medida: só o teste `c13_um_mebibyte_adversarial` (limite de 2 s), que não vi rodar.
  - Pela leitura, os três padrões citados custam tempo linear: a autoridade da URI para no primeiro `/` e tem teto de 2.048 bytes, `cartao_em` olha no máximo 19 dígitos por início de número, e `password=` repetido gera valor vazio ou um valor único até o fim da corrida.
  - Há uma forma fora do corpus da spec que parece quadrática: um trecho longo sem espaço com muitos `password=${` seguidos. O valor é lido até o fim do trecho e depois recusado como marcador, a cada `=`.

- **C14** — atendido
  - `PADRAO` ganha `*.pfx`, `*.p12`, `*.key`, `*.jks`, `*.tfvars`, `.netrc`, `.npmrc`, `kubeconfig*` e `credentials*`.
  - Dois testes cobrem o critério: `spec69_c14_padroes_novos` em `ignorar.rs` e `spec69_c14_caminhos_novos_nos_dois_agentes` em `captura.rs`. O segundo exercita `capturar` com `Ignorar::do_arquivo` sobre arquivo inexistente, com `Read` no Claude Code e `apply_patch` no Codex, para cada padrão, e afirma `None`.
  - Dependência fora do diff: que `do_arquivo` use `PADRAO` quando o arquivo não existe, o que é comportamento anterior.
  - O plano previa os testes em `memoria/tests/captura.rs` e `memoria/tests/codex.rs`. Eles foram para um teste unitário em `src/captura.rs`, que cobre os dois agentes pela mesma função.

- **C15** — atendido
  - `sanear_com_contagem` conta por tipo só o que trocou agora (marca que já estava no texto não conta).
  - `removidos_na_escrita` soma título e corpo, e `resposta_da_escrita` acrescenta a linha `N trechos removidos (tipo: n, ...)`, em ordem alfabética de tipo. Sem remoção devolve a frase de antes, e o ramo com `expira_segundos` mantém o formato anterior.
  - Há teste unitário e um teste de integração em `tests/mcp.rs`, que também confere que a página lida não tem os valores.
  - A conclusão supõe que `titulo` e `corpo` em `escrever_pagina` ainda são os argumentos originais (não saneados) no ponto da chamada. Isso não está no diff, mas o teste de integração pegaria o contrário.

## Pares produtor → consumidor

A spec não tem critério `[<produtor> → <consumidor>]` nem critério marginal de "contrato espelhado", e o diff é de um repo só. Não há par a julgar.
