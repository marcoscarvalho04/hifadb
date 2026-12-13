# Veredito — 60-memoria-servidor-local

Base: a spec e o diff `d8577ab..HEAD` (commit 6a9633b). Nada foi compilado nem executado; o veredito vem só da leitura.

- **C1** — não verificável
- **C2** — não verificável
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

## Por quê

**C1.** O diff põe a crate `memoria` no workspace (`Cargo.toml`), com `memoria/src/main.rs`. O Cargo gera um binário
com o nome do pacote, e os testes usam `CARGO_BIN_EXE_memoria`. Mas o diff não traz saída de build, e eu não rodei
`cargo build --release -p memoria`.

**C2.** O diff mostra preparação para o alvo: a feature `tls` da porta passa a ser opcional, e a `memoria` a desliga
(`default-features = false`) para não depender de compilador C. O tratamento de sinal declara `signal` da libc em vez
de trazer crate nova. Só que o critério pede que um `cargo check` passe, e nada no diff mostra essa execução. O diff
também não mostra se `cofre` ou `nucleo` têm dependências que exigem biblioteca do sistema.

**C3.** `memoria/dominio.json` declara `projeto`, `sessao`, `pagina`, `observacao` e `handoff`, e cada uma tem
`significado` preenchido. O teste `c3_dominio_declara_as_especies` carrega o arquivo com `nucleo::Dominio::de_json` e
confere as cinco espécies e o significado de cada uma.

**C4.** `diretorio::resolver` devolve `MEMORIA_DIR` quando há valor e, se não há, `home_dir()/.memoria`. Há dois
testes unitários, um para cada caso, e o teste `c4` confere os arquivos dentro do `MEMORIA_DIR`. Ressalva: um
`MEMORIA_DIR` definido mas vazio é tratado como ausente (`!dir.is_empty()`) e cai em `~/.memoria`.

**C5.** O token sai de `cofre::bytes_aleatorios::<32>()` (OsRng) e é gravado em hexadecimal, com 64 caracteres. A
gravação é por `gravar_privado`: um temporário aberto com `create_new` e `mode(0o600)` em unix, depois um `rename`. O
token só é criado quando o arquivo não existe. `preparar` aplica `0o700` ao diretório. O teste `c5` confere o
tamanho, o 0600 do token e o 0700 do diretório em unix.

**C6.** A configuração gerada fixa `"endereco": "127.0.0.1:0"`. O teste `c6` confere que o endereço anunciado começa
por `127.0.0.1:` e que um `GET /saude` sem token recebe `HTTP/1.1 401`. Ressalva: segundo o comentário em
`porta/src/lib.rs`, a página do visualizador (spec 57) é servida sem token. Essa regra é anterior ao diff, e os dados
que a página mostra continuam exigindo o token.

**C7.** `servir` chama `travar` (`try_lock` sobre `<dir>/trava`) antes de criar o token, gerar a configuração e chamar
`Porta::iniciar`. Quando a trava está tomada, o processo devolve `Falha::JaHaServidor`, `main` imprime "já há servidor
da memória em …: nada foi aberto" e sai com `ExitCode::FAILURE`. O teste `c7` confere o código diferente de 0, a
mensagem e que o primeiro servidor continua no ar.

**C8.** `servir` não lê `servidor.json` para decidir nada: só a trava decide, e o sistema a solta quando o processo
morre. O teste `c8` deixa um `servidor.json` falso com pid inexistente e confere que o servidor sobe e responde.

**C9.** `memoria estado` chama `Cliente::conectar`. Quando nenhum servidor responde, ele lança `memoria servir` com
stdin, stdout e stderr nulos, `process_group(0)` em unix e `DETACHED_PROCESS` no Windows. Depois espera até 4,5 s
pela resposta, e o log vai para `servidor.log` via `registrar`. O teste `c9` mede menos de 5 s e confere que o servidor
segue no ar depois que o `estado` termina.

**C10.** O laço de `servir` termina quando `porta.ociosa_ha() >= ociosidade`. `ociosa_ha` é nova na porta e marca cada
pedido lido em `atender_conexao`. O padrão é `OCIOSO_MINUTOS_PADRAO = 30.0`. Ao sair, o processo para a porta, apaga
`servidor.json` e solta a trava. Os testes `c10_ocioso_encerra_e_libera_a_trava` e `c10_ocioso_padrao_de_30_minutos`
cobrem o encerramento, a trava livre e o padrão.

**C11.** Nos dois caminhos de encerramento (ociosidade, e SIGTERM/SIGINT por um tratador que só grava um atômico),
`porta.parar()` roda antes de o processo sair. Os testes `c11_aceito_sobrevive_a_ociosidade` e
`c11_aceito_sobrevive_ao_sigterm` (este só em unix) escrevem um projeto, deixam o servidor encerrar, sobem outro e leem
o valor de volta.

**C12.** `ler_estado` monta a saída com `diretorio`, `endereco` e `versao` (estes dois vêm do `servidor.json`),
`paginas`, `sessoes` e `observacoes` (de `/especies`) e `atraso` (de `/saude`). O teste `c12` confere cada campo e o
atraso dos cinco leitores.

**C13.** A configuração gerada tem só `endereco`, `diretorio`, `dominio`, `particoes`, `participantes` e
`ocioso_minutos`. O teste `c13` confere que `vetores`, `nos`, `replica_de` e `arrendamento` não aparecem.

## Execução como prova (ROTEIRO, decisão 5)

- **C1** — atendido. `cargo build --release -p memoria --offline`, com `memoria` recompilada: `Compiling memoria
  v0.1.0` e `Finished release profile in 2.17s`. Gera `target/release/memoria.exe` (5.111.808 bytes).
- **C2** — atendido. `cargo check -p memoria --target aarch64-apple-darwin --offline`, depois de
  `cargo clean -p memoria` para o alvo: `Checking memoria v0.1.0` e `Finished dev profile`, sem erro.
- Os testes da demanda: `cargo test -p memoria --offline` passa 3 testes de unidade e 12 de integração, sem falha.
  Os testes de `cofre` (18) e de `porta` também passam. As permissões 0600/0700 (C5) e o SIGTERM (C11) só rodam em
  unix; aqui foram compilados para `aarch64-apple-darwin`, e rodam de fato na primeira compilação no Mac.
