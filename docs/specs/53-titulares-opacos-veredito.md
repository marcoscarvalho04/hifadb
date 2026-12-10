# Veredito: 53-titulares-opacos

Base: spec `docs/specs/53-titulares-opacos.md` e o diff `91d6ee4..4f24263`. Só li o diff. Não rodei os testes, então
cada veredito vem da leitura do código e dos testes que o diff traz.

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

## Por quê

**C1** — `Dominio::de_json` (`nucleo/src/dominio.rs`) lê o campo `titulares` e passa cada prefixo por
`prefixo_de_titular_valido`. Essa função recusa o prefixo vazio, o terminado em `:` e qualquer caractere fora de
minúsculas, dígitos, `:`, `_` e `-`. Isso inclui maiúsculas. A mensagem traz o prefixo com `{p:?}`. O teste
`c1_prefixo_de_titular_fora_da_regra_recusa_o_dominio` cobre `"Pessoa"`, `""` e `"pessoa:"`, e confere que o erro
nomeia cada um.

**C2** — `titulares::emitir` (`porta/src/titulares.rs`) confere o propósito e se o tipo está em `titulares`, chama
`Cofre::emitir` e responde `200 {"entidade"}`. `Cofre::emitir` monta `"{tipo}:{hex(16 bytes de OsRng)}"`, o que dá 32
hexadecimais. O teste `c2_…` confere o prefixo, o tamanho 32 e que os dígitos são hexadecimais minúsculos.

**C3** — `Cofre::emitir` procura a impressão HMAC em `por_impressao` e, se acha, devolve a entidade que já existe. Teste
`c3_…`.

**C4** — Chaves diferentes dão impressões diferentes. Quando a impressão não está no índice, a entidade nova vem de 128
bits aleatórios. Teste `c4_…`.

**C5** — O `segredo` fica gravado em `cofre/segredo` e é relido em `Cofre::abrir`. Cada emissão é acrescentada a
`titulares.jsonl` com `sync_data`, e `abrir` reconstrói o índice a partir desse arquivo. Teste `c5_…`, com
`a.reabrir()`.

**C6** — Se o tipo não está em `titulares`, a resposta é 400 com `"{tipo} não é um tipo de titular do domínio"`. Teste
`c6_…`, com o tipo `loja`.

**C7** — `quem.concedido(&p.proposito)?` roda antes de qualquer outra coisa na rota. O teste `c7_…` usa `t-leitor`, que
não tem `cobranca`, e confere o 403.

**C8** — Só a impressão HMAC e a entidade vão a `titulares.jsonl`. A chave natural entra no HMAC e não é gravada. O
teste `c8_…` emite, escreve um acontecimento com a entidade e varre o diretório inteiro procurando os bytes da chave.
Ressalva: o diff não mostra se algum caminho de log da porta, fora do diff, guarda o corpo do pedido. A prova é o teste.

**C9** — `escrever` (`porta/src/lib.rs`) chama `titulares::alheia` para cada acontecimento de participante antes de
`decidir_nos_donos`. `alheia` percorre os papéis e os dados `Valor::Referencia`. Uma entidade com prefixo declarado
(`Dominio::e_de_titular`) que `Cofre::emitido` não reconhece gera uma `Recusa` com a regra `titular_nao_emitido`. O
teste `c9_…` cobre o papel, o dado do tipo referência e o lote, onde só o acontecimento alheio é recusado. Observação:
depois que um titular é esquecido por inteiro, `desligar` o tira de `emitidas`. A partir daí, a entidade que o cofre
chegou a emitir também é recusada com essa regra.

**C10** — Com a entidade emitida, `alheia` devolve `None` e a escrita segue o caminho normal. O teste `c10_…` mostra 200
com a entidade no papel e no dado do tipo referência.

**C11** — `titulares::esquecer` exige `proposito == "esquecer"` e que ele esteja concedido. Depois chama
`esquecer_registrando`, que grava `titular_esquecido(...)` com a chave de idempotência
`<titular>/esquecer/<finalidades ordenadas>` e, aceito o registro, chama `Cofre::esquecer`. O tipo `titular_esquecido`
passa a existir quando há `titulares` (`acrescentar_cofre`). A partição `cofre` é criada em `Porta::iniciar`. O teste
`c11_…` atravessa a partir do titular com `detalhe` e encontra `titular_esquecido` e `sistema:cofre`. Ressalva: o autor
vem de `cofre::esquecedor::titular_esquecido`, que está fora do diff. A prova dele é a asserção do teste, que procura
`sistema:cofre` em qualquer ponto do texto da travessia.

**C12** — `Cofre::esquecer` destrói as chaves e, se `finalidades(titular)` fica vazia, chama `desligar`. `desligar`
tira o titular de `emitidas` e de `por_impressao` e regrava `titulares.jsonl` de forma atômica. A emissão seguinte não
encontra a impressão e sorteia outra entidade. Ressalva sobre o teste `c12_…`: ele esquece um titular que não tinha
nenhum conteúdo guardado, então exercita o caso degenerado e não "destrói todas as finalidades" de fato. O caminho
com finalidades reais só aparece de forma indireta, no teste 54/`c4_…`.

**C13** — Com uma finalidade ainda de pé, `finalidades(titular)` não fica vazia, `desligar` não roda e a impressão
continua no índice. O teste `c13_…` guarda `cobranca` e `entrega`, esquece só `cobranca`, confere
`destruidas == ["cobranca"]` e mostra que a mesma chave recebe a mesma entidade.

**C14** — `Porta::iniciar` devolve `InvalidInput` com `SO_PORTA_UNICA` ("o cofre só existe em porta única: …") quando
o domínio tem `titulares` e há `nos` ou `replica_de`. Isso acontece antes de abrir o mapa ou o cofre. O teste `c14_…`
cobre a réplica e a porta com nós, e confere `"porta única"` na mensagem.

## Execução como prova (ROTEIRO, decisão 5)

- **Testes rodados:**
  - `cargo test -p porta --test titulares`: 14 passaram.
  - Suíte Rust inteira: 467 passaram, 0 falharam. `cargo clippy --workspace --all-targets -D warnings` saiu limpo.
- **C8, sobre a ressalva:** a porta não grava o corpo dos pedidos em lugar nenhum. Nenhum `println!` ou `eprintln!` em `porta/src` imprime corpo ou pedido.
  - Na carga real da Câmara, a busca pelos bytes da chave natural cobre o diretório inteiro do ecossistema (spec 55, C4).
- **C11, sobre a ressalva:** o teste ficou mais forte depois deste veredito. Agora ele acha, no `detalhe` da travessia, a entrada `titular_esquecido` e confere nela `autor == sistema:cofre` e o papel `titular`, em vez de procurar o texto em qualquer ponto da resposta.
- **C12, sobre a ressalva:** o teste agora guarda um conteúdo com a finalidade `cobranca` antes de esquecer. Ele confere que `destruidas == ["cobranca"]` e só então que a mesma chave recebe outra entidade.
- **C9, sobre a ressalva:** quando o titular é esquecido por inteiro, a entidade antiga deixa de ser aceita em escritas novas. Isso é de propósito: o titular sem nenhuma finalidade de pé deixou de existir para o banco, e o que já foi registrado fica como está.
