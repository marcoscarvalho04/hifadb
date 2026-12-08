# 45-travessia-seletiva

## Intenção
Quem atravessa a partir de uma entidade com milhares de ligações pede só o que quer: os acontecimentos de certos
tipos, só os que também citam outra entidade, uma página de cada vez, ou a contagem e a soma agrupadas por papel ou por
dado, sem trazer cada acontecimento para fora.

## Depende de
44-achar-pelo-nome

## Critérios
- [ ] **C1** `[nucleo]` — Com `tipos`, a travessia só atravessa acontecimentos desses tipos: as entidades alcançadas só
  por outros tipos não aparecem.
- [ ] **C2** `[nucleo]` — Com `com: <entidade>`, a travessia só atravessa acontecimentos que também citam essa entidade
  (de `votacao:V` com `com: deputado:D`, só o voto de D em V).
- [ ] **C3** `[privacidade]` — Acontecimento de sensibilidade fora do propósito não é listado nem contado em grupo,
  mesmo que case com `tipos` e `com`.
- [ ] **C4** `[nucleo]` — Com `pular: n`, a lista de acontecimentos começa no (n+1)-ésimo atravessado, e a resposta traz
  `proximo` (o `pular` da página seguinte) quando há mais, e não traz quando a página é a última.
- [ ] **C5** `[nucleo]` — Páginas consecutivas (`pular` = `proximo` da anterior), juntas, são a lista inteira dos
  atravessados, sem repetição e sem falta, com o detalhe acompanhando cada página.
- [ ] **C6** `[nucleo]` — Com `agrupar_por: papel:<p>`, a resposta traz `grupos`: para cada entidade no papel `p`, quantos
  acontecimentos atravessados a têm nesse papel.
- [ ] **C7** `[nucleo]` — Com `agrupar_por: dado:<d>`, os grupos são os valores do dado `d` (texto como está), com a
  contagem de cada um.
- [ ] **C8** `[nucleo]` — Com `somar: <d>`, cada grupo traz a soma do dado quantia `d`, por unidade.
- [ ] **C9** `[nucleo]` — Os grupos vêm em ordem: com `somar`, da maior soma para a menor; sem, da maior contagem para a
  menor; empate pela chave.
- [ ] **C10** `[nucleo]` — Os grupos contam todos os acontecimentos atravessados, também os que ficaram fora da página.
- [ ] **C11** `[nucleo]` — No máximo `maximo_de_grupos` grupos (padrão 100) vêm, com `grupos_cortados` verdadeiro quando
  havia mais.
- [ ] **C12** `[porta]` — `POST /atravessar` aceita `tipos`, `com`, `pular`, `agrupar_por`, `somar` e
  `maximo_de_grupos`; `agrupar_por` que não começa com `papel:` ou `dado:` é recusado com 400 que nomeia a forma.
- [ ] **C13** `[dados]` — No nó carregado com o recorte de `tests/dados/camara/`, de `votacao:2432975-44` com
  `com: deputado:220633` e `detalhe`, volta um acontecimento só, o voto de Salles; e com `tipos: [voto_registrado]` e
  `agrupar_por: dado:voto`, a soma das contagens é o número de votos da votação.
- [ ] **C14** `[agente]` — A ferramenta `atravessar` do agente do ecossistema expõe `tipos`, `com`, `pular`,
  `agrupar_por` e `somar`, e o texto de sistema diz para filtrar e agrupar em vez de trazer tudo.

## Contrato técnico
- A ordem dos atravessados é a de hoje (por salto; dentro da entidade, por tipo e instante) e não muda entre páginas
  enquanto nada novo é escrito; uma escrita entre duas páginas pode deslocar a lista, e isso é aceito.
- `papel:<p>` agrupa pela entidade em `p`, papel do acontecimento ou referência nos dados (`Entrada::ligacoes`). Um
  acontecimento sem o papel ou sem o dado não entra em grupo nenhum.
- A chave de um dado: texto e referência como estão; booleano `true`/`false`; instante e quantia como número (quantia
  com a unidade: `1500 BRL`).
- `com` é resolvido pela vizinhança, antes de ler as entradas: o custo é o das ligações de `com`, não o de ler cada
  acontecimento da origem.
- `tempo`, `entidades` e `saltos` continuam limitando tudo; `acontecimentos` passa a ser o tamanho da página.

## Fora de escopo
- Filtrar por valor de dado (só os votos "Não"): agrupar responde quantos, e `com` responde de quem.
- Cursor estável entre escritas: a página é por posição.
- Agregação sobre o estado vigente de muitas entidades (quem gastou mais entre todos): é a spec 46.

## Plano
1. `nucleo/src/consulta.rs`: `Travessia::{tipos, com, pular, agrupar, maximo_de_grupos}`, `Agrupamento`, `Grupo`,
   `Resultado::{proximo, grupos, grupos_cortados}`; testes em `nucleo/tests/consulta.rs` (C1–C11).
2. `porta/src/lib.rs`: campos novos no pedido e na resposta de `/atravessar`, e o 400 (C12); teste em
   `porta/tests/porta.rs` ou `porta/tests/busca.rs`.
3. `exemplos/camara/ferramentas.py` e `agente.py`: os campos novos e o texto de sistema (C14); `tests/test_camara.py`
   (C13) e `tests/test_agente_camara.py` (C14).

## Perguntas em aberto
