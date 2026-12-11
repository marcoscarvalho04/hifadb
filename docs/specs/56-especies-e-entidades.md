# 56-especies-e-entidades

## Intenção
Quem consulta não precisa adivinhar identificadores. A porta diz quais espécies de entidade existem e quantas há de
cada uma, e lista as entidades de uma espécie, página por página, cada uma com um rótulo legível, sempre dentro do que
o propósito alcança.

## Depende de
55-camara-com-titulares

## Critérios
- [ ] **C1** `[dominio]` — O domínio aceita `"especies": {"<espécie>": {"significado": "...", "rotulo": "<relação>"}}`.
  Um `rotulo` que não é relação do domínio recusa o domínio, com um erro que nomeia a relação.
- [ ] **C2** `[porta]` — `GET /especies?proposito=…` devolve `{"especies": [{"especie", "entidades", "significado",
  "rotulo"}]}`, em que a espécie de uma entidade é o identificador sem o último segmento (`fornecedor:pj:0123` é
  `fornecedor:pj`) e `entidades` é quantas a vizinhança conhece.
- [ ] **C3** `[porta]` — Uma espécie que aparece nos dados e não está declarada vem também, com `significado` e
  `rotulo` nulos.
- [ ] **C4** `[seguranca]` — Uma entidade cujas ligações são todas de sensibilidade que o propósito não alcança não
  conta em `/especies` e não aparece em `/entidades`.
- [ ] **C5** `[porta]` — `GET /entidades?especie=…&proposito=…` devolve `{"entidades": [{"entidade", "ligacoes",
  "rotulo"}], "proximo"}`, em ordem de identificador, com a contagem das ligações que o propósito alcança.
- [ ] **C6** `[porta]` — `maximo` vale 50 por omissão e no máximo 500. Pedir de novo com `depois=<proximo>` continua a
  lista sem repetir nem pular, e a última página traz `proximo` nulo.
- [ ] **C7** `[porta]` — Com `rotulo` declarado para a espécie, cada entidade traz o valor vigente dessa relação; sem
  valor, `rotulo` é nulo.
- [ ] **C8** `[seguranca]` — As duas rotas, com um propósito que o participante não tem, respondem 403.
- [ ] **C9** `[seguranca]` — As duas rotas, sem token, respondem 401.
- [ ] **C10** `[porta]` — `/entidades` de uma espécie sem entidades devolve lista vazia e `proximo` nulo.
- [ ] **C11** `[dados]` — O domínio da Câmara declara as espécies `deputado`, `partido`, `votacao`, `proposicao`,
  `bancada`, `fornecedor:pj`, `fornecedor:pf` e `fornecedor:sem_documento`, cada uma com significado, e com rótulo onde
  há relação de nome ou descrição.

## Contrato técnico
- **A contagem e a lista vêm da vizinhança**, que já guarda em memória as ligações de cada entidade e a sensibilidade
  de cada ligação. As sensibilidades alcançadas são as de `propositos` no domínio, como na travessia.
- **O rótulo é o mesmo `GET /ler` da relação declarada**, lido no decisor. Quando a partição da relação é de outro nó,
  o rótulo vem nulo: a listagem não vai à rede por entidade.
- **O rótulo de uma relação pessoal é a referência ao cofre**, como em qualquer leitura. A listagem não abre o cofre.

## Fora de escopo
- Ordenar por outra coisa que o identificador, como número de ligações: o ranking já existe em `/agregar`, para as
  relações colunares.
- Filtrar a lista por texto: é o `/buscar`, que já aceita `relacao`.

## Plano
1. `nucleo/src/dominio.rs`: `especies`, com a validação do rótulo (C1).
2. `nucleo/src/vizinhanca.rs`: `especies(alcancadas)` e `entidades(especie, alcancadas, depois, maximo)`.
3. `porta/src/leitores.rs` e `porta/src/lib.rs`: as leituras e as rotas `GET /especies` e `GET /entidades`, com o
   rótulo lido no decisor (C2 a C10). Testes em `porta/tests/especies.rs`.
4. `exemplos/camara/dominio.json`: as espécies (C11). Teste em `tests/test_camara.py`.

## Perguntas em aberto
