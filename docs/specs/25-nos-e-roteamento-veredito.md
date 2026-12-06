# Veredito — 25-nos-e-roteamento

Base: a spec e o diff `cc7ad03..HEAD` em `nucleo/` e `porta/`. Os testes não foram rodados. O veredito vem da leitura
do código e dos testes que o diff traz.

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

## Por quê

**C1.** `Mapa::novo` (`porta/src/nos.rs`) procura a primeira partição de `totais` que não tem dono. Quando acha, devolve
`"a partição {fonte}/p{i} não está em nenhum nó"`. `Porta::iniciar` chama `Mapa::novo` antes de abrir qualquer coisa e
propaga o erro com `?`. O teste `c1_particao_sem_no_nao_sobe` esvazia as partições de B e confere que o erro contém
`banco/p1`.

**C2.** `donos.insert` devolve o dono anterior, e então vem o erro `"a partição {texto} está em dois nós: …"`. O teste
`c2_particao_em_dois_nos_nao_sobe` põe `marketplace/p0` também em B e confere que o erro contém o nome da partição.

**C3.** `Ecossistema::abrir_parte` pula o índice que não está em `locais`, e `Abertura.locais` vem de `mapa.locais()`.
Por isso a pasta `p<i>` de uma partição de outro nó nunca é criada. O teste `c3_no_so_cria_as_suas_particoes` escreve
nas duas partições pelo nó A. Depois confere que `banco/` de A tem só `p0` e que `banco/` de B tem só `p1`. O núcleo
tem a mesma checagem em `so_cria_as_particoes_locais`.

**C4.** Em `escrever` (`porta/src/lib.rs`), cada acontecimento recebe o nó dono por `particao_do_acontecimento` sobre os
totais do mapa. A parte do lote que é de B vai por `levar_lote` → `POST /lote` com o token dos nós. B a recebe como
`Quem::No`, vê que a partição é local e decide. O teste `c4_…` confere o status 200 e o id `banco/p1/1`.

**C5.** O `/saude` vem de `Ordem::Saude` sobre o ecossistema, que só tem as partições abertas localmente. Agora ele
também traz `"no"`. O teste `c5_…` confere que B tem 1 entrada em `banco/p1`, que A não lista `banco/p1` e que
`saude(B)["no"] == "b"`.

**C6.** `decisoes` é um vetor com uma posição por acontecimento. As recusas sem partição dona entram no lugar delas. A
parte local vai ao decisor e cada parte remota vai em uma thread. Depois, cada decisão volta para o índice original. O
teste `c6_…` manda um lote com p1, p0, p1, tipo desconhecido e p0. Ele confere os ids na ordem (`banco/p1/1`,
`banco/p0/1`, `banco/p1/2`, null, `banco/p0/2`) e a regra da quarta posição.

**C7.** Em `/ler`, `particao_da_leitura` acha a partição da entidade na fonte dona da relação. `em_outro_no` leva o
pedido ao dono com `http::alvo(pedido)` (caminho e consulta codificados de novo). B, como `Quem::No`, responde com o
valor dele. O teste `c7_…` escreve em B e lê `brl(77)` por A.

**C8.** `/por-que` usa o mesmo caminho do C7. O teste `c8_…` escreve em B e confere que A devolve a entrada
`banco/p1/1`.

**C9.** A conferência de autor (P15) fica no início de `escrever` para `Quem::Participante`, antes de dividir o lote e
antes de qualquer chamada a outro nó. O teste `c9_…` usa `t-risco` com uma emissão e confere o 403 e que B continua com
0 entradas em `banco/p1`.

**C10.** Em `/ler`, `quem.concedido(proposito)` roda antes de `particao_da_leitura` e `em_outro_no`. O teste `c10_…` usa
o propósito `medico` para uma entidade de B pelo nó A e confere o 403.

**C11.** Com `Quem::No` e uma partição que não é local, `escrever` devolve `nao_e_daqui` antes de gravar ou levar
qualquer parte. Na leitura, `em_outro_no` faz o mesmo. A resposta é 421 com `{"erro", "no": dono}`. O caminho com
`Quem::No` nunca chama `levar`, e por isso nenhum pedido anda em círculo. O teste `c11_…` cobre `/lote` em A (421,
`no = "b"`, B continua com 0 entradas) e `/ler` em B (421, `no = "a"`).

**C12.** Quando `http::chamar` falha (conexão recusada ou prazo vencido), `levar` devolve
`503 {"erro": "o nó b não respondeu…", "no": "b"}`. `levar_lote` repassa essa resposta como `Err`, e `escrever` a
propaga. O teste `c12_…` para B e confere o 503 e `no = "b"`.

**C13.** A parte local vai ao decisor de A sem depender de B, e quando o lote é todo local nenhuma thread remota é
criada. O teste `c13_…` para B e confere o 200 de uma escrita em `banco/p0`.

**C14.** Antes, `chave_do_acontecimento` indexava `tipos[…]` e `papeis[…]`, o que podia causar pânico. Agora
`particao_do_acontecimento` devolve uma recusa. Para tipo desconhecido, a regra é `tipo_desconhecido`. Sem a âncora, a
recusa é a que `decidir` dá sem ler estado (no teste, a regra `dados`), e se `decidir` aceitar vem `ancora_ausente`.
Nos dois casos a recusa carrega a regra que recusou. A porta responde 422 com essa decisão. O teste `c14_…` (porta)
confere o 422 e a regra nos dois casos, e logo depois uma emissão volta 200. No núcleo, `c14_…` confere as recusas e
que a partição não foi tocada. O critério pede "a regra que o recusou", e isso é atendido. O contrato técnico cita
`ancora_ausente` como nome da recusa, mas no caso testado a regra que aparece é `dados`.

**C15.** Em `escrever_lote`, uma partição ausente vira `io::Error` com `"a partição {fonte}/p{i} não está neste nó"` e
interrompe o laço. O teste `c15_…` (núcleo) manda um lote com p0 (presente) e p1 (ausente). Ele confere que o erro cita
`banco/p1`, que `banco/p0` ficou com 0 entradas e que a leitura do cartão de p0 dá `None`. Quem descarta o que já tinha
sido gravado em p0 é o tratamento de `erro` que já existia depois do laço, e esse trecho fica fora dos hunks do diff. A
asserção do teste cobre diretamente o comportamento que o critério pede.

## Execução como prova (ROTEIRO, decisão 5)

`cargo test --workspace --offline` em 3699d47: 261 testes, nenhuma falha. Destes, 15 são de `porta/tests/nos.rs`, com
dois nós que falam por TCP, e 3 são de `nucleo/tests/parte.rs`. `cargo clippy --workspace --all-targets -- -D warnings`
passa sem aviso.

A ressalva de C14 foi resolvida no texto da spec. O contrato técnico dizia que a recusa por falta de âncora se chama
`ancora_ausente`. Agora diz o que o código faz: devolve a recusa que a decisão daria, e só usa `ancora_ausente` se a
decisão aceitasse. Nenhum critério mudou.
