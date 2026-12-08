# 46-agregar-pela-porta

## Intenção
Quem quer saber "quem gastou mais", "quem trocou de partido" ou "quanto somam os deputados de um partido" pergunta à
porta uma vez: a projeção colunar, que já existe no núcleo, passa a andar na porta e responde, por entidade, o valor
vigente e quantas vezes ele mudou, ordenado, filtrado e somado.

## Depende de
45-travessia-seletiva

## Critérios
- [ ] **C1** `[porta]` — A porta mantém a projeção colunar lendo o fluxo de todas as partições pela `Malha`: com uma
  fonte de duas partições, `/agregar` traz as entidades das duas.
- [ ] **C2** `[porta]` — `/saude` traz `atraso.colunar`, e ele chega a 0 depois que as escritas param.
- [ ] **C3** `[nucleo]` — `GET /agregar?relacao&proposito` devolve, para cada entidade com afirmação na relação, o
  `ultimo` valor, a `contagem` de afirmações e o `instante` da última.
- [ ] **C4** `[nucleo]` — A resposta traz `total`: quantas entidades passaram nos filtros e, por unidade, a soma dos
  últimos valores quantia delas, inclusive das que ficaram fora do `maximo`.
- [ ] **C5** `[nucleo]` — Com `ordem=valor`, as entidades vêm do maior último valor quantia para o menor.
- [ ] **C6** `[nucleo]` — Com `ordem=contagem`, as entidades vêm da maior contagem para a menor; empate, e sem `ordem`,
  pela entidade.
- [ ] **C7** `[nucleo]` — Com `valor=<v>`, só entram as entidades cujo último valor é `v` (texto e referência como
  estão).
- [ ] **C8** `[nucleo]` — Com `entidades=<a>,<b>`, só entram essas entidades.
- [ ] **C9** `[porta]` — No máximo `maximo` entidades vêm (padrão 50), com `cortado` verdadeiro quando havia mais.
- [ ] **C10** `[privacidade]` — Afirmação de sensibilidade que o propósito não alcança não entra na contagem, no último
  valor nem no total.
- [ ] **C11** `[privacidade]` — Depois do esquecimento de um titular, ele não aparece em `/agregar`.
- [ ] **C12** `[porta]` — `/agregar` de relação fora da projeção colunar é recusado com 400 que nomeia os perfis de uso
  que a põem lá (`quente_pontual`, `historico_analitico`).
- [ ] **C13** `[seguranca]` — `/agregar` sem token, ou com propósito não concedido ao token, é recusado (401 e 403).
- [ ] **C14** `[dados]` — `exemplos/camara/dominio.json` põe `partido` (`historico_analitico`) e `total_de_despesas`
  (`quente_pontual`) na colunar; no nó carregado com o recorte, `/agregar?relacao=partido&ordem=contagem` traz
  `deputado:220633` com contagem 2 e último `partido:NOVO`.
- [ ] **C15** `[agente]` — O agente do ecossistema ganha a ferramenta `agregar`, e o texto de sistema diz para usá-la em
  rankings e totais sobre muitas entidades.

## Contrato técnico
- A colunar guarda afirmações, isto é, o valor da relação depois de cada efeito: numa relação com `+=` o último é o
  total, e somar afirmações de uma entidade não teria sentido. Por isso o agregado por entidade é último e contagem, e
  a soma é sobre os últimos.
- O último de uma entidade é a afirmação de maior instante; efeitos de uma mesma `(entidade, relação)` vêm da mesma
  partição, em ordem.
- `desde` e `ate` (instantes de escrita, como em `Colunar::linhas`) são aceitos e limitam as afirmações lidas.
- A colunar anda na thread dos leitores da porta, como a vizinhança, a busca e os avisos; a consulta lê os segmentos do
  disco a cada pedido.
- A chave de um valor (para `valor=` e para os grupos da spec 45) é uma só, `Valor::chave`.

## Fora de escopo
- Agrupar por outra relação (total por partido numa consulta só): o filtro `valor` mais o `total` respondem em duas.
- Mudar o formato dos segmentos colunares ou o dia como unidade de segmento.
- Médias, percentis e outras estatísticas.

## Plano
1. `nucleo/src/valor.rs`: `Valor::chave`; `nucleo/src/consulta.rs` passa a usá-la.
2. `nucleo/src/colunar.rs`: abrir e andar sobre `Vista`; `Colunar::por_entidade` e o pedido com filtros, ordem e
   máximo; testes em `nucleo/tests/colunar.rs` (C3–C8, C10, C11).
3. `porta/src/leitores.rs` e `porta/src/lib.rs`: a colunar na thread dos leitores, `Leitura::Agregar`, a rota
   `/agregar` e `atraso.colunar`; testes em `porta/tests/agregar.rs` (C1, C2, C9, C12, C13).
4. `exemplos/camara/dominio.json`, `ferramentas.py`, `agente.py`; `tests/test_camara.py` (C14) e
   `tests/test_agente_camara.py` (C15).

## Perguntas em aberto
