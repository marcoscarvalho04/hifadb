# Roteiro

A ordem das specs que leva do núcleo de hoje ao objetivo. Cada uma fecha com veredito independente antes da seguinte.

## O objetivo

O ecossistema inteiro do diagrama da [ARQUITETURA](../ARQUITETURA.md) (seção 2) rodando em Rust numa máquina só, com as
fronteiras definitivas (seção 14): porta, núcleo, sistema nervoso, vizinhança, consulta com orçamento, compromissos e
acordos, cotas, avisos, inferência, cofre, colunar e camadas de armazenamento. As peças de distribuição (réplica e troca
de decisor) são provadas entre processos na mesma máquina.

Fica fora do roteiro, como etapa posterior e mecânica (seção 14): pôr cada partição numa máquina real, e várias regiões.

## Onde estamos

Specs 01–41 fechadas, cada uma com veredito independente em `docs/specs/`. O ecossistema do diagrama roda em Rust:

- **Núcleo:** decisão, escrita em lote, segmentos, fotografias, índices e camadas.
- **Leitores do fluxo:** vizinhança, avisos, encaminhador, cartório, inferência, colunar e esquecimento.
- **Consulta e cotas:** consulta com orçamento e cotas.
- **Porta e cofre:** a porta HTTP e o cofre por titular e finalidade.
- **Réplica:** réplica com troca de decisor por arrendamento.
- **Nós (segunda etapa):** as partições ficam em nós diferentes, um container por nó, com volume próprio. Cada nó
  decide as suas partições e leva ao dono o resto, escritas, leituras e passos de acordo. Os leitores de cada nó
  leem o fluxo de todos. A réplica de um nó roda em outro container e assume quando ele para.

A prova mais fraca da primeira etapa está fechada: a troca de decisor agora acontece entre processos, em containers
diferentes (spec 29).

Os números estão na ARQUITETURA, seção 12, e o que eles pedem está na lista de lá. Os nós já foram medidos em máquinas
separadas, no GCP (spec 31), as conexões entre eles ficam mantidas (spec 32), e a réplica de um nó assume de outra
máquina, com o arrendamento num balde do GCS (spec 33). Uma partição já muda de nó sem parar nenhum (spec 38).

Depois das questões da seção 15 (quarta volta): o agrupamento das escritas numa partição é medido (spec 39), as cotas
de uma entidade quente se dividem e se juntam pela porta (spec 40), e a réplica de um nó pode ficar em outra região,
com a residência das partições conferida (spec 41).

Na quinta volta (specs 42 e 43), os dados abertos da Câmara de 2024 (420 mil acontecimentos) entraram no ecossistema
e num SQLite, e um agente com Claude Sonnet 5.5 respondeu 20 perguntas com gabarito nas duas bases: SQLite 20/20,
ecossistema 10/20, com 10 vezes mais tokens. As falhas vêm da porta, e não dos dados: não há como achar uma entidade
pelo nome, a travessia não filtra nem pagina, e não há agregação
([medição](medicoes/2026-12-08-agente.md)).

Na sexta volta (specs 44 a 47), a porta ganhou o que faltava: `/buscar` (índice de palavras dos valores de texto),
travessia com `tipos`, `com`, páginas e grupos, e `/agregar` sobre a projeção colunar. Na mesma avaliação, agora com
25 perguntas (5 novas, de tempo do mundo e de cruzamento de fontes), o ecossistema fez 25/25, como o SQLite, com 3,9
chamadas por pergunta contra 2,3. Ainda custa mais achar uma votação pela descrição e atravessar a partir de muitas
entidades ([medição](medicoes/2026-12-08-agente-2.md)).

Nas specs 48 e 49, a busca passou a se restringir ao que está ligado a uma entidade (`com`), a travessia a partir de
várias origens, a filtrar por valor de dado (`onde`, `exceto`) e, agrupando, a mandar só os grupos. Na quarta rodada,
o ecossistema fez 25/25 com 2,2 chamadas por pergunta, as mesmas do SQLite, e US$ 0,54 contra US$ 0,31. O que ainda
pesa é achar uma votação pela descrição: a busca exige todas as palavras
([medição](medicoes/2026-12-08-agente-4.md)).

### Decisões da quinta e sexta voltas

1. **O leitor de avisos grava a posição na volta de 50 ms, e não a cada escrita** (spec 50).
   - Acordado por uma escrita, ele grava e sincroniza os avisos, e a posição anda só em memória.
   - Numa queda, o trecho é relido, e a caixa descarta o que já tem pela chave (acontecimento, entidade, relação).
   - O custo é reler um trecho curto ao reiniciar. A posição gravada nunca passa à frente dos avisos gravados.
   - A vizinhança, a busca e a colunar continuam gravando a posição a cada volta, porque reler um trecho nelas não é
     idempotente.
   - Aprovada pelo humano em 2026-12-08.
2. **O C2 da spec 35 mede 95 de 100 escritas abaixo de 20 ms, com mediana abaixo de 5 ms.**
   - O texto anterior pedia menos de 20 ms em cada escrita.
   - O que passa de 20 ms é a sincronização da caixa de avisos com o disco: de 21 a 93 ms nesta máquina.
   - Números confirmados pelo humano em 2026-12-08.
3. **O custo a mais do ecossistema frente ao SQLite é aceito** (2026-12-09).
   - Na quinta rodada, o ecossistema custou US$ 0,56 contra 0,33 do SQLite.
   - A diferença é o texto das ferramentas e do sistema: cerca de 6 mil tokens a mais por turno.
   - É esse texto que ensina o agente a usar `com`, `origens`, `onde` e `faltaram`; o humano o aceita pelo contexto
     mais rico.

## A ordem

| Spec | O que entrega | Fecha | Depende de |
|---|---|---|---|
| 10-indices-em-memoria | `ler_em` sem reler o disco; faixa de instantes por segmento | ARQ 12 (item 2) | 09 |
| 11-fluxo-de-mudancas | Leitores com posição durável sobre o registro de cada partição | ARQ 5 | 10 |
| 12-vizinhanca | Sentido de volta das ligações, marca de frescor, fatias por relação e período | ARQ 6, 6.1 | 11 |
| 13-consulta-com-orcamento | Travessia com orçamento que diz até onde chegou; propósito filtrado a cada salto | ARQ 7; M 10 | 12 |
| 14-compromisso-interno | Compromisso entre partições da mesma fonte | ARQ 3.5 | 11 |
| 15-acordos-entre-fontes | Cartório, passos testemunhados, conciliação | M 12 | 14 |
| 16-cotas | Entidades quentes somáveis divididas em cotas, com repasse | ARQ 3.6 | 14 |
| 17-avisos | Inscrições em significados, entrega com posição | P14 | 11 |
| 18-porta | Servidor de rede: participante, propósito, roteamento, lotes de chamadores concorrentes | ARQ 2 | 17 |
| 19-inferencia-barata | Escada de custos por identificador e estrutura; promoção | P21, P22; M 9.2–9.3; ARQ 8 | 12 |
| 20-cofre-e-esquecimento | Conteúdo pessoal cifrado por titular e finalidade; esquecimento pela linhagem | M 11; P23 | 11 |
| 21-colunar | Projeções por relação para análises | ARQ 9.1 | 11 |
| 22-camadas | Segmentos antigos descem para o armazenamento frio, com leitura transparente | ARQ 10; P17 | 10 |
| 23-replica-e-troca-de-decisor | Réplica pelo fluxo, leitura até a própria escrita, troca de decisor sem dois decisores | ARQ 11, 13; ARQ 15.3 | 18 |
| 24-medicao-final | Todas as metas da seção 12 medidas | ARQ 12 | 23 |

A ordem segue as dependências reais. O fluxo vem cedo porque é a base de todo componente assíncrono. O compromisso
interno vem antes de acordos e cotas porque os dois são casos dele. A porta vem antes da réplica porque a réplica fala
pela rede.

## Decisões tomadas sem gate

O pedido foi seguir o roteiro sem paradas. Estas decisões, que normalmente subiriam ao gate, foram tomadas assim e
podem ser revistas:

1. **O Rust passa a ser a única implementação a partir da spec 10.** O Python fica congelado como referência das specs
   01–09, e a suíte de conformidade continua rodando nele. Um cenário novo pode declarar `"implementacoes": ["rust"]`
   quando exercita algo que o Python não tem.
2. **Crates separados num workspace.** O `nucleo/` continua sem rede e com três dependências (spec 07). A porta, o cofre
   e o que mais precisar de rede ou de criptografia ficam em crates próprios.
3. **Porta em HTTP/1.1 com JSON**, o protocolo que qualquer agente já fala.
4. **Inferência semântica** (modelos de linguagem) fica com agentes externos, que escrevem pela porta como qualquer
   participante (P25). O roteiro entrega os degraus baratos da escada e a promoção.
5. **Execução como prova.** Um critério que só se prova executando (suíte, cenário, medição) e sai "não verificável"
   do veredito, que só lê o diff, fecha com a saída real registrada no veredito. Decidido duas vezes pelo humano
   (specs 07 e 09) e aplicado daqui em diante.
6. **Respostas padrão às questões em aberto da ARQUITETURA (seção 15), quando uma spec precisar delas:**
   - troca de decisor por época com arrendamento;
   - cotas ligadas por declaração no domínio, sem critério automático;
   - orçamento padrão de 500 ms, 3 saltos e 10.000 entidades.

## Segunda etapa: partições em máquinas

O pedido: pôr partições em máquinas diferentes, cada uma num container. É o passo que a ARQUITETURA (seção 14) deixou
fora da primeira etapa. A regra continua a mesma: cada spec fecha com veredito independente antes da seguinte, sem gate
humano entre elas.

Um **nó** é uma porta que decide só parte das partições. Todos os nós conhecem o mesmo mapa (que partição fica em que
nó), e qualquer nó atende qualquer participante, levando o pedido ao nó dono.

| Spec | O que entrega | Depende de |
|---|---|---|
| 25-nos-e-roteamento | Cada nó abre só as suas partições; escrita, lote, leitura e "por que" chegam ao nó dono | 24 |
| 26-pedidos-entre-nos | Encaminhador e cartório fora da thread do decisor; pedidos e compensações chegam ao dono em outro nó, sem perda quando ele cai | 25 |
| 27-containers | Imagem da porta; três nós em containers, cada um com volume próprio; cenário rodado de fora; um nó parado não para os outros | 26 |
| 28-leitores-entre-nos | Vizinhança, avisos e consulta leem o fluxo das partições dos outros nós | 27 |
| 29-replica-em-container | Réplica e troca de decisor entre containers, fechando a prova mais fraca da spec 23 | 27 |
| 30-medicao-em-nos | Vazão com um, dois e três nós; custo de uma escrita levada a outro nó | 29 |
| 31-nos-na-nuvem | Os três nós em VMs spot do GCP, medidos de dentro da VPC; tudo derrubado no fim | 30 |
| 32-conexoes-entre-nos | Conexões mantidas entre nós e endereço resolvido guardado; medição de antes e depois | 31 |
| 33-replica-entre-maquinas | Réplica em outra VM, arrendamento num balde do GCS; a VM do nó desligada no meio da rodada | 32 |

### Decisões tomadas sem gate (segunda etapa)

1. **Mapa fixo na configuração.** Cada nó recebe o mapa inteiro. Mover partição entre nós (rebalancear, ARQUITETURA 4)
   fica para depois. Feito na terceira volta (spec 38): o mapa da configuração é a versão 0, e cada mudança grava a
   seguinte no diretório do nó.
2. **Um token dos nós.** Os nós se identificam por um segredo comum. O nó de entrada confere autor (P15) e propósito
   (P18); o nó dono confia no nó de entrada e não confere de novo.
3. **A thread do decisor nunca espera a rede.** Uma chamada a outro nó sai de outra thread. Se o decisor de um nó
   esperasse o de outro enquanto este o espera, os dois parariam.
4. **O arrendamento fica num volume compartilhado** entre os containers de uma partição. Ele faz o papel do serviço de
   coordenação que máquinas reais usariam. Entre máquinas, ele fica num balde do GCS, com criação exclusiva de objeto (spec 33).
5. **Cada nó guarda a vizinhança do ecossistema inteiro** (spec 28). O sentido de volta não fica só na partição da
   entidade (ARQUITETURA 6), e a memória da vizinhança cresce com o ecossistema. Em troca, a travessia nunca salta
   entre nós.
6. **A réplica sucede um decisor e não o antecede** (spec 29). Ela só toma uma época se já existe alguma. Uma réplica
   que sobe antes do decisor espera, em vez de tomar o lugar dele.
7. **O nó que perdeu a época não volta sozinho** (spec 29). Para voltar, o operador o reconfigura como réplica da
   nova decisora.

## Terceira volta: as metas que faltam e mover partições

O pedido foi seguir a recomendação do recap: primeiro as metas da ARQUITETURA (seção 12) que ainda não batem, com a
medição de um, dois e três nós em máquinas separadas; depois mover partições entre nós (ARQUITETURA 4, decisão 1 da
segunda etapa). Várias regiões (ARQUITETURA 11) ficam para uma etapa própria, porque pedem decisões do humano. Cada spec
fecha com veredito independente antes da seguinte.

| Spec | O que entrega | Depende de |
|---|---|---|
| 34-replica-com-espera-longa | Fluxo que espera entrada nova; um puxador por partição na réplica | 33 |
| 35-leitores-acordados | Leitores da porta acordados pela escrita, e não a cada 50 ms | 34 |
| 36-inferencia-incremental | O inferidor grava só o que mudou | 35 |
| 37-vazao-em-maquinas | Vazão com um, dois e três nós em VMs separadas | 36 |
| 38-mover-particao | Mover uma partição entre nós, sem parar nenhum | 37 |

### Decisões tomadas sem gate (terceira volta)

1. **A partição congelada responde 503, e não encaminha** (spec 38). Pelo tempo de o destino copiar o resto, as
   escritas dela voltam com 503 e quem escreveu repete; a ARQUITETURA (seção 4) previa encaminhar à partição nova.
   Encaminhar durante a cópia pediria decidir em dois lugares a mesma posição.
2. **Não se move partição de nó com réplica, nem o cartório** (spec 38). O arrendamento e a réplica são por nó, e o
   cartório tem leitor próprio no nó que o decide.
3. **O nó com o mapa velho é corrigido no primeiro 421** (spec 38). O dono manda o mapa novo a todos ao mover; quem
   estava fora do ar adota a versão maior quando um pedido seu volta com 421, e repete o pedido uma vez.

## Quarta volta: as questões da ARQUITETURA respondidas

Em 2026-12-07 o humano respondeu as cinco questões em aberto da ARQUITETURA (seção 15). Três fecharam sem código: a
troca de decisor é a das specs 29 e 33, com balde multirregional entre regiões; cada fonte tem uma região de origem só;
e o orçamento padrão é o da decisão 6. Duas pedem spec:

| Spec | O que entrega | Depende de |
|---|---|---|
| 39-medir-agrupamento | A porta mede e mostra a fração das escritas decididas numa partição só (meta de 90%) | 38 |
| 40-cotas-pela-porta | Dividir, juntar e repor cotas pela porta; entidades acima de um limiar de escritas/s apontadas no `/saude` | 39 |
| 41-varias-regioes | Região do nó e residência das fontes; réplica em outra região, medida na nuvem | 40 |

### Decisões tomadas sem gate (quarta volta)

1. **A fração do agrupamento conta desde que o nó subiu** (spec 39). Não há janela: quem quer a fração recente subtrai
   duas leituras. Pedido a outra fonte, ou de partição que não se sabe, conta como outra partição.
2. **As cotas de uma entidade ficam num nó só** (spec 40). A escrita numa entidade dividida usa `cotas::escrever` do
   núcleo, que confere a chave em cada cota antes de tentar; com as cotas em nós diferentes, essa conferência pediria
   uma ida a cada nó. Com uma cota em outro nó, `POST /cotas` responde 409.
3. **Dividida não é estado gravado** (spec 40). Uma entidade está dividida quando outra cota dela tem saldo diferente
   de zero; depois de juntar, ela volta sozinha à escrita comum.
4. **O sinal das quentes usa janelas de 1 s e limiar de 500 escritas/s por omissão** (spec 40). O limiar vem da
   configuração (`limiar_de_cotas`).
5. **A residência confere só as partições** (spec 41). O cofre e as camadas frias ficam para quando forem servidos
   pela porta.
6. **A segunda região da rodada é `us-east1`** (spec 41). Com as duas regiões nos EUA, o balde `US` sobrevive à perda
   de qualquer uma delas, como pede a resposta da questão 3 (ARQUITETURA 15).
7. **Um passo lido depois do desfazimento, mas anterior a ele, não diverge** (pendências, depois da spec 41). Entre
   nós, o pedido de outra máquina pode chegar ao cartório depois da expiração da reserva, tendo sido aceito antes dela.
   Pela ordem dos instantes ele já estava feito quando o acordo se desfez: o acordo continua `desfeito`, e a
   compensação sai de novo com ele (as chaves de idempotência evitam segundo efeito). `divergente` fica para o passo
   aceito depois do desfazimento (spec 15, C6). Os testes de arrendamento passaram a usar 2 s em vez de 600 ms, e os
   endereços dos testes entre nós saem de uma faixa fora das portas efêmeras: sob carga, os prazos curtos depunham o
   decisor e uma porta efêmera solta podia ser tomada antes de o nó subir.

### Decisões tomadas sem gate (titulares opacos, specs 53–55)

1. **O identificador de uma pessoa é aleatório, e não derivado da chave natural** (spec 53). O cofre guarda só a
   impressão HMAC-SHA256 da chave, com um segredo dele. Esquecido o titular por inteiro, a mesma chave recebe outra
   entidade, e a antiga deixa de ser aceita em escritas novas.
2. **Esquecimento parcial mantém o identificador** (spec 53, C13). Enquanto restar uma finalidade (uma obrigação
   legal, por exemplo), a chave natural continua ligada à mesma entidade.
3. **Titulares só em porta única** (spec 53, C14). Com `nos` ou `replica_de`, a porta cujo domínio declara titulares
   não sobe: o índice de titulares é de um disco só.
4. **Não existe leitura sem rastro** (spec 54). Se o `conteudo_lido` não for aceito, `GET /cofre` falha e não entrega
   o texto. Leituras recusadas (403) não são registradas.
5. **Na Câmara, o fornecedor pessoa física é identificado pelo CPF, e o sem documento pelo nome** (spec 55). O nome vai
   ao cofre com a finalidade `prestacao_de_contas`, que só a carga tem; o agente pesquisador vê o fornecedor e as
   despesas, mas não o nome da pessoa. O ecossistema da Câmara foi apagado e recarregado.

## Decisões tomadas sem gate (espécies e visualizador, specs 56–57)

1. **Espécie é o identificador sem o último segmento** (spec 56). `fornecedor:pf:<hex>` é da espécie `fornecedor:pf`.
   A contagem vem da vizinhança em memória e só conta as entidades ligadas por acontecimentos que o propósito alcança.
2. **O rótulo de uma espécie é uma relação do domínio, lida como valor vigente** (spec 56). Sem valor, ou com a partição
   em outro nó, o rótulo vem nulo; a lista não pede a outro nó só para dar nome.
3. **`partido` e `bancada` ficam sem rótulo na Câmara** (spec 56). Nenhum efeito cai nesses papéis, e o identificador
   já é a sigla.
4. **`GET /ver` não pede token** (spec 57). A página não traz dado nenhum: tudo o que ela mostra vem de rotas que
   pedem token e propósito. Ela é servida com uma política de conteúdo que não deixa carregar nada de fora nem falar
   com outra origem.
5. **Rótulo que é referência ao cofre não vira nome na lista** (spec 57). A lista mostra o identificador próprio com
   "protegido"; ler o conteúdo pela página fica fora de escopo.
6. **A prova do navegador é um roteiro no repositório, rodado à mão** (spec 57). `porta/tests/navegador/provar57.mjs`
   precisa do Edge e de uma porta no ar, então não entra no `cargo test`.

## Decisões tomadas sem gate (achar pelo sentido, specs 58–59)

1. **Todo valor de texto não pessoal ganha vetor, e um vetor por texto** (spec 58). Não há marca nova no domínio. O
   mesmo texto em várias entidades (emendas com a ementa do projeto) é vetorizado uma vez. Texto em branco não ganha
   vetor e tira o valor antigo da relação.
2. **O modelo fica fora da porta, num servidor local** (spec 58). `vetores/servir.py` roda o `BAAI/bge-m3` na CPU,
   lido do cache do Hugging Face com a rede desligada. A porta só conhece o endereço (`"vetores"` no `no.json`), e o
   núcleo só conhece `preparar` e `concluir`: não fala com a rede nem ganha dependência.
3. **A thread dos vetores atende consultas entre um pedaço de 32 textos e outro** (spec 58). A primeira versão só
   atendia entre voltas, e o `/saude` chegou a esperar 21 s com o índice atrasado; com pedaços, ficou entre 0,3 s e
   1,5 s.
4. **O C15 da spec 58 ficou não atendido, e o critério não foi mudado** (spec 58). Com "reforma tributária", nenhuma
   ementa do IBS aparece entre as 50 primeiras; as paráfrases acham o alvo no topo. Juntar a busca por palavras com a
   por sentido na mesma ordenação, ou mudar de modelo, é decisão do humano.
5. **O alvo de uma pergunta por sentido é o único do seu tipo com aquela ementa** (spec 59). Quatro perguntas da
   primeira rodada não identificavam uma emenda só e foram trocadas; as outras nove não mudaram.
6. **A base `rag` usa o manual do agente e documentos por entidade** (spec 59). Cada documento traz a ficha (`/ler` de
   cada relação), o valor que casou e até 20 acontecimentos ligados, cortado em 3.000 caracteres.

## Sétima etapa: memória para agentes (specs 60–67)

O ecossistema vira a base de uma memória de longo prazo para o Claude Code: um binário `memoria`, compilado na própria
máquina, com servidor local sob demanda, ferramentas MCP, captura pelos hooks, briefing e handoffs, esquecimento,
busca pelo sentido dentro do binário e consolidação por um executor de linha de comando.

Decisões do humano (2026-12-13): o cliente é o Claude Code; a máquina de uso é um MacBook, onde o projeto é
recompilado; a memória fica só nessa máquina, sem sincronizar; a primeira versão não usa modelo de linguagem, e a
consolidação chama o `claude` ou o `codex` já instalados.

| Spec | O que entrega | Depende de |
|---|---|---|
| 60-memoria-servidor-local | Binário `memoria`, domínio, servidor único por diretório, sob demanda e com fim por ociosidade | 56 |
| 61-memoria-ferramentas-mcp | `memoria mcp` em stdio: buscar, ler, escrever, recentes, por-que | 60 |
| 62-memoria-captura | `memoria hook`: sessões e observações pelos hooks, saneador, fila, instalação | 61 |
| 63-memoria-briefing-e-handoff | Briefing no `SessionStart`, handoffs aceitos uma vez só pelo núcleo | 62 |
| 64-memoria-esquecimento | Acessos, arquivamento, vencimento, esquecimento de sessão pelo cofre | 63 |
| 65-memoria-sentido-no-binario | Embeddings dentro do binário (candle), busca palavra + sentido por RRF | 64 |
| 66-memoria-consolidar | Páginas duráveis escritas por `claude -p` ou `codex exec`, sem chave de API | 63 |
| 67-memoria-avaliacao | Perguntas com gabarito ao Claude Code com e sem a memória | 65, 66 |
| 69-memoria-saneador-ampliado | Saneador com URI, JSON, YAML, Authorization, mais tokens, cartão, CPF e CNPJ; contagem na escrita | 62, 68 |
| 70-memoria-consolidar-a-cada-n | Consolidação em segundo plano a cada N observações novas, incremental e com uma por sessão | 66 |
| 71-memoria-esperar-a-vizinhanca | Consolidação e fechamento de sessões interrompidas esperam o leitor de vizinhança antes da travessia | 70 |

### Leitura do lote 60–67 (tensões com implementação que atende os dois lados)

1. **61 C3 contra 63, 64 e 65.** A 61 lista cinco ferramentas, e as specs seguintes acrescentam outras
   (`memoria_handoff_*`, `memoria_restaurar`, `memoria_semelhantes`). Resolução: `tools/list` contém as cinco da 61;
   as ferramentas das specs seguintes se somam a elas, e nenhuma é retirada.
2. **60 C13 contra 65 C1.** A configuração gerada não declara `vetores`, e a 65 vetoriza dentro do processo.
   Resolução: o vetorizador dentro do processo é entregue à porta pelo código do binário `memoria`, e não pela chave
   `vetores` da configuração. A configuração gerada continua sem `vetores`, `nos`, `replica_de` e `arrendamento`.
3. **62 C11 contra 64 C11.** O resumo da sessão (62) traz o primeiro e o último prompt, cortados, e as anotações em
   `<dir>/sessoes/<id>/` os guardam em claro; depois de esquecer a sessão (64), nenhum texto de observação pode ficar
   em claro em arquivo do diretório. Resolução: esquecer a sessão apaga `<dir>/sessoes/<id>/`, e os trechos de prompt
   da página `sessoes/<id>` ficam no cofre, com a sessão como titular; o corpo da página no registro guarda só as
   contagens e os arquivos editados, e a leitura junta os trechos decifrados enquanto a sessão não foi esquecida.
