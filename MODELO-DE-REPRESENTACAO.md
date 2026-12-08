# Modelo de representação

Este documento define **como a informação do ecossistema é representada**: as peças, as regras que as combinam,
e como elas atendem aos princípios do [MANIFESTO](MANIFESTO.md). Ele descreve o modelo lógico e as formas físicas
que esse modelo pode assumir. Ele **não** escolhe tecnologia.

Toda referência no formato "(P7)" aponta para um princípio do manifesto.

---

## 1. Visão geral

O modelo tem uma ideia central e uma consequência:

> **Tudo o que o ecossistema sabe é uma afirmação.** Um atributo, uma ligação, um estado e uma inferência
> são todos afirmações sobre algo, diferenciadas pela relação, pela natureza, pelo tempo e pela origem.

> **A forma física é escolhida por relação, segundo o uso.** O mesmo modelo lógico é guardado de formas diferentes
> conforme a relação é usada na superfície, na profundidade ou em análises.

No nível lógico, o conjunto de afirmações forma um **hipergrafo temporal**:
- **hiper**, porque um acontecimento liga muitas coisas de uma vez;
- **temporal**, porque toda afirmação sabe quando vale e quando passou a ser conhecida;
- com **arestas que são entidades**, porque toda afirmação pode ser objeto de outras afirmações.

---

## 2. As peças

| Peça | O que é | Exemplo |
|---|---|---|
| **Entidade** | Algo que tem identidade e sobre o qual se afirmam coisas | `pessoa:Maria`, `conta:123`, `turma:4A` |
| **Relação** | Um tipo de afirmação, com significado, regras e forma física próprios | `limite_disponível`, `está_em`, `irmã_de` |
| **Afirmação** | Uma informação: algo, numa relação, com um valor ou outra entidade, no tempo, com origem | "conta:123 tem limite_disponível R$ 3.200 desde 14h32" |
| **Acontecimento** | Algo que ocorreu, ligando várias entidades por papéis, e que produz afirmações | "compra:987 aprovada às 14h32" |
| **Fonte** | Quem é dono e autoridade de uma parte do ecossistema | `banco`, `escola`, `marketplace` |
| **Participante** | Quem lê ou escreve: um sistema, um agente, uma pessoa | `sistema:autorizador`, `agente:antifraude` |
| **Propósito** | O motivo declarado de uma leitura ou escrita | `aprovar_compra`, `investigar_fraude` |
| **Titular** | A pessoa a quem um dado pessoal se refere, identificada por um identificador opaco | `titular:t-91af` |
| **Cofre** | Onde fica o conteúdo pessoal de um titular, cifrado por finalidade (seção 11) | cofre de `t-91af` |
| **Compromisso** | Um acontecimento em que o dono de um estado reserva parte dele a favor de outra parte, com prazo e desfecho padrão (seção 12) | `reserva:R1` |
| **Acordo** | Uma operação que atravessa fontes, registrada pelo ecossistema, com passos de cada parte e situação visível (seção 12) | `acordo:compra-987` |

Acontecimentos, relações, fontes, participantes e as próprias afirmações **também são entidades**. Isso permite que o
ecossistema descreva a si mesmo (P13) e que qualquer coisa tenha história, origem e ligações.

---

## 3. A afirmação

### 3.1 Campos

| Campo | Significado | Obrigatório |
|---|---|---|
| `id` | Identidade da afirmação. Ela também é uma entidade. | Sim |
| `sujeito` | A entidade sobre a qual se afirma | Sim |
| `relação` | O tipo de afirmação | Sim |
| `objeto` | Uma entidade (é uma ligação) ou um valor literal (é um atributo) | Sim |
| `válido_de` / `válido_até` | **Tempo do mundo**: quando a afirmação é verdade | `válido_de` sim; `válido_até` vazio = vigente |
| `conhecido_em` | **Tempo do ecossistema**: quando a afirmação passou a ser conhecida | Sim |
| `natureza` | `acontecimento`, `estado` ou `entendimento` | Sim |
| `origem` | O acontecimento que a produziu | Sim |
| `fonte` | A fonte com autoridade sobre ela | Sim |
| `autor` | O participante que a produziu | Sim |
| `certeza` | `exato`, `declarado` ou um grau de 0 a 1 para inferências | Sim |
| `evidência` | As afirmações que a sustentam | Sim para `entendimento` |
| `situação` | `vigente`, `encerrada`, `compensada`, `a_reavaliar` | Sim |
| `sensibilidade` | Classe de acesso. Por padrão, herdada da relação. | Herdado |
| `titulares` | Os titulares cujos dados pessoais a afirmação contém. Pode haver mais de um ("Ana mora com Maria"). | Herdado da relação e dos papéis |
| `finalidade` | A base que justifica guardar a afirmação e define a chave que cifra seu conteúdo pessoal (seção 11) | Se houver titular |

### 3.2 Atributo e ligação são a mesma coisa

```
(conta:123,   limite_disponível, R$ 3.200,   estado,       exato)        ← atributo: objeto é um valor
(pessoa:Maria, está_em,          turma:4A,   estado,       declarado)    ← ligação: objeto é uma entidade
(pessoa:Maria, irmã_de,          pessoa:Ana, entendimento, 0,82)         ← ligação inferida
```

Não existe um mecanismo para atributos e outro para ligações. Existe um só, e tudo o que vale para uma afirmação
(tempo, origem, certeza, acesso) vale para as duas (P8).

### 3.3 Herança de contexto

Seria caro demais guardar origem, fonte, autor e `conhecido_em` em cada afirmação. Na prática, as afirmações
**herdam esses campos do acontecimento que as produziu**. Esses dados são guardados uma vez, no acontecimento,
e só são repetidos quando a afirmação diverge dele.

### 3.4 Afirmações sobre afirmações

Como a afirmação é uma entidade, ela pode ser sujeito de outras afirmações:

```
(afirmação:A1, inferida_por,   agente:parentesco)
(afirmação:A1, sustentada_por, afirmação:mesmo_endereço)
(afirmação:A1, promovida_por,  acontecimento:confirmação_escola)
```

É isso que torna possíveis a evidência (P5), a promoção (P22) e a auditoria (P19), sem nenhum mecanismo à parte.

---

## 4. O acontecimento

Um acontecimento é uma entidade **imutável** (P1) que liga várias entidades por **papéis** e produz afirmações.
Ele é o **hiperarco** do modelo: uma única coisa que liga N outras.

```
acontecimento: compra:987
  tipo:        compra_aprovada
  quando:      2026-12-06 14:32:10
  fonte:       marketplace
  autor:       sistema:checkout
  papéis:
    comprador → pessoa:Maria
    vendedor  → loja:Lumen
    produto   → produto:fone-X
    pagamento → reserva:R1          ← compromisso do banco (seção 12)
    entrega   → endereço:E77
  dados:       valor = R$ 1.800
```

Um acontecimento produz três tipos de efeito:

1. **Ligações declaradas**, a partir dos papéis, de graça (P21).
2. **Novos estados da própria fonte**, aplicando as regras das relações afetadas: o estoque do fone X no marketplace cai 1.
   Um acontecimento **nunca** altera estado de outra fonte. O limite do cartão é do banco e muda por um compromisso
   do banco (seção 12).
3. **Encerramento dos estados anteriores**: a afirmação antiga ganha `válido_até` e nunca é apagada (P3).

Uma correção é **outro acontecimento** (estorno, retificação), que aponta para o original e produz os efeitos inversos.
Nada é reescrito (P1, P19).

---

## 5. A relação

A relação é o que torna o ecossistema **autodescritivo** (P13) e **autogovernado** (P12).
Ela é uma entidade e se descreve por afirmações como qualquer outra coisa.

| Propriedade | Significado | Exemplo: `limite_disponível` |
|---|---|---|
| `significado` | Descrição em linguagem natural | "Crédito ainda disponível para compras no cartão" |
| `sujeito_de` | Que tipo de entidade pode ser sujeito | `cartão` |
| `objeto_de` | Que tipo de valor ou entidade é o objeto | `dinheiro (BRL)` |
| `cardinalidade` | `um` (um valor vigente por vez) ou `muitos` | `um` |
| `naturezas` | Que naturezas são permitidas | `estado` |
| `regras` | Invariantes verificados na escrita (seção 9.4) | `≥ 0`; `≤ limite_total` |
| `quem_altera` | Que participantes ou acontecimentos podem produzi-la | acontecimentos do emissor |
| `sensibilidade` | Classe de acesso padrão | `financeiro_pessoal` |
| `perfil_de_uso` | Como é usada, e portanto como é guardada (seção 13) | `quente_pontual` |
| `pessoal` | Se o objeto contém conteúdo pessoal (vai para o cofre) e quais papéis são titulares | `não` |
| `finalidades` | Bases que permitem guardá-la e por quanto tempo | `execução_de_contrato` |
| `dona` | A fonte que define a relação | `banco` |

Com `cardinalidade = um`, uma relação de estado tem **no máximo uma afirmação vigente** por sujeito em cada fonte.
É isso que garante que o estado seja **um só** e exato (P2).

Uma relação de estado **só é escrita pela fonte dona** (seção 12.1). Outras fontes podem ler, ligar-se a ela
e pedir mudanças, mas nunca escrevê-la.

---

## 6. As três naturezas no modelo

| Natureza | Como aparece | Regra de mudança |
|---|---|---|
| **Acontecimento** | Entidade imutável com papéis (seção 4) | Nunca muda. Correção é outro acontecimento. |
| **Estado** | Afirmação com `natureza = estado`, produzida por um acontecimento sob as regras da relação | Uma nova afirmação encerra a anterior (`válido_até`). |
| **Entendimento** | Afirmação com `natureza = entendimento`, `certeza` em grau e `evidência` obrigatória | Pode ser refeita, substituída ou descartada. Nunca altera estado. |

---

## 7. Tempo

Toda afirmação tem **dois tempos**:

- **Válido** (`válido_de` / `válido_até`): quando aquilo é verdade no mundo.
- **Conhecido** (`conhecido_em`): quando o ecossistema passou a saber.

Os dois são necessários porque divergem. Uma matrícula feita em 02/02 e informada só em 10/02 é válida desde 02/02,
mas conhecida desde 10/02. Isso permite responder a duas perguntas diferentes:

- "Em qual turma Maria **estava** em 05/02?" → 4A (tempo válido).
- "O que o ecossistema **sabia** em 05/02 sobre a turma de Maria?" → nada ainda (tempo conhecido).

A segunda pergunta é essencial para explicar decisões (P3): o que o agente sabia quando decidiu.

---

## 8. Identidade entre fontes

Cada fonte identifica suas entidades do seu jeito: `banco:cliente:8812`, `escola:aluno:2025-114`, `marketplace:user:u-77`.
O ecossistema **nunca substitui** essas identidades (P10). Ele as liga por uma relação especial:

```
(banco:cliente:8812, mesma_que, escola:aluno:2025-114, entendimento, 0,97, evidência: mesmo documento)
```

- A **identidade canônica** de uma pessoa é o grupo de identidades ligadas por `mesma_que`.
- `mesma_que` segue a escada de custos: identificador exato → estrutural → semântica (P21).
- Ela pode ser promovida a `estado` (P22) e pode ser **desfeita**: encerrá-la separa os grupos de novo, sem perder nada (P9).

---

## 9. Regras e escrita

### 9.1 O caminho síncrono

Uma escrita é sempre um **acontecimento**. No momento da escrita, sem esperar nenhuma inferência (P20):

1. **Validar** o participante, o propósito e se ele pode produzir esse acontecimento (P15, P18).
2. **Calcular os efeitos**: ligações declaradas pelos papéis e novos estados **da própria fonte**. Um efeito em outra
   fonte não é calculado aqui: ele é um pedido ao dono, dentro de um acordo (seção 12).
3. **Verificar as regras** de cada relação afetada (P12). Se alguma for violada, a escrita **inteira** é recusada.
4. **Gravar de uma só vez**: o acontecimento, os novos estados, o encerramento dos estados anteriores e as ligações declaradas.
5. **Confirmar.** A partir daqui, a superfície já enxerga o novo estado.

### 9.2 O caminho progressivo

Depois da confirmação, em segundo plano (P20, P21):

1. **Avisar** quem está inscrito nos significados afetados (P14).
2. **Marcar para reavaliação** os entendimentos cuja evidência mudou (P22).
3. **Inferir na vizinhança** do que mudou, subindo a escada: identificador → estrutura → semântica, comparando só candidatos plausíveis.
4. **Atualizar a marca de frescor** da compreensão: "ligações inferidas até 14h40".

### 9.3 Promoção

Promover uma ligação inferida é um acontecimento:

```
acontecimento: promoção:P5
  papéis: afirmação_promovida → afirmação:A1, autoridade → escola:X
  efeito: (pessoa:Maria, irmã_de, pessoa:Ana, estado, declarado, evidência: afirmação:A1)
```

### 9.4 Linguagem das regras

As regras decidem toda escrita (9.1). Por isso a linguagem em que são escritas precisa garantir que a decisão seja
**rápida, exata, soberana e explicável** (P25).

#### Exigências

| Exigência | Origem | Consequência |
|---|---|---|
| Verificada em toda escrita sem atrasá-la | P2, P20 | Custo pequeno, limitado e conhecido antes de executar |
| Mesma entrada, mesma decisão | P2 | Determinística: nenhuma inferência decide uma escrita |
| Vive com o dado e é lida por agentes | P12, P13 | Regras são dados, com texto em linguagem natural ao lado da forma exata |
| Respeita a soberania | P10, P24 | Só enxerga o estado da própria fonte |
| Explica a recusa | P5, P16 | Toda recusa diz a regra, os valores e o que faltou |
| Muda sem reescrever o passado | P1, P3 | Regras são versionadas, e cada decisão registra a versão usada |

#### Quatro tipos de regra, um formato

| Tipo | Onde vive | Pergunta | Exemplo |
|---|---|---|---|
| **Permissão** | No tipo de acontecimento | Quem pode produzi-lo, e para quê? | Só autorizadores do banco, com propósito `autorizar_pagamento` |
| **Efeito** | No tipo de acontecimento | O que ele muda no estado da própria fonte? | Reserva: disponível −= valor; comprometido += valor |
| **Invariante** | Na relação | O que nunca pode ser verdade, venha a mudança de onde vier? | `limite_disponível ≥ 0` |
| **Tempo** | No tipo de acontecimento | O que acontece sozinho quando um prazo vence? | Reserva sem desfecho no prazo → expiração |

Os **invariantes vivem na relação**, e não em cada acontecimento. Assim, um tipo de acontecimento criado depois, por outra
equipe, respeita automaticamente os invariantes de toda relação que tocar.

Toda regra tem um **nome**, um **texto** em linguagem natural e uma **forma exata**. A forma exata é a que decide.
O texto existe para pessoas e agentes entenderem a regra, e precisa corresponder à forma.

#### Esboço

A sintaxe ainda não é definitiva. O esboço mostra a forma:

```
relação limite_disponível
  sujeito: cartão    valor: dinheiro(BRL)    cardinalidade: um    dona: banco

  invariante nunca_negativo
    "O limite disponível de um cartão nunca fica negativo."
    limite_disponível ≥ 0


acontecimento reserva
  papéis:  cartão: cartão,  a_favor_de: fonte
  dados:   valor: dinheiro(BRL) > 0,  prazo: duração ≤ 30 dias

  permissão
    "Só os autorizadores do banco podem reservar limite, e só para autorizar um pagamento."
    autor ∈ banco.autorizadores  e  propósito = autorizar_pagamento

  efeitos
    cartão.limite_disponível   -= valor
    cartão.limite_comprometido += valor

  tempo
    ao vencer prazo sem desfecho → expiração(esta reserva)


acontecimento expiração(r: reserva)
  efeitos
    r.cartão.limite_disponível   += r.valor
    r.cartão.limite_comprometido -= r.valor
```

Valores têm **tipo e unidade**: `dinheiro(BRL)` não se compara com `quantidade` nem com `dinheiro(USD)`.

#### Ordem de decisão

1. **Permissão:** o autor e o propósito podem produzir este acontecimento?
2. **Dados:** tipos, unidades e faixas são válidos?
3. **Efeitos:** aplicados numa cópia provisória do estado.
4. **Invariantes:** verificados **só nas entidades tocadas** pelos efeitos.
5. **Decisão:** tudo é aceito e gravado (9.1), ou tudo é recusado com explicação.

#### Localidade

Uma regra só pode ler:

- o **acontecimento** em decisão;
- o **estado atual das entidades nos seus papéis**, na própria fonte;
- no máximo **um salto** por ligação declarada na própria fonte;
- a **definição das relações** envolvidas.

Consultas amplas ("total vendido pela loja no mês") não são permitidas. **Se uma regra precisa de um agregado, o agregado
vira uma relação de estado mantida por efeitos**: cada venda faz `vendas_do_mês += valor`, e a regra lê um valor em vez de
percorrer registros.

Com localidade, o custo de decidir é proporcional ao número de entidades tocadas, e não ao tamanho do ecossistema.
Decisões sobre a **mesma entidade** são tomadas em ordem pelo dono. Decisões sobre entidades diferentes podem ser
tomadas em paralelo.

#### O que fica fora da linguagem

| Necessidade | Por que fica fora | Caminho |
|---|---|---|
| Condição sobre outra fonte | Violaria soberania e disponibilidade | Compromisso (seção 12) |
| Julgamento ("esta compra é suspeita?") | Não é determinístico | Um agente avalia antes e registra um **acontecimento** (ex.: `bloqueio`), que produz estado. A regra lê o estado. |
| Agregado amplo | Custo imprevisível | Relação de estado mantida por efeitos |

**A inteligência age por acontecimentos; as regras permanecem determinísticas.** Nenhum agente participa da decisão de
uma escrita. O que ele concluiu entra no ecossistema como acontecimento, sob as regras como qualquer outro.

#### Explicação e simulação

- **Toda recusa é estruturada:** regra, versão, valores observados e o que seria necessário.
  ```
  recusado: nunca_negativo (v3)
    limite_disponível ficaria −R$ 200
    necessário: valor ≤ R$ 3.200
  ```
- **Simulação:** como a decisão é função pura do acontecimento e do estado, qualquer participante pode perguntar
  "isto seria aceito?" sem gravar nada. O custo é o mesmo de uma decisão real.

#### Autoria e versões

- As regras de uma relação ou de um tipo de acontecimento são escritas pela **fonte dona**.
- **Agentes podem propor** regras, por exemplo traduzindo uma política escrita para a forma exata. A proposta é um
  entendimento e só vale depois de **promovida** pela dona (9.3).
- Toda regra vem com **casos de exemplo**, aceitos e recusados, que precisam passar antes da promoção. Os casos também
  documentam a regra para agentes.
- **Mudar uma regra é um acontecimento.** A versão anterior continua existindo, e cada decisão registra a versão que a
  tomou. "Por que isto foi aceito em março?" é respondido pela regra em vigor em março.
- **Uma regra nova vale para escritas novas.** Se o estado atual já a viola, ele não é alterado: as entidades em violação
  ficam marcadas para tratamento, que acontece por novos acontecimentos.

---

## 10. Leitura

### 10.1 Superfície

Leitura direta por **identidade + relação**, só do valor vigente:

```
ler(cartão:4411, limite_disponível) → R$ 3.200
```

Não há travessia, história nem interpretação. O custo é o mesmo que seria se nada mais existisse (P11).

### 10.2 Profundidade

Leitura **por intenção**, navegando pelas ligações (P16):

```
perguntar("por que o limite do cartão 4411 caiu?", propósito: atendimento, tamanho: parágrafo)
```

A resposta é montada a partir de:
- a afirmação de estado e o acontecimento que a produziu (`compra:987`);
- a vizinhança do acontecimento (loja, produto, endereço), **filtrada pelo propósito**;
- os entendimentos relevantes, **com evidência e certeza**;
- a **marca de frescor** da compreensão.

O tamanho da resposta respeita o pedido: uma frase, um parágrafo ou o detalhe completo (P16).

### 10.3 Acesso por propósito

- Cada afirmação tem uma `sensibilidade`, herdada da relação ou definida nela mesma.
- Cada propósito dá acesso a um conjunto de sensibilidades.
- Uma afirmação fora do alcance do propósito **não aparece na resposta, mas continua existindo** (P18).
- **Um entendimento herda a sensibilidade mais alta da sua evidência.** Se "provável família" foi inferido a partir de
  uma afiliação religiosa, ele carrega a sensibilidade de religião. Sem essa regra, uma inferência vazaria o que o
  acesso direto esconde.

---

## 11. Titularidade e esquecimento

O acontecimento é imutável (P1), mas um titular pode ter o direito de ser esquecido. O modelo resolve o conflito
fazendo do esquecimento uma **propriedade estrutural**, e não uma exclusão (P23).

> Nos exemplos deste documento, as entidades aparecem com nomes legíveis (`pessoa:Maria`) para facilitar a leitura.
> No ecossistema, uma pessoa é sempre um identificador opaco (`titular:t-91af`), e o nome fica no cofre.

### 11.1 Estrutura separada do conteúdo pessoal

O grafo guarda **estrutura**: identificadores opacos, ligações, valores não pessoais.
O **conteúdo pessoal** (nome, documento, texto do endereço, a afiliação religiosa em si) fica no **cofre do titular**,
cifrado. A afirmação guarda apenas uma referência ao cofre.

```
Grafo:            (titular:t-91af, comprou, compra:987)
                  (compra:987, valor, R$ 1.800)
                  (titular:t-91af, nome, cofre:t-91af/c-12)
Cofre de t-91af:  c-12 = "Maria Souza"   ← cifrado com a chave de t-91af para "execução de contrato"
```

O que é conteúdo pessoal é declarado pela **relação** (`pessoal`), e não decidido caso a caso por quem escreve.

### 11.2 Chaves por titular e por finalidade

Cada titular tem uma hierarquia de chaves, **uma por finalidade**. A finalidade de uma afirmação define qual chave cifra
o seu conteúdo:

```
titular t-91af
 ├── obrigação_fiscal       → validade: até 2031     → a chave se destrói ao vencer
 ├── execução_de_contrato   → enquanto o contrato existir
 ├── marketing              → enquanto houver consentimento
 └── dado_sensível:religião → só com consentimento específico
```

- **Destruir uma chave** torna ilegível todo o conteúdo daquela finalidade, em **todos** os lugares ao mesmo tempo,
  inclusive no registro imutável, que continua estruturalmente intacto.
- O esquecimento é **granular**: revogar o marketing não afeta a nota fiscal.
- O esquecimento é **programado**: o fim de uma retenção legal destrói a chave sem intervenção.
- O **propósito** (P18) decide quem vê o dado. A **finalidade** decide por quanto tempo ele existe.

### 11.3 O esquecimento é um acontecimento sem conteúdo

```
acontecimento: esquecimento:F3
  tipo:     titular_esquecido
  papéis:   titular → titular:t-91af
  dados:    finalidades = [todas exceto obrigação_fiscal], base = solicitação do titular
  quando:   2026-12-06
```

Ele registra **que** houve esquecimento, **de quem** (pelo identificador opaco) e **com que base**, mas nunca **o que**
foi esquecido. A auditoria fica preservada sem reter o conteúdo.

### 11.4 Propagação pela linhagem

Destruir a chave resolve o conteúdo cifrado. O que foi **derivado** dele é encontrado pela linhagem (evidência, origem,
registro de leituras) e tratado no caminho progressivo (seção 9.2):

| Onde o dado foi parar | O que acontece |
|---|---|
| Entendimentos com evidência no titular | Descartados ou recalculados sem essa evidência |
| Índice de significado | Os vetores derivados são removidos, e a projeção é reconstruída a partir do registro |
| Projeção colunar | Totais agregados e anônimos permanecem; linhas individuais ficam ilegíveis com a chave |
| Afirmações de terceiros ("Ana mora com Maria") | O lado do titular esquecido vira anônimo: "Ana mora com alguém" |
| Participantes que leram dados do titular | Recebem um aviso de esquecimento, com base no registro de leituras |

### 11.5 Esquecimento estrutural

Mesmo anônimo, um nó pode ser reconhecido pelo padrão das suas ligações: "a única pessoa que comprou o fone X na Lumen
às 14h32 com entrega no CEP Y". Por isso, além de destruir as chaves, o esquecimento pode:

- **reduzir a precisão** dos atributos que identificam: o horário vira dia, o CEP vira região;
- **cortar ligações não essenciais** à finalidade que restou.

O que é essencial é definido pela finalidade remanescente. Uma nota fiscal precisa do valor e da data, não do horário exato
nem do endereço de entrega.

### 11.6 Limites conhecidos

- **Fora do ecossistema não há garantia.** Participantes são avisados e auditados, mas não forçados.
- **Perder uma chave é esquecer sem querer.** O sistema de chaves precisa ser mais robusto que os próprios dados.
- **Decifrar tem custo**, que cai sobretudo na profundidade. A superfície opera sobre identificadores e valores não pessoais.
- **Equivalência jurídica.** É preciso validar com o jurídico se tornar o dado ilegível por destruição de chave equivale a eliminá-lo.

---

## 12. Escritas entre fontes

Entre fontes soberanas não existe atomicidade: não há como duas fontes independentes mudarem "ao mesmo tempo, tudo ou nada"
sem que uma trave os dados da outra ou que ambas dependam de um coordenador. O modelo substitui a atomicidade por
**compromissos** (P24), como o mundo real faz: o banco não muda junto com a loja, ele **reserva** e depois **confirma**
ou **libera**.

### 12.1 Todo estado tem um único dono

Cada relação de estado é escrita por **uma única fonte**, a dona. Portanto nunca existe "uma escrita que altera duas fontes".
Existem **escritas de cada dono**, coordenadas por um acordo.

### 12.2 Um efeito em outra fonte é um pedido ao dono

Quando uma fonte precisa de um efeito no estado de outra, ela **pede**. O pedido é um acontecimento de quem pede.
O dono **decide sozinho**, pelas regras dele (P12), e registra a decisão (aceite ou recusa) como um acontecimento seu.

```
marketplace → pedido_de_reserva   (acordo:compra-987, passo: pagamento, R$ 1.800, cartão:4411)
banco       → reserva:R1          (aceite)   |   recusa:X2 (limite insuficiente)
```

### 12.3 O compromisso

O compromisso é um acontecimento do dono que **reserva** parte de um estado a favor de outra parte:

| Elemento | Exemplo |
|---|---|
| **Dono** | banco |
| **A favor de** | marketplace |
| **Objeto** | R$ 1.800 do limite do cartão 4411 |
| **Prazo** | 7 dias, contados pelo relógio do dono |
| **Desfechos** | `cumprido` (captura), `cancelado`, `expirado` |
| **Desfecho padrão** | se ninguém agir até o prazo → `expirado`, e o objeto volta |

O compromisso **altera o estado na hora** e de forma exata (P2):

```
(cartão:4411, limite_disponível,   R$ 3.200, estado, origem: reserva:R1)
(cartão:4411, limite_comprometido, R$ 1.800, estado, origem: reserva:R1)
```

Cada desfecho é um novo acontecimento do dono:
- **captura** → o comprometido vira utilizado;
- **cancelamento** → o comprometido volta a ser disponível;
- **expiração** → o mesmo que o cancelamento, produzido automaticamente pelo dono ao fim do prazo.

O **desfecho padrão** dispensa um coordenador: todo compromisso termina, mesmo que todas as outras partes desapareçam.

### 12.4 O acordo

Uma operação que atravessa fontes é registrada como um **acordo**: uma entidade do ecossistema que lista as partes, os
passos de cada uma, a ordem e as regras de resolução.

```
acordo:compra-987
  partes:    marketplace (pedido), banco (pagamento)
  passos:    1. reserva     (banco)        reversível
             2. pedido      (marketplace)  reversível
             3. captura     (banco)        reversível por estorno
             4. envio       (marketplace)  irreversível
  regras:    se um passo for recusado → compensar os passos já feitos
             divergência → o banco decide sobre o pagamento; o marketplace, sobre o pedido
  situação:  em_andamento → confirmado | desfeito | divergente
```

- O ecossistema age como um **cartório**: registra o acordo e testemunha cada passo, mas **nunca escreve o estado de
  nenhuma parte**.
- A situação é **derivada** dos acontecimentos de cada parte. A janela de inconsistência, que sempre existe, fica visível:
  "acordos em andamento há mais de uma hora" é uma pergunta legítima (P6).
- **Passos irreversíveis vêm por último**, depois que tudo o que pode ser desfeito já foi confirmado.

### 12.5 Idempotência

Todo pedido carrega a identidade `(acordo, passo)`. O dono registra essa identidade junto com a sua decisão. Se o mesmo
pedido chegar de novo, por repetição da rede ou por uma nova tentativa, o dono **devolve a mesma decisão** e não produz
um segundo efeito.

### 12.6 Conciliação

Periodicamente, a visão de cada parte sobre cada acordo é comparada. Quando elas divergem (o banco capturou, mas o
marketplace não sabe), o ecossistema registra um acontecimento de **divergência** no acordo, visível e resolvido pelas
regras do próprio acordo. O ecossistema não presume consistência: **ele verifica**.

### 12.7 Duas regras de desenho

> **Se duas coisas precisam sempre mudar juntas, elas têm o mesmo dono.**
> Se o negócio exige atomicidade real entre duas fontes, a fronteira de soberania está desenhada errado.

> **Se precisa ser instantâneo entre soberanos, cria-se uma autoridade comum.**
> Uma terceira parte com seu próprio estado, na qual as outras confiam, como uma câmara de compensação.
> Ela é um soberano novo, não uma exceção à soberania.

### 12.8 Falhas

| O que dá errado | O que acontece |
|---|---|
| O banco reserva e o marketplace cai antes de registrar o pedido | A reserva **expira** e o limite volta. O acordo fica `desfeito`. |
| O banco recusa a reserva | O acordo fica `desfeito`. Se o pedido já existia, é **compensado** por cancelamento (P1). |
| O mesmo pedido chega duas vezes | **Idempotência:** a mesma decisão é devolvida, sem segundo efeito. |
| O banco captura e o marketplace não fica sabendo | A **conciliação** detecta, e o acordo fica `divergente` até ser resolvido. |
| As partes discordam do desfecho | **Divergência visível**, resolvida pela regra do acordo. |
| O cartório (o ecossistema) fica indisponível | As partes continuam decidindo sobre o próprio estado. Os compromissos expiram pelo prazo. O registro do acordo é completado depois, pela conciliação. |

---

## 13. Formas físicas

O modelo lógico é um só. Fisicamente, as afirmações são guardadas em **projeções**, e cada **relação** declara pelo seu
`perfil_de_uso` em quais delas aparece.

| Projeção | Para quê | Organização | Atualizada |
|---|---|---|---|
| **Registro de acontecimentos** | Verdade, auditoria, reconstrução | Só acrescenta, em ordem de chegada | Na escrita |
| **Estado por identidade** | Superfície | Valor vigente acessível direto por `(sujeito, relação)` | Na escrita |
| **Vizinhança** | Profundidade | Para cada entidade, suas ligações, nos dois sentidos | Declaradas na escrita; inferidas depois |
| **Colunar por relação** | Análises e agregações | Afirmações da mesma relação juntas, comprimidas | Em segundo plano |
| **Índice de significado** | Candidatos para inferência e busca por intenção | Proximidade de significado | Em segundo plano |
| **Índice de palavras** | Achar uma entidade pelo nome (spec 44) | Palavra → `(entidade, relação)` do valor vigente de texto | Em segundo plano |

| Perfil de uso | Projeções | Exemplo |
|---|---|---|
| `quente_pontual` | Registro + estado + colunar | `limite_disponível`, `saldo` |
| `ligação` | Registro + vizinhança (+ estado, se for `um`) | `está_em`, `comprou`, `irmã_de` |
| `histórico_analítico` | Registro + colunar | `valor_da_compra` |
| `textual` | Registro + índice de significado | `descrição_da_reclamação` |

O **registro de acontecimentos é a única fonte da verdade**. Todas as outras projeções podem ser reconstruídas a partir
dele. Estado por identidade e ligações declaradas são reconstruíveis, mas são gravados na mesma transação para que a
superfície nunca espere.

O **cofre** não é uma projeção: ele não pode ser reconstruído a partir do registro, porque guarda o conteúdo pessoal
que o registro só referencia. Ele é a segunda peça física indispensável, ao lado do registro.

---

## 14. Exemplo completo: uma compra no marketplace

**14:32:09. Abertura do acordo**

O `sistema:checkout` do marketplace abre o `acordo:compra-987` (seção 12.4) e envia ao banco um pedido de reserva.

**14:32:10. Reserva (banco, síncrona)**

O banco verifica as regras do limite e grava, numa transação **só dele**:

| # | Afirmação | Natureza | Projeção |
|---|---|---|---|
| 1 | `reserva:R1`: compromisso de R$ 1.800 a favor do marketplace, prazo de 7 dias | acontecimento | registro (banco) |
| 2 | `(cartão:4411, limite_disponível, R$ 5.000)` → `válido_até 14:32:10` | estado | estado (banco) |
| 3 | `(cartão:4411, limite_disponível, R$ 3.200, válido_de 14:32:10)` | estado | estado (banco) |
| 4 | `(cartão:4411, limite_comprometido, R$ 1.800, válido_de 14:32:10)` | estado | estado (banco) |

A regra `limite_disponível ≥ 0` é verificada. Se falhasse, o banco registraria uma recusa e o acordo seria desfeito.
O autorizador da próxima compra já lê R$ 3.200.

**14:32:10. Pedido (marketplace, síncrona)**

O marketplace grava, numa transação **só dele**, o acontecimento `compra:987` (seção 4), com o papel
`pagamento → reserva:R1`, as ligações declaradas (`(pessoa:Maria, comprou, compra:987)` e os demais papéis)
e o novo estoque do fone X.

**Até 7 dias. Captura ou expiração**

Quando o pedido é despachado, o marketplace pede a captura. O banco registra `captura:C4`, o compromisso vira `cumprido`,
o comprometido vira utilizado, e o acordo fica `confirmado`. Só então o envio (irreversível) acontece.
Se a captura nunca for pedida, a reserva **expira** no sétimo dia, o limite volta, o acordo fica `desfeito`
e o pedido é compensado.

**14:32:11. Propagação**

O `agente:risco`, inscrito em "mudança de uso de crédito", é avisado.
O entendimento `(pessoa:Maria, perfil_de_consumo, ...)` tem evidência nas compras do mês e é marcado `a_reavaliar`.

**14:32–14:40. Inferência na vizinhança**

- **Identificador:** o endereço `E77` tem o mesmo CEP e número de `banco:endereço:B12` → `mesma_que`, certeza 0,99.
- **Estrutural:** `E77` também é o endereço de `pessoa:Ana`, que tem o mesmo sobrenome → `(Maria, mora_com, Ana)`, certeza 0,8.
- Marca de frescor: "ligações inferidas até 14:40".

**15:05. Profundidade**

Um agente de atendimento pergunta: "por que o limite da Maria caiu tanto?", propósito `atendimento`.
Ele recebe a compra de R$ 1.800 na Lumen, o uso de 64% do limite em 3 dias (entendimento, com evidência)
e a marca de frescor. Ele **não** recebe a afiliação religiosa de Maria, que existe no ecossistema mas está fora do propósito.

**Mais tarde. Semântica**

Uma reclamação textual de Maria, "o fone não chegou", entra pelo sistema de suporte. Na consolidação, a busca por
significado encontra a `compra:987` como candidata, e a ligação `(reclamação:R3, sobre, compra:987)` nasce como
entendimento, certeza 0,9, até que o suporte a confirme.

---

## 15. Questões em aberto

1. **Esquecimento estrutural.** A seção 11 resolve o conflito entre imutabilidade e direito ao esquecimento, mas a
   reidentificação pelo padrão do grafo (11.5) só é mitigada. Quanto reduzir a precisão e quais ligações cortar,
   sem perder o que a finalidade remanescente exige, ainda precisa de critério.
2. **Termos dos acordos.** A seção 12 resolve a coordenação entre fontes por compromissos, mas quem define os passos, os
   prazos e as regras de divergência de cada tipo de acordo? Um acordo-modelo por tipo de operação, publicado pelas partes,
   parece o caminho, e falta definir como ele é negociado e versionado.
3. **Supernós.** Encaminhado na [ARQUITETURA](ARQUITETURA.md) (6.1 e 7): ligações fatiadas por relação e período,
   e travessia com orçamento.
4. **Valores compostos.** Um endereço é um valor literal ou uma entidade? Critério provisório: é entidade se puder ser
   compartilhado e ligado (dois moradores), e valor se não puder. Os tipos de valor estão fixados em
   [docs/formato-do-registro.md](docs/formato-do-registro.md): quantia, texto, instante, booleano, referência e registro.
   Uma referência nos dados é sempre uma ligação. Continua aberto quando um registro deve ser promovido a entidade.
5. **Limites da linguagem das regras.** A seção 9.4 define a forma das regras e a mantém pequena de propósito. Falta
   encontrar cedo, em casos reais, as regras de negócio que não cabem na forma local nem nos caminhos de saída
   (estado mantido, compromisso, acontecimento de agente), e definir a sintaxe definitiva.
6. **Volume de afirmações sobre afirmações.** A herança de contexto (3.3) reduz o custo, mas evidência e promoção ainda
   multiplicam o número de afirmações. Até onde vale a pena rastrear?
7. **Evolução de relações.** A mudança de regras já tem política (9.4: versões, regra nova vale para escritas novas,
   violações marcadas para tratamento). Falta a mudança de **significado** de uma relação: o que acontece com as
   afirmações antigas quando "cliente ativo" passa a querer dizer outra coisa?
8. **Corrida na mesma entidade.** Encaminhado na [ARQUITETURA](ARQUITETURA.md) (3.6) para estados somáveis, por divisão
   em cotas. Falta resposta para entidades quentes cujo estado não é somável.
