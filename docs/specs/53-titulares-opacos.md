# 53-titulares-opacos

## Intenção
O identificador de uma pessoa deixa de carregar quem ela é. Quem escreve entrega a chave natural (CPF, nome) e recebe do
cofre um identificador opaco; a porta recusa qualquer outro. Esquecer a pessoa desfaz a ligação entre a chave natural e
o identificador, e o grafo continua inteiro sem dizer quem era.

## Depende de
nenhuma

## Critérios
- [ ] **C1** `[dominio]` — O domínio aceita `"titulares": ["fornecedor:pf", ...]`. Um prefixo vazio, com maiúscula ou
  terminado em `:` recusa o domínio, com um erro que nomeia o prefixo.
- [ ] **C2** `[porta, seguranca]` — `POST /titular` com `{"tipo", "chave", "proposito"}`, de um tipo declarado e com o
  propósito concedido, responde 200 com `{"entidade": "<tipo>:<32 hexadecimais>"}`.
- [ ] **C3** `[porta]` — Duas emissões com a mesma chave e o mesmo tipo devolvem a mesma entidade.
- [ ] **C4** `[porta]` — Duas chaves diferentes devolvem entidades diferentes.
- [ ] **C5** `[persistencia]` — Depois de a porta ser parada e aberta de novo, a mesma chave devolve a mesma entidade.
- [ ] **C6** `[porta]` — `POST /titular` com um tipo que não está em `titulares` responde 400 e nomeia o tipo.
- [ ] **C7** `[seguranca]` — `POST /titular` com um propósito que o participante não tem responde 403.
- [ ] **C8** `[seguranca, persistencia]` — Depois de emitir para uma chave, nenhum arquivo sob o diretório do
  ecossistema contém os bytes dela.
- [ ] **C9** `[seguranca]` — Uma escrita cujo papel, ou cujo dado do tipo referência, nomeia uma entidade com prefixo de
  titular que o cofre não emitiu é recusada com a regra `titular_nao_emitido`.
- [ ] **C10** `[porta]` — A mesma escrita, com a entidade emitida pelo cofre, é aceita.
- [ ] **C11** `[seguranca]` — `POST /esquecer` com `{"titular", "finalidades", "base", "proposito"}` e o propósito
  `esquecer` concedido grava um `titular_esquecido`, de autor `sistema:cofre`, que `POST /atravessar` a partir do
  titular, com `detalhe`, devolve entre os acontecimentos.
- [ ] **C12** `[seguranca]` — Quando o esquecimento destrói todas as finalidades do titular, a mesma chave passa a
  receber uma entidade nova em `POST /titular`.
- [ ] **C13** `[seguranca]` — Quando o esquecimento deixa uma finalidade de pé, a mesma chave continua a receber a
  mesma entidade.
- [ ] **C14** `[confiabilidade]` — Uma porta com `nos` ou com `replica_de` cujo domínio declara `titulares` não sobe, e
  o erro diz que o cofre só existe em porta única.

## Contrato técnico
- **O cofre mora em `<diretorio>/cofre`** e a porta o abre ao subir. Ele guarda um segredo de 32 bytes (`segredo`,
  criado na primeira abertura) e o índice `titulares.jsonl`, com uma linha `{impressao, entidade}` por emissão.
- **A impressão é HMAC-SHA256(segredo, tipo + "|" + chave)**, em hexadecimal. A chave natural nunca é gravada.
  Acrescentam-se ao `cofre` as crates `hmac` e `sha2`, da mesma família RustCrypto de `chacha20poly1305`. Uma busca na
  rede é necessária uma única vez, porque hoje o build roda `--offline`.
- **A entidade emitida é aleatória** (128 bits de `OsRng`), e não derivada da impressão. Por isso, depois de o índice
  perder a linha, a mesma chave recebe outra entidade.
- **`POST /esquecer` só responde depois de processar.** A porta grava o `titular_esquecido` e, aceito, destrói as
  chaves das finalidades listadas (`Cofre::esquecer`). Se não sobra nenhuma (`Cofre::finalidades`), o próprio
  `Cofre::esquecer` reescreve `titulares.jsonl` sem as linhas do titular, de forma atômica; o leitor de esquecimento,
  que chama o mesmo método, ganha a mesma regra. A chave de idempotência do registro é
  `<titular>/esquecer/<finalidades em ordem>`: repetir o pedido depois de uma queda não registra duas vezes.
- **A fonte `cofre` ganha uma partição** quando o domínio tem tipos dela e a configuração não a declara.
- **O tipo `titular_esquecido` passa a existir também quando há `titulares`**, além do caso que já existia, quando há
  relação `pessoal`.
- **A regra `titular_nao_emitido` fica na porta**, antes de decidir, porque o núcleo não conhece o cofre. Uma entidade
  é de titular quando começa por `<prefixo>:` de um prefixo declarado.
- **O segredo e o índice ficam no mesmo disco.** Quem tem o disco e um CPF consegue testar se a pessoa está no banco,
  mas não consegue listar quem está. É a mesma fronteira de confiança do cofre de hoje.

## Fora de escopo
- Ler e guardar conteúdo do cofre pela porta: é a spec 54.
- Recarregar a Câmara com identificadores opacos: é a spec 55.
- O cofre em vários nós: exigiria um índice de titulares compartilhado. Por ora, a porta com titulares é única (C14).
- Trocar os identificadores já gravados: o registro é imutável. Para corrigir, recarrega-se.

## Plano
1. `nucleo/src/dominio.rs`: o campo `titulares`, sua validação (C1) e `titular_esquecido` quando houver titulares.
2. `cofre/Cargo.toml` e `cofre/src/lib.rs`: `segredo`, `titulares.jsonl`, `Cofre::emitir(tipo, chave)`,
   `Cofre::emitido(entidade)` e a remoção das linhas do titular. Testes em `cofre/tests/cofre.rs` (C3, C4, C5, C8).
3. `cofre/src/esquecedor.rs`: remover a linha do índice quando nenhuma finalidade sobra (C12, C13).
4. `porta/src/lib.rs`: abrir o cofre na `Porta`, as rotas `POST /titular` e `POST /esquecer`, a regra
  `titular_nao_emitido` nas escritas e a recusa ao subir com `nos` ou `replica_de` (C2, C6, C7, C9, C10, C11, C14).
  Testes em `porta/tests/`.

## Perguntas em aberto
