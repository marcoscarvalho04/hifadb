# 60-memoria-servidor-local

## Intenção
Um binário `memoria`, compilado na própria máquina, guarda a memória dos agentes num diretório local. Há um servidor
só por diretório: ele sobe quando algum cliente precisa e encerra sozinho quando fica ocioso. Nada é instalado como
serviço e nada sai da máquina.

## Depende de
56-especies-e-entidades

## Critérios
- [ ] **C1** `[infra]` — `cargo build --release -p memoria` gera o binário `memoria`.
- [ ] **C2** `[infra]` — `cargo check -p memoria --target aarch64-apple-darwin` passa sem erro.
- [ ] **C3** `[dados]` — `memoria/dominio.json` carrega no núcleo e declara as espécies `projeto`, `sessao`, `pagina`,
  `observacao` e `handoff`, cada uma com significado.
- [ ] **C4** `[persistencia]` — O diretório é `~/.memoria`, ou o de `MEMORIA_DIR` quando a variável existe.
- [ ] **C5** `[seguranca]` — Na primeira subida, o servidor cria um token aleatório de 32 bytes num arquivo que, em
  unix, só o dono lê e escreve (modo 0600). O diretório fica com modo 0700.
- [ ] **C6** `[seguranca]` — O servidor escuta só em `127.0.0.1`, e um pedido sem o token é recusado com 401.
- [ ] **C7** `[confiabilidade]` — Um segundo `memoria servir` sobre o mesmo diretório termina com código diferente de 0
  e uma mensagem que diz que já há servidor, sem abrir o registro.
- [ ] **C8** `[confiabilidade]` — Um `servidor.json` deixado por um processo morto não impede a subida: quem decide é
  a trava do arquivo, e não a existência do `servidor.json`.
- [ ] **C9** `[confiabilidade]` — Sem servidor no ar, `memoria estado` sobe um servidor em segundo plano, desligado do
  terminal, e responde em até 5 s.
- [ ] **C10** `[performance]` — Sem nenhum pedido por `ocioso_minutos` (padrão 30), o servidor encerra sozinho e libera
  a trava.
- [ ] **C11** `[persistencia]` — O que foi aceito antes de o servidor encerrar, por ociosidade ou por SIGTERM, está lá
  quando ele sobe de novo.
- [ ] **C12** `[observabilidade]` — `memoria estado` mostra o diretório, o endereço, a versão, os totais de páginas,
  sessões e observações e o atraso de cada leitor.
- [ ] **C13** `[privacidade]` — A configuração gerada não declara `vetores`, `nos`, `replica_de` nem `arrendamento`.

## Contrato técnico
- **A crate `memoria` entra no workspace e reaproveita a porta.** O servidor é `porta::Porta::iniciar` com uma
  configuração gerada no diretório: uma fonte `memoria` com 1 partição, um participante `memoria` com o propósito
  `lembrar`, e o domínio embutido no binário (`include_str!`). Não há protocolo novo: os clientes falam HTTP com a
  porta.
- **`<dir>/servidor.json`** guarda `{"endereco", "pid", "versao"}`. O servidor o escreve ao subir, numa porta TCP
  escolhida pelo sistema (`127.0.0.1:0`), e o apaga ao encerrar normalmente. O token fica à parte, em `<dir>/token`.
- **A trava é `std::fs::File::try_lock`** sobre `<dir>/trava`, mantida enquanto o processo vive.
- **O desligamento do terminal** usa `CommandExt::process_group(0)` em unix, com stdin, stdout e stderr nulos e o log
  em `<dir>/servidor.log`. No Windows, usado só para desenvolver, usa `creation_flags` com `DETACHED_PROCESS`.
- **As dependências** são as crates do workspace, `serde` e `serde_json`. Não há dependência que exija biblioteca do
  sistema.
- **O domínio** (o esboço; os nomes exatos são da implementação):
  - `projeto:<id>`: `nome`, `raiz`. O id é o remoto do git sem o host (`git@github.com:a/b.git` → `a/b`) ou, sem
    remoto, o nome da pasta. `projeto:_global` é reservado.
  - `sessao:<id do Claude Code>`: `projeto`, `inicio`, `fim`, `resumo` e `estado` (`aberta`, `encerrada` ou
    `interrompida`).
  - `pagina:<projeto>/<caminho>`: `projeto`, `caminho`, `titulo`, `corpo`, `tipo` (`nota`, `decisao`, `regra`,
    `armadilha`, `procedimento` ou `sessao`), `fixada`, `expira` e `acessos` (quantia).
  - `observacao:<sessao>/<n>`: `sessao`, `evento`, `ferramenta`, `origem` e `conteudo` (pessoal: vai ao cofre).
  - `handoff:<id>`: `projeto`, `texto`, `aberto` (quantia, com invariante `>= 0`) e `prazo`.

## Fora de escopo
- Sincronizar entre máquinas: a memória fica só na máquina do trabalho (decisão do humano).
- Serviço de launchd ou systemd: o servidor sobe sob demanda.
- Várias partições ou nós: o usuário é um só.

## Plano
1. `Cargo.toml` (membro `memoria`), `memoria/Cargo.toml` e `memoria/dominio.json`.
2. `memoria/src/diretorio.rs`: o diretório, o token, as permissões e a configuração gerada.
3. `memoria/src/servidor.rs`: `servir` com a trava, o `servidor.json` e o encerramento por ociosidade.
4. `memoria/src/cliente.rs`: acha ou sobe o servidor e faz pedidos com o token.
5. `memoria/src/main.rs`: os subcomandos `servir` e `estado`.
6. `memoria/tests/servidor.rs`: C3 a C13, cada teste com um `MEMORIA_DIR` próprio.

## Perguntas em aberto
