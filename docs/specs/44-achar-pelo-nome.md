# 44-achar-pelo-nome

## Intenção
Quem só sabe o nome de uma coisa a acha: a porta responde quais entidades têm um valor de texto com as palavras
pedidas, e uma travessia que parte de uma entidade de que nada se sabe diz isso, em vez de voltar vazia em silêncio.

## Depende de
43-agente-na-camara

## Critérios
- [ ] **C1** `[nucleo]` — Um leitor do fluxo (`nucleo::Busca`) acha a entidade cujo valor vigente de uma relação de
  texto contém todas as palavras pedidas, sem distinguir acento nem caixa (`acacio FAVACHO` acha `Acácio Favacho`).
- [ ] **C2** `[nucleo]` — Quando o valor de uma relação muda, a busca pelas palavras do valor antigo deixa de achar a
  entidade por aquela relação.
- [ ] **C3** `[privacidade]` — Um valor gravado por acontecimento de sensibilidade que o propósito não alcança não
  aparece na busca daquele propósito.
- [ ] **C4** `[privacidade]` — Relação `pessoal` não entra no índice: buscar o conteúdo pessoal não acha o titular.
- [ ] **C5** `[nucleo]` — O índice sobrevive a fechar e abrir: depois de reaberto, sem ler o fluxo de novo, a busca acha
  o que achava.
- [ ] **C6** `[nucleo]` — Os achados vêm na ordem: valor igual ao texto pedido primeiro, depois os de menos palavras a
  mais; dentro disso, por entidade.
- [ ] **C7** `[porta]` — `GET /buscar?texto&proposito` devolve `{"achados":[{"entidade","relacao","valor"}],
  "cortado"}`, com no máximo `maximo` achados (padrão 50) e `cortado` verdadeiro quando havia mais.
- [ ] **C8** `[porta]` — `GET /buscar` com `relacao` só acha por aquela relação.
- [ ] **C9** `[seguranca]` — `GET /buscar` sem token, ou com propósito não concedido ao token, é recusado como as
  outras leituras (401 e 403).
- [ ] **C10** `[porta]` — `/saude` traz `atraso.busca`, e ele chega a 0 depois que as escritas param.
- [ ] **C11** `[porta]` — `POST /atravessar` a partir de uma entidade que nenhum acontecimento alcançável pelo propósito
  cita responde `"origem_sem_ligacoes": true`; de uma entidade citada, `false`.
- [ ] **C12** `[dados]` — No nó carregado com o recorte de `tests/dados/camara/`, `/buscar?texto=Acácio Favacho` acha
  `deputado:204379` em primeiro, e `/buscar?texto=REQ 3015/2024&relacao=sigla` acha `proposicao:2452555` em primeiro.
- [ ] **C13** `[agente]` — O agente do ecossistema (`exemplos/camara/ferramentas.py`) ganha a ferramenta `buscar`, e o
  texto de sistema dele diz que é por ela que se acha uma entidade pelo nome.
- [ ] **C14** `[privacidade]` — Depois do esquecimento de um titular (`titular_esquecido`), a busca não acha mais o
  titular por nenhum valor.

## Contrato técnico
- Palavra: sequência de letras e dígitos depois de tirar acento e caixa; o resto separa. `PLP 68/2024` são três palavras.
- Entram no índice os efeitos cujo valor é `Texto`, de relação não `pessoal`. O valor vigente de `(entidade, relação)`
  é o do último efeito lido; efeitos de uma mesma `(entidade, relação)` vêm sempre da mesma partição, em ordem.
- O índice segue o padrão da vizinhança: grava no disco, sincroniza e só então confirma a posição do leitor; ao abrir,
  lê o que gravou. Roda na thread dos leitores da porta, pela `Malha`, para valer com várias partições e vários nós.
- Quantos achados examinar: todos os que casam; a ordem e o corte vêm depois.

## Fora de escopo
- Busca por significado (o índice de significado do MODELO 13): aqui é por palavra, exata.
- Buscar em valores que não são texto (quantias, instantes, referências): `ler` e a travessia cobrem.
- Prefixo e erro de digitação: a palavra tem de estar inteira.

## Plano
1. `nucleo/src/busca.rs`: `Busca::abrir(vista)`, `processar_pendentes`, `atraso`, `buscar(texto, proposito, relacao,
   maximo)`; exportar em `nucleo/src/lib.rs`. Testes em `nucleo/tests/busca.rs` (C1–C6, C14).
2. `nucleo/src/consulta.rs`: `Resultado::origem_sem_ligacoes` (C11), com teste em `nucleo/tests/consulta.rs`.
3. `porta/src/leitores.rs`: a busca anda junto da vizinhança; `Leitura::Buscar`; atraso em `Leitura::Atrasos`.
4. `porta/src/lib.rs`: rota `/buscar`, `atraso.busca` em `/saude`, `origem_sem_ligacoes` no JSON da travessia. Testes em
   `porta/tests/busca.rs` (C7–C11).
5. `exemplos/camara/ferramentas.py` e `agente.py`: ferramenta `buscar` e o texto de sistema (C13); `tests/test_camara.py`
   (C12) e `tests/test_agente_camara.py` (C13).

## Perguntas em aberto
