# 18-porta — veredito

Base: `docs/specs/18-porta.md` e `git diff dde3e91..efe940c -- .`. Leitura estática do diff: nada foi executado. Comportamentos do `nucleo` que o diff não mostra, como `escrever_lote` sincronizar uma vez por chamada ou `Avisos::receber`, foram tomados como o diff os usa.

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

**C1.** O `Cargo.toml` da raiz declara `[workspace] members = ["nucleo", "porta"]`, e `porta/Cargo.toml` é um crate próprio. O diff não toca `nucleo/Cargo.toml`; só o `Cargo.lock` foi movido para a raiz. O teste `c1_...` lê as dependências do núcleo e exige exatamente `crc32fast`, `serde` e `serde_json`.

**C2.** Em `lib.rs::responder`, o participante vem de `Authorization` com prefixo `Bearer ` e um token presente em `participantes`; sem isso, a resposta é `401`. O teste cobre três casos: sem cabeçalho, token inventado e `POST /escrever` sem token. A autenticação só roda depois da validação HTTP e da checagem de rota. Por isso, um pedido HTTP malformado (400), um corpo grande demais (413) ou uma rota desconhecida (404) recebem esses códigos antes do 401. Nas rotas da porta, a chamada sem token recebe 401.

**C3.** A função `escrever` recusa com `403` qualquer acontecimento cujo `autor` difere de `participante.nome`. Isso acontece antes de mandar a ordem ao decisor, então nada chega a `escrever_lote`. Vale para `/escrever` e para `/lote`. O teste confirma o 403 e confirma que `limite_disponivel` continua `null`.

**C4.** Uma decisão `Aceita` vira `{"aceita": true, "id", "efeitos"}` com status 200. O chamador só recebe a resposta depois que `escrever_lote` retorna. Como `Ordem::Ler` passa pela mesma thread do decisor, a leitura seguinte já enxerga o valor. O teste lê `brl(5000)` logo após a escrita.

**C5.** Uma decisão `Recusada` em `/escrever` responde `422` com `regra`, `versao`, `motivo` e `detalhes`. O teste força uma reserva acima do limite e exige `regra` e `motivo` não vazios. Já `/lote` responde 200 com uma decisão por item, inclusive as recusadas. O critério fala da escrita isolada, e a spec não fixa o status do lote.

**C6.** Em `decisor::rodar`, cada volta faz `recv_timeout(5ms)` seguido de `try_iter()`. Depois, `atender` junta todas as `Ordem::Escrever` num único `escrever_lote` e reparte as decisões entre os chamadores. O teste usa 64 threads com 20 escritas cada e exige que as sincronizações do `banco` sejam menos que as 1280 escritas aceitas. A medição registrada deu 219 sincronizações para 12.800 escritas.

**C7.** `porta/examples/medir.rs` roda 64 chamadores com conexão mantida, cada um fazendo 200 escritas numa partição. `docs/medicoes/2026-12-06.md` registra 21.908 escritas por segundo, acima de 5.000. Este veredito não refez a medição.

**C8.** Em `/atravessar`, `concedido(participante, &p.proposito)` responde `403` quando o propósito não está entre os do participante. O teste pede `medico` com `t-risco`, que só tem `atendimento`, e recebe 403.

**C9.** `resultado_json` devolve `entidades`, `acontecimentos`, `interrompida` e `frescor`, além de `acontecimentos_cortados`, `detalhe` e `ultimo_salto_completo`. O teste confere `entidades[CARTAO] == 0`, um acontecimento, a chave `interrompida` presente e `frescor` não vazio.

**C10.** O laço do decisor gira pelo menos a cada 5 ms. A cada 50 ms (`INTERVALO_DOS_LEITORES`) ele chama `andar_leitores`, que processa prazos, encaminhador, cartório, vizinhança e avisos, sem depender de chamada de leitor. O teste escreve e depois só consulta. Ele exige que a travessia mostre o acontecimento e que `/avisos` traga um aviso, tudo dentro de 1 segundo desde a escrita.

**C11.** `Ordem::Avisos` entra em `esperando`. A cada volta, `responder_esperas` responde assim que `receber` traz algo, ou responde com lista vazia quando o prazo vence. Como as voltas têm no máximo 5 ms e os avisos andam a cada 50 ms, a resposta sai pouco depois de o aviso chegar. A espera tem teto de 30 s (`ESPERA_MAXIMA`). O teste cobre os dois casos: lista vazia depois de pelo menos 300 ms, e aviso na posição 0 em menos de 2 s, com prazo de 10 s.

**C12.** `/inscrever` passa por `concedido` com o propósito da inscrição e responde 403 se não for concedido. Tanto `/inscrever` quanto `/avisos` usam `nome_do_inscrito(participante)`, derivado do participante autenticado. Nenhum parâmetro do pedido escolhe outra inscrição. O teste confirma o 403 com `medico`, um aviso para `t-risco` e lista vazia para `t-emissor`. A troca de `:` por `-` segue o contrato técnico.

**C13.** Um corpo que não é JSON válido responde `400` com "JSON inválido", e um pedido HTTP malformado também responde 400. Um caminho fora das oito rotas responde `404`. Um `Content-Length` acima de `LIMITE_DO_CORPO` (1 MiB, `1 << 20`) responde `413` sem ler o corpo. O teste cobre os três.

**C14.** `atender_conexao` lê e responde em laço na mesma conexão, um pedido por vez. A conexão só fecha com `Connection: close`, erro ou ociosidade. Isso mantém as respostas em ordem. O teste faz uma escrita e uma leitura na mesma conexão e confere as duas.

**C15.** `Porta::parar` manda `Ordem::Parar` e espera o decisor terminar. As escritas que chegam na mesma volta do `Parar` são decididas antes dele, porque `atender` processa as escritas primeiro. Uma escrita que chega depois recebe 503 e nunca aparece como aceita. Ao sair da thread, o decisor solta o `Ecossistema`. O teste grava 50 escritas, chama `reabrir` (que faz `parar` e depois `iniciar` no mesmo diretório) e lê as 50 de volta.

## Execução como prova (ROTEIRO, decisão 5)

`cargo test -p porta`: `test result: ok. 15 passed; 0 failed`, com C6 medido nos 64 chamadores (1.280 escritas aceitas, com menos sincronizações que escritas). C7: `cargo run --release --example medir -p porta` deu 21.908 escritas/s, registrado em `docs/medicoes/2026-12-06.md`.

Ressalva de C12 corrigida depois do veredito: o nome do inscrito passa a ser derivado de forma injetiva (`_` mais o código hexadecimal de cada byte fora de `[a-z0-9]`). O teste `c12_inscritos_de_nomes_parecidos_nao_se_confundem` prova que `agente:risco` e `agente-risco` têm inscrições distintas. As ressalvas de C2 e C5 descrevem o comportamento declarado: rota desconhecida vale 404 antes da autenticação, e o lote responde uma decisão por item.
