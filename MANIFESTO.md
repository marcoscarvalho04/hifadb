# Manifesto do Hifa: um ecossistema de informação para a era dos agentes

> Um ecossistema em que cada dado **é verdade no presente**, **existe em suas ligações**, **lembra como chegou lá**
> e **carrega as regras e o significado que o governam**. Um sistema que só precisa do dado o recebe **literal e direto**.
> Um agente que precisa entender **navega por tudo o que o conecta**.

Este documento não fala de tecnologia. Ele é a régua contra a qual toda decisão técnica futura será medida.
Se uma solução contraria um princípio daqui, ou a solução está errada ou o princípio precisa ser revisto
explicitamente, nunca contornado em silêncio.

---

## Por que agora

As formas de guardar informação que conhecemos nasceram num mundo com três condições:

1. **Guardar era caro.** Por isso se guardava só o valor atual e se descartava como ele chegou lá.
2. **A máquina não entendia nada.** O significado, as regras e as ligações tinham de viver fora do dado:
   no código das aplicações, na documentação, na cabeça das pessoas.
3. **Quem lia já sabia onde procurar.** A leitura era por endereço, não por pergunta.

As três condições se inverteram:

1. **Guardar é quase de graça.** O recurso escasso agora é a **atenção**: contexto, tempo de interpretação, confiança.
2. **Existe um interpretador.** A máquina entende o que guarda, ao escrever e ao ler.
3. **Quem lê não sabe onde está a resposta.** Ele sabe *o que quer saber*.

---

## Do armazém ao ecossistema

Num armazém, cada coisa está numa prateleira esperando ser buscada. Ela não sabe de onde veio,
não sabe com o que se relaciona e não reage quando algo muda ao redor.

Num ecossistema, nada existe isolado. Pense num marketplace: comprador, vendedor, produto, pagamento, entrega e reputação
vêm de **sistemas diferentes**, com **naturezas diferentes** e **donos diferentes**. Mesmo assim, formam um só tecido:
a compra liga o comprador ao vendedor, o pagamento liga a compra ao banco, a entrega liga a compra a um endereço
e a reputação liga o vendedor a todas as suas vendas.

O ecossistema é esse tecido. Os **participantes** que se conectam a ele são de dois tipos:

- **Sistemas**, que fazem operações conhecidas: atualizar um saldo, aprovar uma compra, baixar um estoque.
- **Agentes inteligentes**, que precisam entender: por que isto aconteceu, o que isto afeta, o que fazer agora.

---

## Um dado é um nó, não uma célula

Um dado solto é só um valor. Um dado de verdade tem **ligações**, e elas fazem parte do que ele é.

Uma pessoa não é apenas um nome e um documento. Ela **está** numa sala de aula, **pertence** a uma família,
**professa** uma religião, **mora** num endereço, **trabalha** numa empresa e **comprou** num marketplace.
Essas ligações não são informações acessórias que se juntam depois. Elas são **indissociáveis** do dado
e não podem ser ignoradas nem perdidas.

As ligações também são dados, com a mesma riqueza:
- **De onde vieram:** a escola informou a matrícula, a própria pessoa declarou a religião.
- **Quando valem:** esteve na turma 3B em 2024 e está na 4A em 2025.
- **Com que certeza:** "irmã de" foi declarado num documento ou inferido por endereço e sobrenome.
- **Quem pode vê-las:** a ligação com uma religião existe, mas não é visível a qualquer propósito.

---

## Dois modos de uso: superfície e profundidade

O mesmo dado é servido de duas formas, sem nunca deixar de ser uma verdade só:

| | **Superfície** | **Profundidade** |
|---|---|---|
| **Quem usa** | Sistemas | Agentes inteligentes (e pessoas investigando) |
| **O que precisa** | O valor atual e a transação imediata | Ligações, história, causas, significado |
| **Forma** | Literal e direta: "saldo = R$ 3.200" | Navegável: "este saldo, desta conta, desta pessoa, que..." |
| **Exemplo** | Debitar R$ 1.800 do saldo | "Por que este cliente está usando tanto o limite?" |
| **Prioridade** | Velocidade, exatidão, previsibilidade | Contexto, conexão, compreensão |

**A superfície nunca paga pelo custo da profundidade.** Uma atualização de saldo não carrega história, ligações
nem interpretação: ela recebe a transação e o propósito imediato, e nada mais. Ainda assim, tudo o que a profundidade
precisa continua existindo e está ligado ao mesmo dado.

---

## As três naturezas da informação

Todo dado e toda ligação do ecossistema têm uma destas três naturezas, e elas nunca se confundem:

| Natureza | O que é | Exemplo em dado | Exemplo em ligação | Pode mudar? |
|---|---|---|---|---|
| **Acontecimento** | Algo que ocorreu ou foi observado | "Compra de R$ 1.800 aprovada às 14h32" | "Matriculou-se na turma 4A em 02/02" | Nunca |
| **Estado** | Como as coisas **são agora** | "Limite disponível: R$ 3.200" | "Está na turma 4A" | Só por meio de um novo acontecimento |
| **Entendimento** | O que as coisas **significam** | "Uso acima do padrão deste cliente" | "Provavelmente irmã de Ana" | Sim, pode ser revisto |

O **estado é verdade a priori**: atual, autoritativo e imediatamente disponível. O **entendimento** é onde a inteligência
interpreta, e ele nunca altera o estado.

---

## O custo de ligar

Ligar dados tem um custo, e esse custo entra em choque com a disponibilidade: quanto mais se tenta entender no momento
da escrita, mais a escrita demora. O ecossistema resolve isso separando o que precisa ser imediato do que pode amadurecer.

### A maioria das ligações não precisa ser inferida

Um acontecimento **já é uma ligação**. A compra liga comprador, vendedor, produto, pagamento e endereço. A matrícula liga
aluno, turma e escola. A fonte já sabe essas ligações no momento da escrita. O primeiro dever do ecossistema é
**não perdê-las**: elas entram junto com o acontecimento, sem custo extra.

### A escada de custos

O que não vem declarado é descoberto do degrau mais barato ao mais caro. Cada degrau só é usado quando o anterior não basta:

| Degrau | Como se descobre | Custo | Exemplo |
|---|---|---|---|
| **Declarada** | Está no próprio acontecimento | Zero | A compra informa o comprador |
| **Por identificador** | Chave em comum entre fontes | Baixo e determinístico | O mesmo documento no banco e na escola |
| **Estrutural** | Atributos ou vizinhança em comum | Médio | Mesmo endereço e sobrenome: provável família |
| **Semântica** | Interpretação do conteúdo | Alto | "Esta reclamação é sobre aquele pedido" |

### A verdade é síncrona; a compreensão é progressiva

| Momento | O que fica disponível | Quem depende disso |
|---|---|---|
| **Na escrita, sem espera** | O acontecimento, o novo estado e as ligações declaradas | Sistemas na superfície |
| **Logo depois, em segundo plano** | Ligações por identificador e estruturais, **só na vizinhança do que mudou** | Agentes que precisam de contexto recente |
| **Sob demanda ou em consolidação** | Ligações semânticas, quando alguém pergunta ou num ciclo periódico de "sono" | Agentes investigando em profundidade |

A disponibilidade tem níveis, e eles são **declarados**: quem lê em profundidade sabe até quando a compreensão está
atualizada ("ligações inferidas até as 14h40").

### Como o custo é contido

- **Só candidatos plausíveis são comparados.** Nunca se compara tudo com tudo. Primeiro se separa um grupo pequeno
  de candidatos (mesmo CEP, mesmo sobrenome, significado próximo), e só eles passam pelo teste mais caro.
- **Uma mudança só mexe na sua vizinhança.** Uma compra nova reavalia o comprador, o vendedor e o produto envolvidos,
  não o ecossistema inteiro.
- **Invalidar é barato; reavaliar é sob demanda.** Uma ligação inferida guarda a evidência que a sustentou. Se a evidência
  muda, a ligação é só marcada para reavaliação, como uma célula de planilha que fica "suja", e só é recalculada quando alguém precisa dela.
- **O investimento acompanha o valor.** O que é muito usado recebe inferência ansiosa. O que é pouco usado recebe inferência preguiçosa.
- **Nem todo atributo em comum é uma ligação.** "Mora em São Paulo" é um atributo, não uma ligação com milhões de pessoas.
  Uma ligação precisa ter significado.

### Promoção: quando uma ligação inferida vira verdade

Uma ligação inferida **nasce como entendimento**, com evidência e certeza. Ela só vira **estado** por **promoção explícita**,
e a promoção é um acontecimento com autor. Ela pode ser feita por:

- **a fonte**, que confirma a ligação;
- **uma regra de alta confiança**, por exemplo um identificador que bate exatamente;
- **uma pessoa ou um agente autorizado**, que aprova a ligação.

Assim, um erro de inferência nunca contamina a verdade operacional.

---

## Os princípios

### I. Verdade

#### 1. O que aconteceu é sagrado

Todo acontecimento é registrado exatamente como ocorreu: o quê, de quem, de onde, quando. Ele nunca é alterado nem apagado.
Um erro se corrige com um **novo acontecimento** (um estorno ou uma correção), nunca reescrevendo o anterior.

- **Nunca:** apagar ou editar um acontecimento para "consertar" o estado.

#### 2. O estado atual é verdade, imediata e exata

O valor atual de cada coisa é **autoritativo**, está **sempre disponível na hora**, sem precisar ser reconstruído,
e é a consequência **determinística** dos acontecimentos sob as regras.

- **Na prática:** perguntar "qual é o saldo agora?" nunca exige interpretação, estimativa nem espera.
- **Nunca:** deixar o interpretador "achar" um valor de estado, ou deixar um entendimento alterar o estado.

#### 3. O estado lembra como chegou até aqui

Todo estado sabe **qual acontecimento o produziu** e qual era o valor anterior. Dá para perguntar o que era verdade
em qualquer momento e o que mudou desde então. A história está **disponível**, mas não é **imposta** a quem não precisa dela.

- **Nunca:** perder o passado ao registrar o presente.

#### 4. O entendimento é derivado e pode ser refeito

Classificações, padrões, resumos, ligações inferidas e riscos são **entendimento**. Ele é construído sobre
acontecimentos e estados, pode ser revisto, refeito ou descartado sem perda, e reinterpretar todo o histórico é uma operação normal.

- **Nunca:** apresentar um entendimento como se fosse um estado ou um acontecimento.

#### 5. Todo entendimento carrega sua evidência e sua certeza

Nenhum entendimento existe sem apontar **de quais acontecimentos, estados e ligações veio**, **com que confiança** e
**quem o produziu**: uma pessoa, uma regra ou um agente.

- **Na prática:** "por que você concluiu isso?" sempre tem resposta.

#### 6. Contradição é estado normal, não erro

Fontes discordam e entendimentos divergem. O ecossistema **mantém as versões conflitantes**, torna o conflito visível
e registra como e por quem ele foi resolvido. Dentro de cada fonte, o estado é um só. O que pode estar em disputa são as
versões de fontes diferentes e os entendimentos.

- **Nunca:** resolver um conflito em silêncio, por ordem de chegada.

### II. Ligação

#### 7. Um dado existe em suas ligações

As ligações de um dado fazem parte dele: são **indissociáveis**, **nunca ignoradas** e **nunca perdidas**.
Não são algo que se "monta" depois, cruzando tabelas: elas existem desde que se conhecem, junto com o dado.

- **Por quê:** um agente que vê um dado sem suas ligações vê um valor, não uma realidade. É por meio das ligações que ele raciocina.
- **Na prática:** a partir de uma pessoa, chega-se à turma, à família, às compras e ao endereço, e de cada um deles volta-se à pessoa.
- **Nunca:** uma ligação que só existe dentro do código de alguma aplicação.

#### 8. Ligações são dados de primeira classe

Toda ligação tem **natureza** (acontecimento, estado ou entendimento), **origem**, **validade no tempo**, **certeza**,
**regras** e **controle de acesso** próprios. Entre elas, estão as ligações de **causa e consequência**:
o que produziu este dado e o que depende dele.

- **Na prática:** "o que é afetado se isto mudar?" e "por que isto está assim?" são perguntas naturais.
- **Nunca:** tratar uma ligação como uma linha sem história, sem origem e sem dono.

#### 9. A identidade atravessa fontes

A mesma pessoa, empresa ou produto aparece em fontes diferentes: a escola, o banco, o marketplace.
O ecossistema **reconhece que são a mesma coisa**, diz **com que evidência e com que certeza**
e consegue **desfazer** o reconhecimento se ele se mostrar errado.

- **Por quê:** sem identidade comum, o ecossistema vira uma coleção de ilhas.
- **Nunca:** fundir identidades de forma irreversível ou sem evidência.

#### 10. Cada fonte é soberana; as ligações atravessam fronteiras

Cada fonte continua dona dos seus dados, das suas regras e da sua verdade. O ecossistema **conecta sem tomar posse**:
liga o que vem de lugares diferentes, de naturezas diferentes, sem obrigar todos a uma forma única.

- **Por quê:** um ecossistema real (um marketplace, uma cidade, uma cadeia produtiva) nunca tem um dono só.
- **Nunca:** exigir que uma fonte abra mão da sua autoridade para participar.

### III. Ecossistema

#### 11. Superfície literal, profundidade sob demanda

Quem só precisa operar recebe o dado **literal e direto**: o valor atual e a transação imediata.
Quem precisa entender **navega em profundidade**: ligações, história, causas, significado.
É o mesmo dado e a mesma verdade, servidos em duas profundidades.

- **Por quê:** um débito de saldo e uma investigação de fraude têm necessidades opostas, e nenhuma pode ser sacrificada pela outra.
- **Na prática:** a superfície é tão simples e rápida quanto se nada mais existisse.
- **Nunca:** fazer a operação simples pagar o custo da compreensão profunda, nem empobrecer a profundidade para acelerar a superfície.

#### 12. As regras vivem com o dado

O que pode e o que não pode acontecer com um dado (seus limites, invariantes, quem pode alterá-lo e em que condições)
faz parte do próprio dado. O ecossistema **recusa** o que viola as regras, venha a escrita de onde vier.

- **Na prática:** um participante que nunca viu o ecossistema não consegue deixar um saldo negativo, porque o próprio dado impede.
- **Nunca:** depender de que todo participante conheça e respeite as regras por conta própria.

#### 13. O significado mora junto com o dado

O que cada coisa e cada ligação são, o que querem dizer, em que unidade estão e a que se referem fazem parte do próprio dado,
e não de um documento externo. O ecossistema consegue explicar a si mesmo.

- **Nunca:** exigir que o significado esteja num código-fonte, num wiki ou na cabeça de alguém.

#### 14. Mudança se propaga

Um update não é uma escrita isolada: é um **acontecimento no ecossistema**. Quem depende do que mudou é afetado e
reage. Interessados se inscrevem em **significados** ("avise quando o risco deste cliente mudar"), não em lugares.

- **Na prática:** a compra reduz o limite, o limite atualiza o risco, e o risco dispara o alerta, tudo rastreável na cadeia.
- **Nunca:** obrigar quem precisa de uma mudança a ficar perguntando repetidamente se ela aconteceu.

#### 15. O entendimento se organiza sozinho; a forma do estado evolui às claras

O entendimento **emerge e se consolida continuamente**: o ecossistema descobre ligações, agrupa, abstrai e oferece
várias lentes sobre o mesmo conhecimento. A forma do estado também pode evoluir, mas sempre como mudança
**explícita, atribuída e versionada**, porque o estado é verdade.

- **Nunca:** recusar uma informação porque ela "não cabe", nem mudar o sentido de um estado sem registro.

### IV. Acesso

#### 16. Na profundidade, lê-se por intenção e no tamanho certo

Na superfície, o participante pede o que já sabe que quer. Na profundidade, quem pergunta diz **o que quer saber**
("por que este limite caiu?", "quem está ligado a esta pessoa?"), e o ecossistema encontra o caminho pelas ligações.
A resposta vem em **níveis de abstração**, do panorama ao acontecimento bruto, no tamanho que quem pergunta consegue absorver.

- **Nunca:** obrigar quem pergunta a conhecer a organização interna, nem devolver volume no lugar de entendimento.

#### 17. Esquecer é uma função

O que perde relevância é **comprimido e afastado** e cede espaço de atenção ao que importa.
Nada disso atinge o estado atual nem as ligações vigentes, e o caminho de volta a cada acontecimento continua existindo.

- **Nunca:** confundir esquecer (deixar de destacar) com apagar (perder o acontecimento).

#### 18. A ligação existe; quem a vê depende do propósito

O que se pode saber depende de **quem pergunta e para quê**, e esse controle desce até **cada dado e cada ligação**.
Ligações sensíveis (família, religião, saúde) não são ignoradas nem apagadas: elas existem e só ficam visíveis
para o propósito que as justifica. Toda leitura e toda escrita têm autor e motivo registrados.

- **Por quê:** quanto mais conectado o ecossistema, mais uma ligação revela, e agentes atravessam fronteiras que sistemas nunca atravessavam.
- **Nunca:** liberar tudo a um agente porque ele precisa de uma parte, nem apagar uma ligação para escondê-la.

#### 19. Todo participante é atribuído e toda participação é compensável

Sistemas e agentes registram acontecimentos, criam ligações, produzem entendimentos e reagem a mudanças.
Toda participação tem **autoria**, respeita as regras do dado (princípio 12) e pode ser **compensada**
por um novo acontecimento ou **isolada** se se mostrar errada, sem contaminar o resto.

- **Nunca:** aceitar uma escrita que não se possa atribuir nem compensar.

### V. Custo de ligar

#### 20. A verdade é síncrona; a compreensão é progressiva

O acontecimento, o novo estado e as ligações declaradas ficam disponíveis **no momento da escrita**. Ligações inferidas
amadurecem **depois**, em níveis, e cada nível declara até quando está atualizado.

- **Por quê:** se a escrita esperasse a compreensão, a superfície pagaria pela profundidade (princípio 11).
- **Nunca:** atrasar uma escrita para inferir ligações, nem apresentar uma compreensão desatualizada como se estivesse em dia.

#### 21. O que a fonte sabe nunca se perde; o que falta se descobre do mais barato ao mais caro

Toda ligação que a fonte já conhece entra junto com o acontecimento. O que falta é descoberto pela escada
(identificador, depois estrutura, depois semântica), comparando apenas candidatos plausíveis, apenas na vizinhança do que mudou,
com investimento proporcional ao valor.

- **Nunca:** inferir algo que a fonte poderia ter declarado, nem recalcular o ecossistema inteiro por causa de uma mudança local.

#### 22. Ligação inferida só vira estado por promoção

Uma ligação inferida é entendimento até ser **promovida** pela fonte, por uma regra de alta confiança ou por uma pessoa
ou agente autorizado. A promoção é um acontecimento com autor e pode ser compensada. Quando a evidência de uma ligação muda,
a ligação é marcada para reavaliação.

- **Nunca:** deixar uma inferência virar verdade operacional em silêncio.

### VI. Titularidade

#### 23. Esquecer um titular é estrutural, não uma exclusão

O que aconteceu continua tendo acontecido, mas **quem** estava nele pode ser esquecido. A estrutura (que houve uma compra,
de que valor, em que loja) fica separada do **conteúdo pessoal** (quem comprou), que só existe enquanto houver uma
**finalidade** que justifique guardá-lo. Quando a finalidade acaba, o conteúdo se torna ilegível em todos os lugares
ao mesmo tempo, e tudo o que foi derivado dele é encontrado pela linhagem e desfeito.

- **Por quê:** o direito de ser esquecido não pode depender de apagar acontecimentos (P1) nem de encontrar cópias que
  ninguém sabe onde estão.
- **Na prática:** revogar um consentimento esquece exatamente o que ele permitia, e o fim de uma retenção legal esquece
  sozinho, sem ninguém precisar lembrar.
- **Nunca:** guardar conteúdo pessoal sem uma finalidade declarada, nem registrar no próprio esquecimento o que foi esquecido.

Esquecer um titular é diferente de esquecer por relevância (P17). O primeiro torna o conteúdo **ilegível para sempre**.
O segundo apenas deixa de destacar.

### VII. Entre soberanos

#### 24. Entre soberanos não há atomicidade, há compromissos

Todo estado tem **um único dono**, e só ele o escreve. Quando uma operação atravessa fontes, cada dono decide sobre o próprio
estado. A coordenação acontece por **compromissos**: o dono reserva algo a favor de outra parte, com **prazo** e
**desfecho padrão**, e depois cumpre, cancela ou deixa expirar. O ecossistema **registra e testemunha** o acordo
entre as partes, sem decidir por nenhuma delas, e torna visível o que está pendente.

- **Por quê:** fazer duas fontes mudarem "tudo ou nada" exige que uma trave os dados da outra ou que ambas esperem um
  coordenador, o que viola a soberania (P10) e a disponibilidade (P20).
- **Na prática:** o banco reserva o valor da compra na hora e o limite já reflete a reserva. Se a loja nunca confirmar,
  a reserva expira sozinha. Um pedido repetido nunca produz um efeito duplicado, e as visões das partes são conciliadas.
- **Nunca:** deixar uma fonte escrever o estado de outra, nem criar um compromisso que possa ficar pendente para sempre.

Duas regras de desenho decorrem disso:
- **Se duas coisas precisam sempre mudar juntas, elas têm o mesmo dono.** Atomicidade exigida entre fontes indica uma
  fronteira de soberania mal desenhada.
- **Se precisa ser instantâneo entre soberanos, cria-se uma autoridade comum**, que é um soberano novo, com estado
  próprio, e não uma exceção à soberania.

### VIII. Regras

#### 25. Regras são determinísticas, locais e explicáveis; a inteligência age por acontecimentos

As regras que decidem uma escrita dão sempre a mesma decisão para a mesma entrada, olham só para o que o acontecimento
toca na própria fonte e explicam toda recusa. Elas dizem quem pode agir, o que cada acontecimento muda, o que nunca pode
ser verdade e o que acontece quando um prazo vence. Cada regra é escrita pela fonte dona, em linguagem natural e
em forma exata, e é versionada.

O julgamento ("esta compra é suspeita?") não entra na regra. Um agente conclui antes e registra um acontecimento,
que passa pelas regras como qualquer outro.

- **Por quê:** uma escrita não pode esperar uma interpretação nem depender dela (P2, P20), e um agente precisa
  entender por que foi recusado para conseguir se ajustar.
- **Na prática:** qualquer participante pode simular uma escrita antes de fazê-la, e toda decisão sabe qual versão de
  regra a tomou. Quando uma regra precisa de um total, o total vira um estado mantido a cada mudança.
- **Nunca:** deixar uma inferência decidir uma escrita, nem uma regra cujo custo dependa do tamanho do ecossistema.

### IX. Escala

#### 26. A escala vem das fronteiras

O ecossistema é dividido em partes que **não compartilham nada**: cada fonte em partições, cada partição com um único
decisor para as suas entidades. O **registro é a verdade**, e tudo o que não é a escrita síncrona (ligações de volta,
inferência, análises, avisos) é um **leitor** desse registro, que cresce com mais máquinas sem tocar na escrita.
O que muda junto fica junto. O que não pode ficar junto se coordena por compromisso. O que é disputado demais se
divide em cotas.

- **Por quê:** se as fronteiras estiverem certas, escalar é acrescentar partes. Se estiverem erradas, nenhum poder
  computacional compensa a coordenação entre elas.
- **Na prática:** a capacidade de escrita cresce com o número de partições, um leitor lento nunca atrasa uma escrita e
  uma consulta em profundidade sempre tem orçamento e diz até onde chegou.
- **Nunca:** colocar no caminho da escrita algo que dependa do tamanho do ecossistema, nem uma consulta sem limite.

---

## As tensões assumidas

Estes princípios puxam em direções opostas. Isso é esperado, e as tensões precisam ser decididas abertamente:

| Tensão | Entre |
|---|---|
| **Superfície × profundidade** | Uma operação literal e instantânea (2, 11) e um dado que carrega ligações, história, regras e significado (3, 7, 12, 13) |
| **Soberania × conexão** | Cada fonte dona da sua verdade (10) e ligações e identidades que atravessam fontes (7, 9) |
| **Ligação × privacidade** | Ligações indissociáveis, nunca ignoradas (7) e ligações sensíveis visíveis só por propósito (18) |
| **Identidade × erro** | Reconhecer a mesma coisa entre fontes (9) e o risco de fundir o que é diferente |
| **Propagação × estabilidade** | Mudança que se propaga (14) e o risco de efeitos em cascata e ciclos |
| **Emergência × verdade** | Entendimento e ligações que se descobrem sozinhos (15) e estado que só muda às claras (2) |
| **Interpretar × custo** | Entender e ligar profundamente (4, 16) e o custo de interpretar em escala (17, 21) |
| **Frescor × disponibilidade** | Ligações sempre atualizadas (7) e escrita que nunca espera a compreensão (20) |
| **Imutabilidade × esquecimento** | O que aconteceu nunca se apaga (1) e o titular pode ser esquecido (23) |
| **Conexão × anonimato** | Ligações ricas (7) e um titular esquecido que não pode ser reconhecido pelo padrão das ligações que sobraram (23) |
| **Soberania × atomicidade** | Cada fonte decide sozinha sobre o próprio estado (10, 24) e operações de negócio que precisam acontecer por inteiro em várias fontes |
| **Prazo × certeza** | Compromissos que expiram sozinhos (24) e a janela em que o mundo está "pendente" e ninguém sabe ainda o desfecho |
| **Expressividade × custo** | Regras capazes de expressar o negócio (12) e regras locais, de custo limitado, verificadas em toda escrita (25) |
| **Partição × ligação** | Partes que não compartilham nada (26) e ligações que atravessam qualquer fronteira (7) |
| **Inferência × confiança** | Descobrir ligações automaticamente (21) e só promovê-las a verdade com autoria (22) |
| **Autonomia × autoridade** | Participantes que agem livremente (19), mas alguém precisa responder pelas conclusões (5, 6) |

---

## A régua

Antes de adotar qualquer solução, pergunte:

1. Um sistema consegue operar o dado de forma literal e direta, sem pagar pelo resto?
2. Um agente consegue navegar a partir de qualquer dado por todas as suas ligações?
3. O valor atual está disponível na hora, exato, sem reconstrução?
4. Todo estado sabe qual acontecimento o produziu?
5. Acontecimento, estado e entendimento estão separados, tanto nos dados quanto nas ligações?
6. As ligações têm origem, tempo, certeza e acesso próprios?
7. A mesma coisa vinda de fontes diferentes é reconhecida, com evidência e de forma reversível?
8. Cada fonte mantém sua autoridade ao participar?
9. As regras e o significado vivem com o dado, e não só nas aplicações?
10. Uma mudança chega a quem depende dela?
11. Uma ligação sensível existe sem ficar exposta a qualquer propósito?
12. Toda escrita tem autor, motivo e uma forma de compensação?
13. A escrita fica disponível sem esperar nenhuma inferência de ligação?
14. Quem lê em profundidade sabe até quando a compreensão está atualizada?
15. As ligações que a fonte já conhece entram junto com o acontecimento?
16. Uma mudança local só provoca trabalho na sua vizinhança?
17. Uma ligação inferida só vira estado por promoção explícita?
18. Todo conteúdo pessoal tem uma finalidade declarada que justifica guardá-lo?
19. Esquecer um titular é possível sem apagar nenhum acontecimento e alcança tudo o que foi derivado dele?
20. Todo estado tem um único dono, e só ele o escreve?
21. Toda operação entre fontes termina, mesmo que uma das partes desapareça?
22. Um pedido repetido nunca produz um efeito duplicado?
23. O que está pendente entre fontes é visível para quem precisa saber?
24. A decisão de uma escrita é determinística e de custo independente do tamanho do ecossistema?
25. Toda recusa diz qual regra, em qual versão, e o que faltou?
26. O julgamento de um agente entra no ecossistema só como acontecimento, e nunca dentro de uma regra?
27. A capacidade de escrita cresce acrescentando partes, sem coordenação nova entre elas?
28. Algum componente fora da escrita síncrona consegue atrasar uma escrita?
29. Toda consulta em profundidade tem orçamento e diz até onde chegou?

Um "não" a qualquer uma dessas perguntas precisa de justificativa escrita.
