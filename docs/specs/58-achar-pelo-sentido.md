# 58-achar-pelo-sentido

## Intenção
Quem sabe do que uma coisa trata, mas não as palavras que ela usa, a acha: a porta mantém um índice de vetores dos
valores de texto e responde `GET /semelhantes` pelo sentido. O índice respeita o propósito, não vê conteúdo pessoal e
esquece o titular esquecido, como a busca por palavra (spec 44).

## Depende de
56-especies-e-entidades

## Critérios
- [ ] **C1** `[porta]` — Sem `vetores` na configuração do nó, `GET /semelhantes` responde 404 com um erro que diz que
  os vetores não estão configurados.
- [ ] **C2** `[porta]` — `GET /semelhantes?texto&proposito` devolve `{"semelhantes":[{"entidade","relacao","valor",
  "semelhanca","rotulo"}]}` em ordem decrescente de `semelhanca`.
- [ ] **C3** `[nucleo]` — Uma entidade aparece uma vez só na resposta, pelo valor dela mais semelhante ao texto.
- [ ] **C4** `[porta]` — `especie` restringe a resposta às entidades daquela espécie.
- [ ] **C5** `[porta]` — `maximo` limita a resposta; sem ele vêm até 10, e acima de 50 vale 50.
- [ ] **C6** `[privacidade]` — Um valor gravado por acontecimento de sensibilidade que o propósito não alcança não
  aparece na resposta daquele propósito.
- [ ] **C7** `[seguranca]` — `GET /semelhantes` sem token é recusado com 401, e com propósito não concedido ao token,
  com 403.
- [ ] **C8** `[privacidade]` — O valor de uma relação `pessoal` nunca é enviado ao servidor de vetores.
- [ ] **C9** `[privacidade]` — Depois de `titular_esquecido`, nenhum valor do titular aparece em `/semelhantes`.
- [ ] **C10** `[nucleo]` — Quando o valor de uma relação muda, o texto do valor antigo deixa de achar a entidade por
  aquela relação.
- [ ] **C11** `[performance]` — Um texto já vetorizado não volta ao servidor de vetores: nem repetido em outra entidade,
  nem depois de a porta reiniciar.
- [ ] **C12** `[confiabilidade]` — Com o servidor de vetores fora do ar, as escritas continuam aceitas e
  `/semelhantes` responde 503; quando ele volta, o índice alcança o fluxo sem perder valor.
- [ ] **C13** `[observabilidade]` — `/saude` traz `atraso.vetores`, e ele chega a 0 depois que as escritas param.
- [ ] **C14** `[infra]` — O servidor de vetores (`vetores/servir.py`) responde `POST /vetores` com um vetor de norma 1
  por texto, todos da mesma dimensão, lendo o modelo só do disco.
- [ ] **C15** `[dados]` — No nó da Câmara, com o `BAAI/bge-m3`, `/semelhantes?texto=reforma tributária&especie=
  proposicao` traz entre os 5 primeiros uma proposição cuja ementa cita o Imposto sobre Bens e Serviços.

## Contrato técnico
- **O modelo fica fora da porta.** `vetores/servir.py` (Python, `torch` e `transformers`, no grupo `vetores` do
  `pyproject.toml`) carrega o modelo do cache local, sem rede, e só transforma textos em vetores: não guarda nada e não
  vê propósito. Corpo: `{"textos": [...]}` → `{"modelo", "dimensao", "vetores": [[...]]}`. O vetor é o do token `[CLS]`,
  normalizado, como o `bge-m3` define para a busca densa.
- **O índice é um leitor do fluxo, no núcleo**: `nucleo::Vetores`, irmão de `nucleo::Busca`. Indexa o valor vigente
  de cada relação de texto não pessoal, com a sensibilidade do acontecimento que o escreveu. O núcleo não fala com a
  rede: `preparar` lê o fluxo e diz quais textos ainda não têm vetor, quem chama os vetoriza, e `concluir` grava.
- **A posição só anda depois do vetor.** Se vetorizar falha, o leitor desfaz a entrega (`desfazer`) e tenta na volta
  seguinte; nada é confirmado sem vetor gravado.
- **O que vai ao disco**: `vetores/vetores.jsonl`, uma linha por valor, com o vetor em base64 de `f32` little-endian
  só na primeira vez que o texto aparece. Ao abrir, as linhas são relidas em ordem, e um texto repetido reaproveita o
  vetor de antes.
- **Thread própria na porta** (`porta/src/vetores.rs`), como os avisos (spec 50): vetorizar bloqueia segundos, e as
  outras leituras não esperam por isso. Os textos vão ao servidor em pedaços de 32, e as consultas e o `/saude` são
  atendidos entre um pedaço e outro: nenhum deles espera a volta inteira.
- **O texto da consulta é vetorizado na thread da conexão**, e só o vetor vai ao leitor. Semelhança é o produto
  escalar entre vetores normalizados, varrendo o índice inteiro.
- **O rótulo vem de `rotulo_de`** (spec 56), e é nulo quando a espécie não declara rótulo.

## Fora de escopo
- Indexar acontecimentos inteiros, e não só valores de texto: na Câmara seriam 420 mil textos, cerca de 7 horas na
  CPU, para pouco ganho sobre as operações exatas.
- Trocar de modelo com o índice já feito: o índice não guarda o modelo, e trocar exige apagar `vetores/`.
- Reordenar com um *cross-encoder*: nesta volta, quem lê os candidatos e escolhe é o agente (spec 59).
- Índice aproximado (HNSW e afins): a varredura inteira de ~37 mil vetores cabe em milissegundos.
- Vários nós: o índice é de cada porta, como a busca.

## Plano
1. `vetores/servir.py` e o grupo `vetores` no `pyproject.toml` (C14). Teste em `tests/test_vetores.py`.
2. `nucleo/src/vetores.rs`: o leitor, o arquivo, a semelhança, o filtro por propósito e espécie (C3, C6, C9, C10, C11).
   `nucleo/Cargo.toml` ganha `base64`.
3. `porta/src/vetores.rs`: a thread, o cliente que chama o servidor, a falha que não confirma posição (C12).
   `porta/src/lib.rs`: `vetores` na configuração, a rota `GET /semelhantes` (C1, C2, C4, C5, C7), `atraso.vetores`
   (C13). Testes em `porta/tests/semelhantes.rs`, com um servidor de vetores falso que registra os textos que recebe
   (C8, C11).
4. `exemplos/camara/no.json`: o endereço do servidor de vetores. Execução na Câmara (C15).

## Perguntas em aberto
