# Arquitetura

Este documento esboça a arquitetura do ecossistema com foco em **escala e desempenho**. Ele parte do
[MODELO DE REPRESENTAÇÃO](MODELO-DE-REPRESENTACAO.md) e respeita o [MANIFESTO](MANIFESTO.md). Referências no formato
"(P20)" apontam para princípios do manifesto, e "(M 9.4)" para seções do modelo.

Ainda não há escolha de tecnologia. Os componentes são definidos pelo que fazem e pelas garantias que dão.

---

## 1. A ideia central

> **A escala vem das fronteiras (P26).** Cada partição é um pequeno banco soberano, com um único decisor e sem travas.
> O registro é a verdade. Tudo o que não é a escrita síncrona é um leitor desse registro, e cresce com mais máquinas
> sem tocar na escrita.

A arquitetura não inventa a escalabilidade. Ela aproveita decisões que o modelo já tomou:

| Decisão do modelo | Consequência para a escala |
|---|---|
| Todo estado tem um único dono (M 12.1) | Dá para dividir sem coordenação entre partes |
| Regras locais, de custo limitado (M 9.4) | Decidir uma escrita não depende do tamanho do ecossistema |
| A verdade é síncrona, a compreensão é progressiva (P20) | Só uma parte pequena do trabalho fica no caminho da escrita |
| O registro é a única fonte da verdade (M 13) | Todo o resto pode ser reconstruído, movido e escalado à parte |
| Compromissos em vez de atomicidade (P24) | Nenhuma operação trava duas partes ao mesmo tempo |

---

## 2. Visão geral

```
                         participantes (sistemas e agentes)
                                       │
                  ┌────────────────────┴────────────────────┐
                  │ PORTA: identidade, propósito,            │
                  │ roteamento por entidade                  │
                  └──────┬──────────────────────────┬────────┘
        escrita e superfície                    profundidade
                         │                              │
   ┌─────────────────────▼──────────────┐   ┌───────────▼──────────────┐
   │ NÚCLEO (por fonte, por partição)    │   │ CONSULTA COM ORÇAMENTO   │
   │  decisor único · regras compiladas  │   │ travessia paralela,      │
   │  estado em memória · registro       │   │ resposta no tamanho certo│
   │  replicado · ligações declaradas    │   └───────────▲──────────────┘
   │  · relógios de prazo                │               │
   └─────────────────────┬──────────────┘               │
                         │ fluxo ordenado de acontecimentos
   ┌─────────────────────▼──────────────────────────────┴─────────────┐
   │ SISTEMA NERVOSO: o fluxo de mudanças de cada partição             │
   └──┬──────────┬──────────────┬──────────────┬──────────────┬───────┘
      ▼          ▼              ▼              ▼              ▼
  Vizinhança  Inferência     Colunar       Avisos e       Cartório e
  (grafo)     (escada de     (análises)    inscrições     conciliação
              custos)
                                                      ┌──────────────┐
                                                      │ COFRE        │
                                                      │ (por titular)│
                                                      └──────────────┘
```

| Componente | Responsabilidade | Caminho |
|---|---|---|
| **Porta** | Autentica o participante, registra o propósito e encaminha à partição dona da entidade | Síncrono |
| **Núcleo** | Decide e grava escritas, serve a superfície | Síncrono |
| **Sistema nervoso** | Publica o registro de cada partição como fluxo ordenado | Assíncrono |
| **Vizinhança** | Mantém o grafo de ligações nos dois sentidos | Assíncrono |
| **Inferência** | Descobre ligações e produz entendimentos | Assíncrono |
| **Colunar** | Projeções para análises | Assíncrono |
| **Avisos** | Entrega mudanças a quem se inscreveu em significados (P14) | Assíncrono |
| **Cartório** | Registra acordos, testemunha passos, concilia (M 12) | Assíncrono |
| **Consulta com orçamento** | Responde perguntas em profundidade | Síncrono, com limites |
| **Cofre** | Guarda e decifra conteúdo pessoal por titular e finalidade (M 11) | Sob demanda |

---

## 3. O núcleo

### 3.1 Divisão

```
ecossistema
 └── fonte (soberania)                     ex.: banco
      └── partição (escala)                ex.: banco/p-017
           └── entidades                   ex.: cartão:4411, seus limites, suas reservas
```

- A divisão por **fonte** vem da soberania (P10) e nunca é desfeita.
- Dentro da fonte, as entidades são distribuídas por **partição** segundo sua identidade. Entidades que mudam juntas
  ficam juntas (3.5).
- A **porta** sabe qual partição é dona de cada entidade e encaminha a escrita ou a leitura direto para ela.

### 3.2 O que cada partição tem

| Peça | Função |
|---|---|
| **Decisor único** | Processa todas as escritas das suas entidades, uma de cada vez, sem travas |
| **Estado em memória** | Valor vigente de cada relação de estado das suas entidades. A superfície lê daqui |
| **Fatia do registro** | Os acontecimentos da partição, replicados em três zonas |
| **Regras compiladas** | Permissões, efeitos, invariantes e prazos das relações e acontecimentos da fonte (M 9.4) |
| **Relógios de prazo** | Prazos das suas entidades. Ao vencer, a própria partição gera o acontecimento (ex.: expiração) |
| **Tabela de idempotência** | Identidades `(acordo, passo)` e pedidos já decididos, com a decisão dada (M 12.5) |
| **Ligações declaradas de ida** | As ligações que saem dos acontecimentos da partição |

### 3.3 O caminho de uma escrita

```
1. chega à partição dona da entidade âncora
2. idempotência      → já decidido? devolve a mesma decisão
3. permissão e dados → recusa explicada se falhar
4. efeitos           → aplicados numa cópia provisória, em memória
5. invariantes       → só nas entidades tocadas
6. registro          → acrescentado e replicado; espera a maioria das réplicas
7. estado            → a cópia provisória vira o estado vigente
8. confirma          → a superfície já enxerga o novo estado
```

- O único custo fora da memória é **uma ida e volta de replicação** (passo 6).
- **Gravação em lote:** escritas que chegam juntas são replicadas numa única ida e volta. A latência quase não muda,
  e a vazão se multiplica.
- **Sem travas:** como só o decisor escreve nas entidades da partição, não há disputa entre processos.

### 3.4 Por que escala

As partições **não compartilham nada**. Mais partições significam mais decisores em paralelo, e a vazão de escrita cresce
de forma linear. Cada máquina roda muitas partições, idealmente uma por núcleo de processador.

### 3.5 O que cruza partições dentro da mesma fonte

Um acontecimento pode tocar entidades de partições diferentes: a compra toca o pedido, o estoque do produto e o comprador.
Há três respostas, nesta ordem de preferência:

1. **Âncora e agrupamento.** Cada tipo de acontecimento declara uma **entidade âncora**, e as entidades que sempre mudam
   com ela ficam na mesma partição. É a regra "se muda junto, tem o mesmo dono" (P24) aplicada às partições.
2. **Compromisso interno.** O que não dá para agrupar usa o mesmo mecanismo de compromisso de M 12, dentro da fonte:
   o pedido reserva uma unidade de estoque na partição do produto. **O mesmo padrão resolve as fronteiras entre fontes
   e entre partições.**
3. **Transação entre partições**, como exceção. Dentro de uma fonte não há problema de soberania, então uma confirmação
   coordenada é aceitável, só que mais lenta.

**Meta:** mais de 90% das escritas decididas numa partição só.

### 3.6 Entidades quentes: cotas

Uma entidade com escritas demais para um único decisor (o estoque de um lançamento, o limite de um cartão corporativo)
tem seu estado **dividido em cotas**, cada uma numa partição:

```
estoque do fone X = 10.000
  cota A (p-01): 2.500    cota B (p-02): 2.500
  cota C (p-03): 2.500    cota D (p-04): 2.500
```

- Cada partição decide sobre a sua cota sem falar com as outras.
- O invariante continua garantido: se cada cota é ≥ 0, o total é ≥ 0.
- Quando uma cota se esgota, ela pede um **repasse** a outra, por compromisso interno.
- O total exato é a soma das cotas, e a superfície pode lê-lo como estado mantido.

Isso vale para todo estado **somável**: estoques, limites, saldos de conta corporativa, contadores. A divisão em cotas
é decidida por entidade e pode ser ligada e desligada conforme a demanda.

Pela porta (spec 40), o operador divide, junta e repõe com `POST /cotas`, e `GET /cotas` dá o saldo de cada cota e o
total. Uma entidade está dividida quando outra cota dela tem saldo; a escrita de quem participa vai então às cotas,
sem mudar nada do lado dele. O `/saude` aponta as entidades que passam de `limiar_de_cotas` escritas por segundo. Por
ora as cotas de uma entidade ficam todas num nó.

---

## 4. O registro é o banco

- A durabilidade está no **registro**. O estado em memória é consequência dele.
- Periodicamente, cada partição salva uma **fotografia** do estado. Recuperar é carregar a última fotografia e reaplicar
  o registro a partir dela.
- **Rebalancear** é mover um grupo de entidades copiando seus trechos de registro e sua fotografia para outra partição,
  sem parar o ecossistema. Durante a mudança, a partição antiga encaminha as escritas para a nova.
  O que existe hoje é mover uma partição inteira de um nó para outro (spec 38): o destino copia o registro pelo fluxo,
  a origem congela a partição pelo tempo de copiar o resto, e o mapa ganha uma versão nova. Durante o congelamento as
  escritas da partição respondem 503, e quem escreveu repete; depois, o nó velho leva as escritas ao novo dono.
- O registro antigo desce de camada de armazenamento (seção 10), mas nunca deixa de existir (P1).

### 4.1 Fotografia e recuperação

Sem fotografia, reiniciar uma partição é reler todo o registro: o tempo de partida cresce com a idade do sistema. A
fotografia corta isso, desde que guarde só o que é quente.

- **O que a fotografia guarda:** a posição N do registro até onde ela vale, o estado vigente de cada entidade, os
  prazos pendentes e as chaves de idempotência ainda válidas.
- **O que ela não guarda:** o histórico de cada valor e o registro em si. Se guardasse, cresceria com o histórico e o
  problema só mudaria de lugar.
- **Recuperar** é carregar a fotografia e aplicar só o registro depois de N. Fotografia ausente ou inválida é descartada,
  e a partição relê tudo: perde tempo, nunca dado. O registro continua sendo a verdade; a fotografia é um atalho.
- **A recuperação não decide de novo:** aplica os efeitos gravados no registro. Por isso uma fotografia continua válida
  mesmo depois de as regras mudarem de versão.
- **A fotografia é gravada por inteiro ou não é gravada.** Ela é escrita à parte e só passa a valer quando está completa.
  Uma queda no meio da gravação deixa a fotografia anterior intacta.
- **Chaves de idempotência têm validade.** Uma chave vale por uma janela declarada pela fonte (por exemplo, 7 dias).
  Sem isso, elas crescem para sempre e entram em toda fotografia.

### 4.2 Registro em segmentos

- O registro é dividido em **segmentos**. O segmento aberto recebe as escritas; os fechados são imutáveis.
- Cada segmento fechado tem um **índice próprio**: por acontecimento e por (entidade, relação). Com ele, "como estava
  em tal instante" e "por que este valor" leem um trecho do disco em vez de varrer o registro.
- Segmentos fechados são a unidade que desce de camada (seção 10) e que se copia ao rebalancear.
- Cada leitor do fluxo (vizinhança, avisos, colunar) faz a própria fotografia junto com a posição em que parou.

Na operação normal, quem cobre a falha é a réplica, que já está carregada (3.2). A fotografia serve para criar réplicas
novas e para recuperar depois de um desastre.

---

## 5. O sistema nervoso

O registro de cada partição é publicado como um **fluxo ordenado de acontecimentos**. Todos os componentes assíncronos
são **leitores** desse fluxo, e cada leitor guarda a posição até onde já leu.

| Leitor | O que faz com cada acontecimento |
|---|---|
| Vizinhança | Grava o sentido de volta das ligações declaradas e indexa as inferidas |
| Inferência | Enfileira a vizinhança do que mudou para a escada de custos |
| Colunar | Acrescenta às projeções de análise, por relação |
| Avisos | Verifica as inscrições em significados e entrega as mudanças |
| Cartório | Atualiza a situação dos acordos e agenda a conciliação |
| Esquecimento | Propaga a destruição de chaves pela linhagem (M 11.4) |

Consequências:
- **Um leitor atrasado nunca atrasa a escrita.** Ele só fica mais atrás.
- **A marca de frescor sai de graça:** é a posição do leitor no fluxo, traduzida em horário (P20).
- **Um leitor novo pode ser criado a qualquer momento** e construir sua projeção lendo o registro desde o início.
- **Cada leitor escala sozinho:** ele lê o fluxo de várias partições em paralelo.

---

## 6. Ligações

- O **sentido de ida** de uma ligação declarada é gravado junto com a escrita, na partição do acontecimento.
- O **sentido de volta** (de Maria para a compra, a partir de Maria) vive na partição de Maria e chega pelo fluxo,
  em milissegundos.
- A escrita fica completa na hora. A navegação nos dois sentidos fica completa quase na hora, com a marca de frescor
  dizendo exatamente quando.

### 6.1 Supernós

As ligações de uma entidade gigante (uma loja com milhões de vendas) são **fatiadas por relação e por período**.
A travessia percorre só as fatias relevantes à pergunta: "as compras desta loja hoje" não lê dez anos de compras.

---

## 7. Consulta com orçamento

Uma pergunta em profundidade vira um **plano de travessia**, executado em paralelo nas partições envolvidas,
sempre com **orçamento**:

| Limite | Exemplo |
|---|---|
| Tempo | 500 ms |
| Saltos | até 3 ligações de distância |
| Entidades visitadas | até 10.000 |
| Tamanho da resposta | um parágrafo |

Se o orçamento acabar, a consulta para e **diz até onde chegou**, em vez de falhar ou demorar indefinidamente.

A consulta sobe uma **escada de leitura**:
1. resumos e entendimentos já prontos;
2. vizinhança próxima;
3. detalhe bruto, só quando pedido.

O filtro de propósito (P18) é aplicado em cada salto, não só no fim. Assim, uma ligação fora do propósito nunca
é atravessada.

---

## 8. Inferência

- Os trabalhadores de inferência leem o fluxo e sobem a escada de custos: identificador → estrutura → semântica (P21).
- Escalam **separados do núcleo**, inclusive em hardware especializado para a camada semântica.
- Trabalham numa **fila por valor**: entidades muito usadas primeiro, entidades frias quando sobra capacidade.
- Usam um **índice de candidatos** para nunca comparar tudo com tudo.
- O resultado entra pelo **caminho normal de escrita**, como acontecimento de um agente (P25). Não há porta especial
  para a inteligência.

---

## 9. Análises e cofre

### 9.1 Colunar

Arquivos organizados **por relação**, num armazenamento barato e ilimitado, com processamento elástico e separado.
Análises pesadas nunca disputam máquina com a escrita nem com a superfície.

### 9.2 Cofre

- Serviço próprio, dividido por **titular**, com as chaves guardadas num guardião dedicado.
- A superfície raramente precisa dele: ela opera sobre identificadores opacos e valores não pessoais.
- A profundidade decifra o que o propósito permite, e o resultado decifrado vive pouco tempo em memória.
- Destruir uma chave é uma operação local ao titular. A propagação aos derivados é feita pelo leitor de esquecimento.

---

## 10. Camadas de armazenamento

| Camada | Guarda | Meio |
|---|---|---|
| **Quente** | Estado vigente, ligações recentes, relógios de prazo, chaves de idempotência válidas | Memória |
| **Morna** | Segmento aberto e segmentos recentes com seus índices, fotografias, vizinhança | Disco rápido |
| **Fria** | Registro antigo, colunar, histórico | Armazenamento barato e durável |

O "esquecer por relevância" (P17) é, fisicamente, **descer de camada**. Nada sai do ecossistema por isso, mas deixa de
ocupar o espaço caro.

---

## 11. Várias regiões

- Cada fonte tem uma **região de origem**, onde ficam os decisores de todas as partições dela, e réplicas de leitura
  em outras regiões. Participantes em várias regiões pedem fontes por região (seção 15, questão 4).
- Uma leitura em réplica carrega uma **marca de posição**. Quem acabou de escrever pode exigir ler pelo menos até a
  própria escrita.
- A divisão por fonte permite **residência de dados**: uma fonte pode exigir que suas partições e seu cofre fiquem num
  país específico.

O que existe hoje (spec 41): cada nó declara a sua `regiao`, e `residencia` diz as fontes que só ficam na região delas.
Um nó, ou a réplica dele, com uma partição de fonte residente em outra região não sobe, e `POST /receber` recusa a
partição. A réplica de um nó pode ficar em outra região, com o arrendamento num balde multirregional. Entre
`us-central1` e `us-east1`, uma ida e volta custa cerca de 34 ms, e ela entra em toda escrita com cópia exigida na
outra região ([medição](docs/medicoes/2026-12-07-nuvem.md)). A residência do cofre e das camadas frias ainda não é
conferida.

---

## 12. Metas de desenho

Metas de ordem de grandeza. A coluna "medido" vem do Rust numa máquina só, com disco local:
[docs/medicoes/2026-12-06.md](docs/medicoes/2026-12-06.md) para o núcleo, e
[docs/medicoes/2026-12-06-final.md](docs/medicoes/2026-12-06-final.md) para a porta, a réplica e as peças do roteiro
(spec 24). Os números dos nós (segunda etapa) estão em
[docs/medicoes/2026-12-06-nos.md](docs/medicoes/2026-12-06-nos.md) (spec 30). Os nós em máquinas separadas, em VMs spot do GCP, estão em
[docs/medicoes/2026-12-06-nuvem.md](docs/medicoes/2026-12-06-nuvem.md) (spec 31). Decisor, réplica e nós rodam na mesma
máquina; a latência de rede entre regiões não está nos números.

| Operação | Meta | Medido |
|---|---|---|
| Leitura na superfície | Abaixo de 1 ms, da memória | 0,5 µs de mediana e 1,1 µs de p99 com 1 milhão de entradas no registro |
| Escrita na superfície | Uma ida e volta de replicação na região: alguns ms | Pela porta, sem réplica: 0,53 ms de mediana e 2,0 ms de p99. Com uma réplica exigida, 1,21 ms de mediana e 2,63 ms de p99: a réplica espera no fluxo em vez de dormir 10 ms quando não há nada novo (spec 34; eram 13 ms e 25 ms, [2026-12-07-final-2.md](docs/medicoes/2026-12-07-final-2.md)) |
| Sentido de volta das ligações e avisos | Milissegundos depois da escrita | O leitor de vizinhança custa 2,7 ms por escrita nova. O aviso pela porta chega em 2,44 ms de mediana e 6,95 ms de p99: a escrita acorda os leitores, que antes andavam a cada 50 ms (spec 35; eram 66 ms, [2026-12-07-final-2.md](docs/medicoes/2026-12-07-final-2.md)) |
| Inferência por identificador e estrutural | Segundos | 74 ms de mediana para uma entidade nova virar entendimento, com 100.000 já indexadas; indexar as 100.000, 0,95 s |
| Inferência semântica | Minutos, ou sob demanda | Fora do núcleo: agentes externos escrevem entendimentos pela porta (ROTEIRO, decisão 4) |
| Vazão de escrita | Linear no número de partições | **Não atingida num disco só:** 920/s com 1 partição, 5.177/s com 8. Pela porta, com os chamadores concorrentes juntados em lote, uma partição faz 21.908/s; com uma réplica exigida, 3.099/s |
| Escritas numa partição só | Mais de 90% | 100% de 8.200 acontecimentos num fluxo de 2.000 pedidos que cruza produto, pedido e conta em partições diferentes, com 4 acontecimentos por pedido e nenhuma transação entre partições |
| Leitura do histórico (`ler_em`) | — | 6 µs de mediana com 1 milhão de entradas, com os índices em memória; a primeira leitura, do disco, 0,76 s |
| Recuperação | — | Com fotografia: 122 ms com 1 milhão de entradas; sem fotografia: 5,1 s |
| Troca de decisor | — | 1,1 s sem escrita, com arrendamento de 1 s: o tempo é o do arrendamento |
| Análise colunar | — | `agregar` sobre 100.000 linhas: 67 ms |
| Leitura fria | — | 30 µs por entrada, contra 29 µs no morno, com o frio no mesmo disco |
| Vazão com as partições em nós | Cresce com os nós | Três partições do banco, 64 chamadores, cada escrita mandada ao dono: 18.236/s num nó, 20.337/s em dois, 24.182/s em três, com os nós dividindo os núcleos e o disco desta máquina. Nos três containers, 8.588/s, com as portas publicadas pelo Docker Desktop no caminho (uma rodada anterior deu 5.860/s: o número dos containers varia entre rodadas) |
| Escrita levada a outro nó | Uma ida e volta a mais | 1,17 ms de mediana e 2,75 ms de p99, contra 0,59 ms e 1,98 ms mandada ao dono: 0,6 ms a mais. A medição não separa as partes; a suspeita é a conexão HTTP nova aberta a cada pedido levado |
| Nós em máquinas separadas | — | Três VMs `e2-standard-2` no GCP, uma partição por nó, medidas de uma quarta VM na mesma VPC: 12.067 escritas/s com 64 chamadores; escrita isolada mandada ao dono, 1,86 ms de mediana e 2,60 ms de p99; levada por outro nó, 4,96 ms e 8,88 ms |
| Escrita levada entre máquinas, com conexões mantidas | Perto da mandada ao dono | Spec 32, mesma máquina e zona: levada por outro nó, 2,63 ms de mediana e 3,28 ms de p99, contra 2,08 ms e 2,89 ms mandada ao dono. O custo de levar caiu de 3,1 ms para 0,55 ms ([2026-12-06-nuvem-2.md](docs/medicoes/2026-12-06-nuvem-2.md)) |
| Réplica e troca de decisor entre máquinas | Troca sem perder o confirmado | Spec 33, réplica de B em outra VM e arrendamento de 6 s num balde do GCS: a VM de B desligada, a primeira escrita aceita pela réplica chega 6,1 s depois de B parar de responder; nada do que foi aceito antes se perde, e a numeração continua. Com a cópia exigida na outra VM, a escrita mandada a B leva 13,7 ms de mediana e 18,1 ms de p99, e a vazão cai para 6.596 escritas/s ([2026-12-06-nuvem-3.md](docs/medicoes/2026-12-06-nuvem-3.md)). Com a réplica esperando no fluxo (spec 34), 5,2 ms e 11,3 ms ([2026-12-06-nuvem-4.md](docs/medicoes/2026-12-06-nuvem-4.md)) |
| Réplica em outra região | Troca sem perder o confirmado; a escrita paga a distância | Spec 41, nós em `us-central1-a`, réplica de B em `us-east1-b`, arrendamento de 6 s num balde `US`. Com a cópia exigida na outra região, a escrita mandada a B leva 40,6 ms de mediana e 43,1 ms de p99, contra 5,2 ms na mesma zona: a ida e volta entre as regiões. A troca de decisor leva 7,0 s, nada se perde e a numeração continua. A leitura com `ate` na réplica, de uma máquina na região de B, leva 34,3 ms, a ida e volta; nenhuma devolveu valor velho. A vazão de 847 escritas/s é a do caminho mais lento: os chamadores de `banco/p1` esperam a outra região, e a rodada termina com eles ([2026-12-07-nuvem.md](docs/medicoes/2026-12-07-nuvem.md)) |

O que os números pedem, em ordem:

1. ~~**Agrupar escritas num único sync**~~ (*group commit*): feito na spec 09 (`escrever_lote`) e na porta (spec 18).
2. ~~**Índices de segmento em cache, com faixa de instantes**~~: feito na spec 10.
3. ~~**Fluxo com espera longa para a réplica**~~: feito na spec 34. O pedido de fluxo fica aberto até haver entrada
   nova, e a réplica puxa cada partição por conta própria. Nesta máquina, a escrita com uma réplica exigida caiu de
   13 ms para 1,23 ms de mediana, e a vazão com réplica, de 3.099 para 12.992 escritas/s
   ([2026-12-07-final.md](docs/medicoes/2026-12-07-final.md)). Entre VMs, de 13,7 ms para 5,2 ms
   ([2026-12-06-nuvem-4.md](docs/medicoes/2026-12-06-nuvem-4.md)); o resto são os dois syncs e as duas idas pela rede.
4. ~~**Leitores da porta acordados pela escrita**~~: feito na spec 35. O decisor acorda o leitor de avisos a cada lote
   sincronizado, quando há alguém inscrito. O aviso pela porta caiu de 62 ms para 2,45 ms de mediana, e a vazão com
   réplica ficou igual: 13.202 escritas/s, contra 13.269, na mediana de cinco rodadas
   ([2026-12-07-final-2.md](docs/medicoes/2026-12-07-final-2.md)). A vizinhança continua a cada 50 ms: acordá-la a cada
   lote levava o disco das escritas.
5. ~~**Estado da inferência incremental**~~: feito na spec 36. O inferidor anexa a um diário só o que cada trecho mudou, e
   regrava o estado inteiro só quando o diário passa do tamanho dele. Com 100.000 entidades indexadas, uma entidade nova
   vira entendimento em 3,1 ms de mediana, contra 77 ms ([2026-12-07-final-3.md](docs/medicoes/2026-12-07-final-3.md)).
   A indexação inicial das 100.000, um trecho só, ficou cerca de 25% mais lenta: ela grava no diário e regrava o
   estado.
6. ~~**Partições em máquinas diferentes**~~: feito na segunda etapa (specs 25 a 30), com o mapa de partições por nó.
   Nesta máquina os nós ainda dividem o disco, e a vazão de três nós fica em 1,3 vez a de um. Em VMs separadas
   (spec 37), três nós dão 1,92 vez a vazão de um (10411 contra 5436 escritas/s), e dois, 1,51: cresce com os nós, um
   pouco abaixo da linha reta. Uma testadora com o dobro de núcleos não aumentou a vazão, então o gargalo não é ela
   ([medição](docs/medicoes/2026-12-07-nuvem-vazao.md)).
7. ~~**Conexões mantidas entre nós**~~: feito na spec 32. Cada nó guarda as conexões com os outros e o endereço
   resolvido de cada nome. Entre VMs, o custo de levar uma escrita a outro nó caiu de 3,1 ms para 0,55 ms de mediana, e
   o p99 da levada, de 8,88 ms para 3,28 ms. A suspeita estava certa: o custo era a conexão nova e a resolução do nome.

---

## 13. Gargalos e respostas

| Gargalo | Resposta | Onde |
|---|---|---|
| Entidade quente | Cotas | 3.6 |
| Supernó | Ligações fatiadas e travessia com orçamento | 6.1, 7 |
| Acontecimento que cruza partições | Âncora, compromisso interno, transação como exceção | 3.5 |
| Leitores atrasados | Não afetam a escrita, e o atraso é visível | 5 |
| Custo de inferência | Fila por valor, escada de custos, só na vizinhança | 8 |
| Rebalanceamento | Mover trechos de registro sem parar | 4 |
| Latência do cofre | Só a profundidade decifra, com vida curta em memória | 9.2 |
| Falha de uma partição | Réplicas com o registro; uma delas assume o papel de decisor | 3.2, 4 |
| Partida lenta com registro longo | Fotografia só do quente, registro em segmentos com índice | 4.1, 4.2 |

---

## 14. Como começar

O primeiro protótipo roda **numa máquina só, com as mesmas fronteiras**:

- partições como unidades separadas dentro do processo, cada uma com seu decisor, estado e registro;
- comunicação entre partições **só por mensagens e pelo fluxo**, nunca por memória compartilhada;
- leitores assíncronos já como leitores do fluxo.

Quando for hora de escalar, cada partição vai para uma máquina sem mudar a lógica. Se as fronteiras estiverem certas desde
o primeiro dia, escalar vira um trabalho mecânico.

---

## 15. Questões respondidas

As cinco questões que ficaram abertas no desenho, com a resposta escolhida pelo humano em 2026-12-07.

1. **Escolha da âncora.** Cada tipo de acontecimento declara o papel âncora no domínio, e o agrupamento vem do próprio
   id da entidade: `reserva:R1@cartao:4411` fica na partição de `cartao:4411` (seção 3.5). **O agrupamento é fixo**,
   porque está no id e o id não muda. Quando o padrão de uso muda e o agrupamento deixa de ser bom, o que não agrupa
   segue por compromisso interno. A porta mede a fração das escritas decididas numa partição só e a mostra, para que
   o operador veja quando ela cai abaixo da meta de 90% (spec 39, `agrupamento` no `/saude`).
2. **Quando dividir em cotas.** O domínio declara quais relações somáveis admitem cotas (spec 16). **Quem liga,
   desliga e rebalanceia é o operador**, pela porta. A porta mede as escritas por segundo de cada entidade dessas
   relações e aponta as que passam de um limiar. Não há decisão automática que possa oscilar. O desequilíbrio entre
   cotas custa tentativas a mais, e não recusas, porque a escrita numa cota esgotada tenta as outras (spec 40).
3. **Troca de decisor.** A réplica só decide depois de tomar uma época nova por arrendamento num lugar de criação
   exclusiva (specs 29 e 33). Quem perdeu a época para de decidir quando o arrendamento vence e não volta sozinho.
   Entre regiões, o lugar do arrendamento é um balde multirregional: é configuração, e não código.
4. **Custo da replicação entre regiões.** **Uma região de origem por fonte.** Quem tem participantes em várias regiões
   divide em fontes por região (por exemplo, `loja-br` e `loja-eu`), ligadas pelo compromisso entre fontes. Isso também
   dá a residência de dados por fonte (seção 11).
5. **Orçamentos padrão.** Uma consulta sem orçamento declarado recebe 500 ms, 3 saltos, 10.000 entidades e 1.000
   acontecimentos listados, o mesmo para todos (`Orcamento::default`). O participante declara outro quando precisa, e a
   resposta cortada diz até onde chegou e por quê.
