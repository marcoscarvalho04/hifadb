# 27-containers — veredito

Base: a spec `docs/specs/27-containers.md` e o diff `cd9a992..HEAD` (Dockerfile, .dockerignore, README,
implantacao/). Nenhum comando foi executado, e o diff não traz saída de execução do `cenario.py`. Também não traz
código da porta. Por isso, um critério que depende de execução ou do comportamento da porta ficou como "não
verificável", mesmo quando o cenário o confere.

- **C1** — não verificável
- **C2** — atendido
- **C3** — não verificável
- **C4** — atendido
- **C5** — não verificável
- **C6** — não verificável
- **C7** — não verificável
- **C8** — não verificável
- **C9** — não verificável
- **C10** — não verificável
- **C11** — não verificável
- **C12** — não verificável

## Porquê

- **C1.** O `Dockerfile` está na raiz e tem dois estágios. Compila em `rust:1-slim-bookworm` com `cargo build --release --locked -p porta`, usa cache do registro de crates e do `target`, e copia `conformidade/` para o `build.rs`. Assim, o Rust da máquina não entra na construção. O `.dockerignore` deixa de fora `src`, `tests`, `docs` e `implantacao`, mas não deixa de fora `nucleo`, `porta`, `cofre`, `conformidade` nem os `Cargo.*`. Não dá para saber se a construção termina: isso depende do manifesto do workspace e dos caminhos que o `build.rs` lê, que estão fora do diff. A conferência do cenário (`tamanho > 0`) só passaria depois de rodar o build.
- **C2.** O estágio de execução cria o usuário `porta` (uid 10001, `--system`) e declara `USER porta` antes do `ENTRYPOINT`. O cenário confere isso com `id -u` dentro da imagem.
- **C3.** O tamanho só aparece depois do build. A base é `debian:bookworm-slim` com um único binário, e o cenário compara o tamanho com 150 MB. Não há medição registrada.
- **C4.** O `docker-compose.yml` declara `no-a`, `no-b` e `no-c` a partir da mesma âncora `x-no`, que define `image: novo-db/porta:local`. Cada nó monta um volume nomeado próprio em `/dados` (`dados-a`, `dados-b`, `dados-c`). As portas publicadas são 7001, 7002 e 7003, com `init: true`, como pede o contrato.
- **C5.** As configurações dão a cada nó as suas partições: a tem `banco/p0` e `cartorio/p0`, b tem `banco/p1`, c tem `banco/p2` e `marketplace/p0`. Isso está de acordo com o "Mapa" do contrato. O cenário compara o `/saude` de cada nó com esse mapa. Não dá para saber, só pelo diff, o que o `/saude` da porta devolve.
- **C6.** O cenário escreve em cada partição do banco por um nó que não é o dono dela e espera um id que comece com `banco/p<i>/`. O roteamento é da porta (spec 26), que não está no diff.
- **C7.** O cenário lê os três cartões nos três nós e compara com o valor escrito. O resultado depende da porta.
- **C8.** O cenário grava a reserva no nó c, o pedido no nó a e a captura no nó b, e espera o acordo chegar a `confirmado`. Chegar a esse estado depende do cartório e da porta, fora do diff.
- **C9.** O cenário para o `no-b` e espera 503 com `corpo["no"] == "b"`. O nome do campo da resposta e o código são da porta, que não aparece no diff.
- **C10.** O cenário, com b parado, escreve em `banco/p0` pelo nó c e espera 200. O resultado depende da execução.
- **C11.** O cenário remove o `no-b`, sobe ele de novo com o mesmo volume `dados-b` (volume nomeado, que `rm -f` não apaga) e espera ler o valor `brl(101)` gravado antes. Ler o valor de volta depende de a porta persistir em `/dados`, o que o diff não mostra.
- **C12.** O `init: true` existe para o sinal chegar ao processo, e o cenário mede o `docker compose stop no-b` contra 5 s. Parar a tempo depende de a porta tratar o SIGTERM, e não há medição registrada.

## Execução como prova (ROTEIRO, decisão 5)

Os critérios não verificáveis só se provam executando. Rodei `python implantacao/cenario.py` em 30e7408, com o Docker
24.0.7 desta máquina (Windows 11, Docker Desktop sobre WSL2). Ele terminou com código 0. A saída, inteira:

```text
ok    C1 a imagem é construída na raiz do repositório 
ok    C2 o processo roda sem ser root 
ok    C3 a imagem tem menos de 150 MB (75 MB)
ok    C4 os três nós usam a mesma imagem, cada um com volume próprio ({'novo-db/porta:local'}, ['dados-a', 'dados-b', 'dados-c'])
ok    C4 os três nós sobem 
ok    C5 o nó a lista só as suas partições ['banco/p0', 'cartorio/p0']
ok    C5 o nó b lista só as suas partições ['banco/p1']
ok    C5 o nó c lista só as suas partições ['banco/p2', 'marketplace/p0']
ok    C6 escrita em b para banco/p0 volta com id de lá banco/p0/1
ok    C6 escrita em c para banco/p1 volta com id de lá banco/p1/1
ok    C6 escrita em a para banco/p2 volta com id de lá banco/p2/1
ok    C7 o nó a lê o cartão de banco/p0 {'valor': {'t': 'quantia', 'q': 10000, 'u': 'BRL'}}
ok    C7 o nó b lê o cartão de banco/p0 {'valor': {'t': 'quantia', 'q': 10000, 'u': 'BRL'}}
ok    C7 o nó c lê o cartão de banco/p0 {'valor': {'t': 'quantia', 'q': 10000, 'u': 'BRL'}}
ok    C7 o nó a lê o cartão de banco/p1 {'valor': {'t': 'quantia', 'q': 10100, 'u': 'BRL'}}
ok    C7 o nó b lê o cartão de banco/p1 {'valor': {'t': 'quantia', 'q': 10100, 'u': 'BRL'}}
ok    C7 o nó c lê o cartão de banco/p1 {'valor': {'t': 'quantia', 'q': 10100, 'u': 'BRL'}}
ok    C7 o nó a lê o cartão de banco/p2 {'valor': {'t': 'quantia', 'q': 10200, 'u': 'BRL'}}
ok    C7 o nó b lê o cartão de banco/p2 {'valor': {'t': 'quantia', 'q': 10200, 'u': 'BRL'}}
ok    C7 o nó c lê o cartão de banco/p2 {'valor': {'t': 'quantia', 'q': 10200, 'u': 'BRL'}}
ok    C8 passo reserva aceito banco/p0/3
ok    C8 passo pedido_criado aceito marketplace/p0/1
ok    C8 passo captura aceito banco/p0/4
ok    C8 o acordo entre nós chega a confirmado 
ok    C12 o nó b para em menos de 5 s (0.7 s)
ok    C9 escrita para banco/p1 com b parado volta 503 nomeando b (503, {'erro': 'o nó b não respondeu: failed to lookup address information: Temporary failure in name resolution', 'no': 'b'})
ok    C10 escrita para banco/p0 com b parado volta aceita (200, 'banco/p0/5')
ok    C11 o nó b recriado sobe 
ok    C11 o nó b recriado devolve o que tinha {'valor': {'t': 'quantia', 'q': 10100, 'u': 'BRL'}}
todas as conferências passaram
```

O cenário sobe tudo do zero (`docker compose down -v` e depois `up`), e cada conferência é feita pela porta publicada no
host, de fora dos containers.

Para C1: a primeira construção da imagem falhou, porque o `build.rs` do núcleo lê `conformidade/` e o diretório estava
fora do contexto. Corrigido no mesmo commit (`COPY conformidade` e `.dockerignore`), ela passou a ser construída em 18 s
com o cache.

Para C9: com o container parado, o Docker tira o nome `no-b` do DNS da rede. Por isso o 503 diz "failed to lookup
address", e não "connection refused". Nos dois casos, a resposta nomeia o nó b.
