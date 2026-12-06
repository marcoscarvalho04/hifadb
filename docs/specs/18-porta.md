# 18-porta

## Intenção
Sistemas e agentes falam com o ecossistema pela rede, em HTTP/1.1 com JSON. A porta autentica o participante, confere que ele escreve em nome próprio e lê só com propósito que lhe foi concedido. Ela junta as escritas de chamadores concorrentes num lote só por partição e mantém os leitores do fluxo andando sozinhos. Quem espera uma mudança fica com a conexão aberta até ela chegar (ARQUITETURA 2; MANIFESTO P14, P15, P18; ROTEIRO, decisões 2 e 3).

## Depende de
17-avisos

## Critérios
- [ ] **C1** `[arquitetura]` — A porta é o crate `porta/` num workspace com o `nucleo/`, e o `nucleo/Cargo.toml` continua com as mesmas três dependências.
- [ ] **C2** `[seguranca]` — Uma chamada sem `Authorization: Bearer <token>` de um participante declarado recebe 401.
- [ ] **C3** `[seguranca]` — `POST /escrever` com `autor` diferente do nome do participante autenticado recebe 403, e nada é gravado.
- [ ] **C4** `[dominio]` — `POST /escrever` aceito responde 200 com `{"aceita": true, "id"}`; depois dele, `GET /ler?entidade=&relacao=&proposito=` devolve o valor novo.
- [ ] **C5** `[dominio]` — Uma escrita recusada responde 422 com a regra e o motivo da recusa.
- [ ] **C6** `[performance]` — Com 64 chamadores concorrentes escrevendo na mesma partição, o número de sincronizações da partição é menor que o de escritas aceitas.
- [ ] **C7** `[performance]` — Com 64 chamadores concorrentes numa partição, a porta aceita pelo menos 5.000 escritas por segundo nesta máquina (medido em `porta/examples/medir.rs`).
- [ ] **C8** `[seguranca]` — `POST /atravessar` com propósito que não foi concedido ao participante recebe 403.
- [ ] **C9** `[dominio]` — `POST /atravessar` com propósito concedido devolve as entidades, os acontecimentos, a interrupção e o frescor.
- [ ] **C10** `[dominio]` — Sem nenhuma chamada além da escrita, a vizinhança e os avisos alcançam a escrita em até 1 segundo.
- [ ] **C11** `[dominio]` — `GET /avisos?desde=N&esperar=ms` com a conexão aberta responde assim que chega o aviso N, antes do prazo; sem aviso, responde lista vazia quando o prazo vence.
- [ ] **C12** `[seguranca]` — `POST /inscrever` com propósito que não foi concedido ao participante recebe 403, e um participante só lê os avisos da própria inscrição.
- [ ] **C13** `[dominio]` — JSON malformado responde 400, rota desconhecida responde 404, e corpo acima de 1 MiB responde 413.
- [ ] **C14** `[dominio]` — Duas chamadas na mesma conexão (keep-alive) são respondidas em ordem.
- [ ] **C15** `[persistencia]` — Depois de `Porta::parar` e de abrir de novo no mesmo diretório, toda escrita respondida como aceita está lá.

## Contrato técnico
- Só a biblioteca padrão para rede e threads: `std::net` e uma thread por conexão. Dependências do crate `porta`: `nucleo`, `serde` e `serde_json`.
- Um único decisor: uma thread dona do `Ecossistema`, que recebe os pedidos por canal. A cada volta, ela junta todas as escritas que chegaram num só `escrever_lote` e responde cada chamador com a própria decisão, depois do sync. Quando não chega nada, ela processa os leitores (encaminhador, cartório se houver acordos, vizinhança, avisos) e os prazos.
- Configuração em JSON: `{"endereco", "diretorio", "dominio": <caminho>, "particoes": {fonte: n}, "participantes": {<token>: {"nome", "propositos": [..]}}}`. O nome do inscrito é derivado do participante de forma injetiva: fora de `[a-z0-9]`, cada byte vira `_` e dois dígitos hexadecimais.
- `GET /ler` e `GET /por-que` pedem `proposito` concedido ao participante, como a travessia.
- Rotas: `POST /escrever`, `POST /lote`, `GET /ler`, `GET /por-que`, `POST /atravessar`, `POST /inscrever`, `GET /avisos`, `GET /saude`.

## Fora de escopo
- TLS e rotação de tokens: a porta escuta em endereço local. Cifrar o canal é trabalho de quem a expõe.
- Filtro de sensibilidade na superfície (`ler`, `por-que`): o propósito é conferido como concedido, mas o conteúdo sensível só se protege de fato com o cofre (spec 20).
- Várias máquinas: a porta roteia para as partições do processo. Rotear entre máquinas vem com a spec 23.

## Plano
1. `Cargo.toml` da raiz com o workspace (C1).
2. `porta/src/http.rs`: leitura de pedido e escrita de resposta HTTP/1.1, com keep-alive e limite de corpo (C13, C14).
3. `porta/src/decisor.rs`: a thread dona do ecossistema, os lotes, os leitores em segundo plano e a espera por avisos (C4–C6, C10, C11, C15).
4. `porta/src/lib.rs`: configuração, autenticação, rotas (C2, C3, C8, C9, C12).
5. `porta/tests/porta.rs` e `porta/examples/medir.rs` (C7).

## Perguntas em aberto
