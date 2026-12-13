# 65-memoria-sentido-no-binario

## Intenção
A memória acha páginas pelo sentido sem Python e sem rede: o modelo de embeddings roda dentro do próprio binário, e a
busca junta palavra e sentido numa ordenação só.

## Depende de
64-memoria-esquecimento

## Critérios
- [ ] **C1** `[infra]` — Com a feature `sentido`, `memoria` vetoriza no próprio processo, sem servidor de vetores.
- [ ] **C2** `[infra]` — Sem a feature `sentido`, `memoria` compila sem nenhuma dependência de aprendizado de máquina.
- [ ] **C3** `[infra]` — `cargo check -p memoria --features sentido --target aarch64-apple-darwin` passa.
- [ ] **C4** `[confiabilidade]` — Sem os arquivos do modelo em `<dir>/modelo/`, o servidor sobe, `memoria_buscar`
  funciona por palavra, e `memoria_semelhantes` devolve um erro que diz como obter o modelo.
- [ ] **C5** `[privacidade]` — Carregar e rodar o modelo não abre nenhuma conexão de rede.
- [ ] **C6** `[infra]` — `memoria modelo baixar` baixa os arquivos do modelo configurado e confere o SHA-256 fixado de
  cada um. É o único caminho de download, e nunca roda sozinho.
- [ ] **C7** `[dados]` — Para 5 textos fixos, o cosseno entre o vetor do binário e o vetor de referência gravado no
  repositório é de pelo menos 0,99.
- [ ] **C8** `[dominio]` — `memoria_semelhantes` devolve páginas pelo sentido, restritas ao projeto e a `_global`.
- [ ] **C9** `[dominio]` — Com o modelo presente, `memoria_buscar` junta os achados por palavra e por sentido numa
  ordenação só, por fusão de postos recíprocos (RRF).
- [ ] **C10** `[nucleo]` — O índice de vetores grava o nome do modelo. Abrir o índice com outro modelo o reconstrói, em
  vez de misturar vetores.
- [ ] **C11** `[privacidade]` — As observações nunca são vetorizadas: só as páginas.
- [ ] **C12** `[confiabilidade]` — Enquanto o índice é construído, `memoria_buscar` e os hooks continuam respondendo
  dentro dos seus prazos.
- [ ] **C13** `[performance]` — Vetorizar 100 textos de 200 caracteres leva menos de 10 s na máquina de
  desenvolvimento. O tempo no Mac fica registrado na medição.
- [ ] **C14** `[performance]` — `memoria_escrever_pagina` e os hooks não esperam a vetorização. A página é aceita na
  hora, a busca por palavra já a acha, e a busca por sentido passa a achá-la quando o índice alcança o fluxo
  (`atraso.vetores` em `memoria estado`).
- [ ] **C15** `[performance]` — A vetorização usa no máximo `sentido.threads` threads (padrão: metade dos núcleos,
  no mínimo 1). Em unix, a thread de vetores roda com prioridade reduzida (`nice` 10), para não disputar a CPU com o
  uso da máquina.

## Contrato técnico
- **O modelo padrão é o `intfloat/multilingual-e5-small`** (384 dimensões, multilíngue, cerca de 470 MB em
  safetensors), com os prefixos `query: ` e `passage: `. Ele foi escolhido no lugar do `BAAI/bge-m3`, que levou cerca
  de 7 textos/s na CPU desta máquina (spec 58). A configuração pode trocar o modelo.
- **A inferência é feita com `candle-core`, `candle-nn` e `candle-transformers`**, e a tokenização com
  `tokenizers`, as quatro atrás da feature `sentido`. A média dos tokens (mean pooling) e a normalização para norma 1
  seguem o cartão do modelo.
- **Os vetores de referência de C7** são gerados uma vez com `sentence-transformers`, no grupo `vetores` do
  `pyproject.toml`, e gravados em `memoria/tests/referencia.json`.
- **A porta passa a aceitar um vetorizador dentro do processo**, além do endereço HTTP da spec 58. A thread de vetores
  e o `nucleo::Vetores` (`preparar` e `concluir`) não mudam.
- **O C10 também resolve uma dívida registrada na homologação das specs 52–59.**

## Fora de escopo
- GPU e Metal: só CPU, para compilar igual em qualquer Mac.
- Vetorizar observações ou prompts.

## Plano
1. `nucleo/src/vetores.rs`: o nome do modelo no índice e a reconstrução ao trocar de modelo (C10).
2. `porta/src/vetores.rs`: a fonte de vetores dentro do processo.
3. `memoria/src/sentido.rs`, atrás da feature: a carga do modelo, a tokenização, o pooling e a normalização.
4. `memoria modelo baixar`, com os hashes fixados.
5. `memoria_semelhantes` e a fusão RRF em `memoria_buscar`.
6. `memoria/tests/sentido.rs`: C4, C7 a C12. Os testes que precisam do modelo são pulados, com aviso, quando ele não
   está no diretório.

## Perguntas em aberto
