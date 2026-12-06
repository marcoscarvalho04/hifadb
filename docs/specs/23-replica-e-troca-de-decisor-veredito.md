# Veredito — 23-replica-e-troca-de-decisor

Base: a spec e o diff `14326a1..35a871e` em `nucleo/` e `porta/`. Só li o código; não rodei os testes.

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

- **C1** — `Ecossistema::replicar` tira a partição do id (`<fonte>/p<i>/...`) e entrega a `Particao::replicar`, que acrescenta e aplica pelo mesmo `aplicar` da recuperação. O teste `c1_replica_le_o_mesmo_que_a_origem` compara `ler` na réplica e na origem.
- **C2** — `Particao::replicar` pula a entrada com `posicao <= total` e devolve `InvalidData` quando `posicao != total + 1`. Nada depois da lacuna entra. Os testes cobrem a repetição (o total fica igual ao da origem) e a lacuna (erro e total 0).
- **C3** — `segmentos.sincronizar()` roda antes de devolver, até no caminho de erro. O teste `c3_reaberta_mantem_o_replicado` reabre e compara `total()` e o valor lido.
- **C4** — em `GET /fluxo`, quem não tem `participante.replica` recebe 403. O teste confirma 403 para `t-risco` e 200 para `t-replica`. Quem chega sem token recebe 401 antes, na autenticação; isso é anterior a ser participante.
- **C5** — com `replica_de`, a thread `replicar` pede os `Totais` locais e puxa `/fluxo` com `desde=<total>` para cada partição. Depois manda `Ordem::Replicar` ao decisor local. Na réplica, prazos, encaminhador e cartório só andam com `pode_decidir()`. O teste `c5` compara (fonte, índice, entradas) de todas as partições até ficarem iguais.
- **C6** — `/escrever` e `/lote` com `decidindo == false` devolvem 421 com `"decisor": <endereco de replica_de>`. Testado em `c6`.
- **C7** — `ate=` vira `Ordem::LerAte`. A leitura fica esperando até `particao.total() >= posição do id` e só então lê. Testado em `c7`, com o valor 777 lido na réplica.
- **C8** — quando o prazo vence (`esperar`, limitado a `ESPERA_MAXIMA`), a resposta é `Err(total)`. A porta transforma isso em 504 com `posicao` e sem `valor`. Testado em `c8`, com `banco/p0/999`.
- **C9** — com `replicas_exigidas > 0`, `responder_escrita` segura a resposta até `replicado[(fonte, i)] >= posição` de cada decisão aceita. A marca vem do `desde` de `/fluxo`, e a réplica só manda esse `desde` depois de ter replicado e sincronizado localmente. Vencidos os 5 s, a resposta é 503 e não aceita. O teste `c9` confere o total da réplica após cada 200.
- **C10** — `tomar` cria o arquivo com `create_new(true)`, e `AlreadyExists` devolve `None`. Um arquivo ainda vazio conta como válido (`vence_em = i64::MAX`). O teste `c10` põe 4 threads disputando a época 1 e espera 1 dono.
- **C11** — `renovar` encontra a época maior (`superado`) e zera `pode_decidir_ate`. A partir daí, `atender` responde às escritas com o prefixo `INDISPONIVEL`, que a porta transforma em 503. Prazos, encaminhador e cartório também param, e o registro não cresce. A época maior só é descoberta na renovação seguinte, até `duracao/4` depois. Pelo contrato, porém, uma época maior só é tomada depois do vencimento, e até lá o relógio (`valido_ate`) já parou o antigo. O teste `c11` força a época 2 e espera `DURACAO/2` antes de conferir 503 e o total igual.
- **C12** — a réplica tenta `tomar_se_livre` quando a volta não puxou nada. Isso inclui a origem parada, porque aí `obter` falha. A tomada só vale com a época mais alta vencida, e cria `n+1`. Depois liga `decidindo` e `pode_decidir_ate` e renova. O teste `c12` confere a escrita aceita e a época 2 com dono `b`.
- **C13** — vem do C9. Com réplica exigida, toda escrita respondida como aceita já estava na réplica antes da resposta, e a réplica só assume depois do vencimento, quando o antigo já parou de decidir. O teste `c13` confere o total e o valor final (`brl(4)`) na nova decisora.
- **C14** — a nova decisora decide sobre as partições que replicou, sem lacuna (C2), então a próxima posição é `total + 1`. O teste `c14` confere o id `banco/p0/<antes+1>`.
- **C15** — em `Porta::iniciar`, um decisor (sem `replica_de`) com `arrendamento` chama `tomar_se_livre`. Se volta `None`, devolve o erro `AddrInUse` antes de abrir o ouvinte. Testado em `c15`.

## Execução como prova (ROTEIRO, decisão 5)

`cargo test -p nucleo --test replicar`: `test result: ok. 3 passed; 0 failed` (C1–C3). `cargo test -p porta --test replica`: `test result: ok. 12 passed; 0 failed` (C4–C15), estável em três rodadas seguidas (cerca de 4,3 s cada, com as trocas de decisor reais e arrendamento de 600 ms). Workspace inteiro: nenhuma falha. `cargo clippy --workspace --all-targets -- -D warnings`: limpo. `uv run pytest -q`: 72 passed.
