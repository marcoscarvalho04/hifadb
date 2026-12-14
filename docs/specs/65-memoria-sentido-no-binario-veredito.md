# Veredito: 65-memoria-sentido-no-binario

Base: a spec e o diff `aade8cd..HEAD` limitado a `.`. Nada foi executado. Os testes que precisam do modelo são pulados
sem ele, e o diff não traz a saída de nenhuma execução deles. A única execução registrada é a medição de C13.

- **C1** — atendido
- **C2** — atendido
- **C3** — não verificável
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — não verificável
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — não atendido
- **C14** — atendido
- **C15** — atendido

## Por quê

**C1.** `memoria/src/sentido.rs` carrega o BERT com `candle` a partir de `<dir>/modelo/` e implementa
`porta::Vetorizador`. `servidor.rs` passa esse vetorizador a `Porta::iniciar_embutida`, que o usa no lugar do servidor
HTTP da spec 58 (`vetorizador.or_else(... configuracao.vetores ...)`). O teste `c8_semelhantes_...` sobe a memória sem
nenhum servidor de vetores.

**C2.** Em `memoria/Cargo.toml`, `candle-*`, `tokenizers` e `rayon` são `optional` e só entram pela feature
`sentido`. Fora dela entra só o `sha2`, que não é de aprendizado de máquina. `mod sentido` e o `vetorizador` real têm
`#[cfg(feature = "sentido")]`, e o caminho sem a feature devolve `None`. A compilação sem a feature não foi rodada.

**C3.** O diff não registra nenhum `cargo check --target aarch64-apple-darwin`. O código só de macOS
(`prioridade::macos`, com FFI para `pthread_setschedparam`) não compila na máquina de desenvolvimento, que é Windows.
Pelo diff, não há como saber se o check passa.

**C4.** Sem o modelo, `modelo::conferir` falha, o `vetorizador` registra "busca só por palavra" e a porta sobe sem
vetores. `memoria_buscar` trata o 404 de `/semelhantes` como `None`, e a busca segue só por palavra.
`memoria_semelhantes` devolve um erro de `sem_modelo` que manda rodar `memoria modelo baixar`, ou recompilar com
`--features sentido`. Esses caminhos são cobertos por `c4_sem_modelo_...` (que não precisa do modelo), por
`modelo::testes::c4_sem_marca_nao_ha_modelo` e por `sentido::testes::c4_sem_arquivos_falha_com_erro`.

**C5.** Para carregar o modelo, `sentido.rs` só lê arquivos locais (`fs::read`, mmap do safetensors e
`Tokenizer::from_file`). O `tokenizers` entra com `default-features = false`, sem o `http`. O diff do `Cargo.lock` não
traz nenhum crate de rede (`hf-hub`, `reqwest`, `ureq`, `hyper`, TLS). Já o teste que barra a rede com proxies mortos
só pegaria um cliente que respeita proxy: como prova, é fraco. O veredito vem da leitura do código.

**C6.** `memoria modelo baixar` chama `modelo::baixar` com o modelo de `diretorio.sentido()`. Para cada arquivo,
`baixar` baixa para um `.parcial`, compara com o SHA-256 fixado no `CATALOGO` (revisão fixa), descarta o arquivo que
não confere e só grava a marca quando todos conferem. Nenhum outro ponto do diff chama `baixar`: o servidor só chama
`conferir`. O teste `c6_baixar_descarta_o_que_nao_confere` cobre o hash errado, com um espelho `file://`.

**C7.** `memoria/tests/referencia.json` e `vetores/referencia.py` existem. O teste `c7_vetores_iguais_aos_de_referencia`
exige cosseno ≥ 0,99 para os 5 textos. Ele é pulado sem o modelo, e o diff não traz o resultado de nenhuma execução,
nem na medição. Pelo diff, não há como saber se o cosseno chega a 0,99.

**C8.** `memoria_semelhantes` pede `/semelhantes` com `especie=pagina`. Depois, `Alcance::pode_conter` filtra pelo id e
`Alcance::contem` filtra pelo projeto lido da página: ficam o projeto e `_global`, ou todos os projetos com `global`.
Há o teste unitário `spec65_c8_alcance_do_projeto_e_global` e o de integração `c8_semelhantes_...`. Observação: a
porta devolve no máximo 50 achados (`SEMELHANTES_DA_PORTA`), e a restrição ao projeto só vem depois desse corte.

**C9.** `buscar` junta os achados por palavra e por sentido em `fundir`, com a soma de 1/(60 + posto) por lista. Há o
teste unitário `spec65_c9_fusao_de_postos_reciprocos` e o de integração `c9_buscar_junta_palavra_e_sentido`. Quando
o sentido não responde em 2 s, a busca fica só com as palavras.

**C10.** `nucleo::Vetores::abrir` recebe uma `Indexacao` (modelo e relações) e a grava em `vetores/indexacao.json`. Se
a indexação gravada é outra, ou ilegível, `adotar` apaga `vetores.jsonl` e o leitor recomeça do início do registro. Há
os testes `c10_outro_modelo_refaz_o_indice`, `c10_c11_indexacao_gravada_e_so_paginas` e o de adoção. Ressalvas:

- Um índice sem `indexacao.json` (anterior à spec 65) é adotado por qualquer modelo que o abra, sem ser refeito.
- No caminho HTTP da spec 58, o "modelo" gravado é o endereço do servidor. Trocar o modelo atrás do mesmo endereço não
  refaz o índice.

Pelo diff, não há como confirmar a dívida citada da homologação das specs 52–59.

**C11.** O `vetorizador` da memória restringe as relações com vetor a `titulo` e `corpo`, e
`Vetores::abrir` filtra as relações por esse conjunto. O teste `c10_c11_...` gera observações por hooks e confere que
toda linha de `vetores.jsonl` é de uma entidade `pagina:` e de uma dessas duas relações. O teste
`c11_so_as_relacoes_escolhidas_ganham_vetor` cobre o núcleo.

**C12.** Os vetores rodam numa thread própria, que atende as consultas entre pedaços de 8 textos. `memoria_buscar` só
espera o sentido até 2 s (`PRAZO_DO_SENTIDO_NA_BUSCA`). O `atraso.vetores` do `/saude` deixou de pedir à thread dos
vetores: agora `Lidas` é publicada a cada lote e lida sem esperar a thread. O teste `c12_c14_...` mede a busca
(< 4 s) e o hook (< 2 s) com o índice atrasado. Ele é pulado sem o modelo, e o diff não traz nenhuma execução dele.

**C13.** A medição registra 2,99 s a 3,31 s na máquina de desenvolvimento, abaixo de 10 s. Mas o critério também exige
que o tempo no Mac fique registrado, e a medição traz "Tempo no Mac: _a medir_".

**C14.** A escrita grava no registro e volta: a vetorização é da thread dos vetores, que lê o fluxo depois.
`atraso.vetores` aparece no `/saude`, que `memoria estado` mostra. O teste `c12_c14_...` cobre os três pontos: escrita
< 2 s com o índice atrasado, busca por palavra que acha a página antes dos vetores, e busca por sentido que a acha
quando o atraso chega a 0.

**C15.** `sentido.threads` vem da configuração, e o padrão é metade dos núcleos, no mínimo 1. O teste
`spec65_c15_threads_padrao_e_metade_dos_nucleos` cobre o padrão. O conjunto `rayon` da vetorização tem esse número de
threads, e `RAYON_NUM_THREADS` e `CANDLE_NUM_THREADS` são limitados ao mesmo número antes de a porta subir.

A prioridade reduzida vale para as threads `sentido-*` (pelo `start_handler`), para as do conjunto do candle (por um
`execute` na carga) e para a thread dos vetores da porta (em `passagens`):

- **Linux:** `setpriority` com `nice` 10 na própria thread.
- **macOS:** `pthread_setschedparam` com a prioridade 31 − 10, que equivale ao `nice` 10 sem ser o `nice` literal.
- **Windows:** nada muda.

A conferência da prioridade no teste `c15_...` só roda em unix, e a máquina de desenvolvimento é Windows. A parte de
unix fica confirmada só pela leitura.

## Execução como prova (ROTEIRO, decisão 5)

Rodado sobre `8293d61`, com `memoria` recompilada.

- **C3** — atendido. `cargo check -p memoria --features sentido --target aarch64-apple-darwin --offline`:
  `Checking memoria v0.1.0` e `Finished dev profile in 9.63s`, sem erro.
- **C7** — atendido. Com `MEMORIA_MODELO` apontando para o modelo baixado e conferido, `cargo test -p memoria
  --features sentido --offline c7 -- --nocapture` passa `sentido::testes::c7_vetores_iguais_aos_de_referencia`, com
  `cosseno 1.000000` nos 5 textos de `memoria/tests/referencia.json`.
- **C13** — continua não atendido, e não volta para `codificar`. A parte desta máquina está atendida (de 2,99 s a
  3,31 s em `docs/medicoes/2026-12-13-memoria-sentido-no-binario.md`). A parte que falta, o tempo no Mac, só se mede
  no MacBook do humano: é insumo que falta, e sobe para a homologação. O teste de C15 também precisa rodar lá, porque
  o caminho do macOS só foi compilado.
