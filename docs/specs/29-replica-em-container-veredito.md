# Veredito — 29-replica-em-container

Base: a spec e `git diff c53b240..HEAD -- .`. Os testes e o cenário não foram executados; o veredito vem da leitura do
código e da prova escrita (`porta/tests/replica_entre_nos.rs` e `implantacao/troca.py`).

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

## Porquê

- **C1** — A réplica (`replica_de` configurado, arrendamento de outro dono) recusa a escrita com 421 e `decisor`.
  `c1_replica_recusa_escrita_com_o_endereco_do_decisor` confere `decisor == eb`. `troca.py` confere 421 e
  `decisor == "no-b:7000"` contra o container.
- **C2** — `c2_replica_acompanha_o_no_b` manda três escritas ao nó A, confere o total do nó B (3) e espera a réplica
  chegar a ele. `troca.py` faz o mesmo em `banco/p1`, com prazo de 20 s.
- **C3** — `chamar_no` tenta `no-b` e depois `no-b-replica`. Um endereço que recusa a conexão é pulado, e um 421 com
  `decisor` também. Enquanto só réplicas respondem, `levar` devolve 503 com `"no"`. A prova (`troca` no teste,
  `escrever_depois_da_troca` no cenário) repete a escrita até ela voltar 200 / `aceita: true`.
- **C4** — Com `replicas_exigidas: 1` (no teste e em `no-b-com-replica.json`), o que o nó B aceitou já está na
  réplica. No teste, `OUTRO_CARTAO` é lido com 7. No cenário, dois dos três cartões são lidos com o valor deles. O
  cartão sobrescrito pela escrita da troca é lido com o valor novo (8). Esse é o valor vigente dele, e o critério não
  exige que uma escrita sobrescrita depois continue legível.
- **C5** — O teste e o cenário guardam o total da partição do nó B antes da parada. Os dois conferem que o `id` da
  primeira escrita aceita depois da troca é `<partição>/<total+1>`.
- **C6** — `c6_replica_diz_que_decide_depois_da_troca` vê `decidindo: false` antes da troca e `true` depois. O cenário
  confere `true` depois da troca.
- **C7** — O teste cobre só a partição do nó A (`marketplace/p0` via `t-checkout`). Como a spec prevê, o nó C fica
  só no cenário: `troca.py` escreve em `banco/p0` (nó A) e `banco/p2` (nó C) com `no-b` parado e confere 200.
- **C8** — Na `Malha`, `http::obter(mapa.endereco(dono))` virou `chamar_no`. Com o nó B parado, o fluxo de
  `banco/p*` do nó B passa a ser puxado da réplica. O teste e o cenário esperam no `/avisos` do nó A o aviso de
  `limite_disponivel` com 8 para o cartão escrito na troca.
- **C9** — No teste, `Porta::iniciar` com a configuração do nó B devolve erro enquanto a réplica decide. No cenário,
  `docker start no-b` deve deixar o container `exited` com código diferente de 0.
- **C10** — Em `replicar`, a réplica só chama `tomar_se_livre` quando `arrendamento::mais_alta` devolve `Ok(Some(_))`:
  sem época, ela espera. `c10_replica_que_sobe_antes_nao_toma_o_lugar_do_no_b` sobe a réplica, espera
  2 × `DURACAO_MS` e sobe o nó B. Depois confere `decidindo` (B true, réplica false) e uma escrita aceita. O cenário faz
  o mesmo com 5 s de espera, mais que o arrendamento de 2 s.
- **C11** — `http::chamar` passou a resolver o nome numa thread à parte, com `recv_timeout` de até 250 ms
  (`ESPERA_PARA_CONECTAR`), e a conectar com o mesmo prazo. Os leitores entre nós (`Malha`, `levar`) passam por
  `chamar`. O cenário sobe só `no-b-replica`, quando `no-a`, `no-b` e `no-c` ainda não existem. Depois mede três
  `/saude` e confere que todos levam menos de 2 s e o último volta 200. Pelo diff não dá para ver se o laço de
  replicação até `no-b` (`replica_de`) também passa por `http::chamar`. Mas ele não fica no caminho do `/saude`, e o
  cenário mede o tempo de ponta a ponta.

## Execução como prova (ROTEIRO, decisão 5)

O veredito leu o código sem rodar nada. Seguem as duas provas executadas.

No mesmo processo, `cargo test -p porta --test replica_entre_nos`:

```
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.62s
```

O C10 foi conferido também ao contrário: sem a exigência de uma época anterior, o teste falha com `outro decisor tem o arrendamento válido`.

Contra os containers, `python implantacao/troca.py`:

```
ok    C11 a réplica sozinha responde /saude em menos de 2 s [0.3, 0.0, 0.0]
ok    C10 com a réplica subindo antes, o nó b decide e a réplica não {'b': True, 'r': False}
ok    C1 escrita na réplica volta 421 com o endereço do decisor
ok    C2 a réplica chega ao total do nó b 3
ok    C7 escrita para banco/p0 (nó a) com b parado aceita (200, 'banco/p0/1')
ok    C7 escrita para banco/p2 (nó c) com b parado aceita (200, 'banco/p2/1')
ok    C3 escrita para banco/p1 pelo nó a aceita depois da troca (1.2 s)
ok    C4 o nó a lê cartao:3 com o valor dele {'valor': {'t': 'quantia', 'q': 800, 'u': 'BRL'}}
ok    C4 o nó a lê cartao:4 com o valor dele {'valor': {'t': 'quantia', 'q': 700, 'u': 'BRL'}}
ok    C4 o nó a lê cartao:5 com o valor dele {'valor': {'t': 'quantia', 'q': 300, 'u': 'BRL'}}
ok    C5 a primeira escrita depois da troca tem a posição seguinte ('banco/p1/4', 3)
ok    C6 a réplica diz decidindo: true
ok    C8 o inscrito no nó a recebe o aviso do limite aceito pela réplica
ok    C9 o nó b iniciado de novo não sobe como decisor ('exited', 1, '... não abriu: outro decisor tem o arrendamento válido')
todas as conferências passaram
```

Sobre a ressalva do C11: o laço da réplica chama o nó B por `http::obter`, que passa por `http::chamar` e, com isso, pelo mesmo `resolver` com prazo de 250 ms. Por isso a troca caiu de 8,0 s, quando o DNS ainda não tinha prazo, para 1,2 s.
