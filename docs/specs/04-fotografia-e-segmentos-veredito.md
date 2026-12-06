# Veredito — 04-fotografia-e-segmentos

Base: a spec e o diff `6a3a5e2..def30a9`, lidos. Os testes não foram executados: o veredito sai da leitura do código e dos testes do diff.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — atendido
- **C14** — atendido
- **C15** — atendido

## Por quê

**C1** — `Particao::abrir` lê a fotografia válida (`Fotografia::ler`) e `restaurar` repõe o estado vigente, as chaves, os prazos e `ultimo_instante`. Depois, `segmentos.desde(posicao)` aplica o resto do registro pelo mesmo `aplicar`. O teste `c1_reiniciada_com_fotografia_le_os_mesmos_valores` escreve depois da fotografia e compara as leituras de antes e de depois do reinício.

**C2** — `aplicadas_na_recuperacao` sobe uma vez para cada entrada de `segmentos.desde(posicao)`, e `posicao` é a da fotografia, que foi gravada com `segmentos.total()`. O teste `c2_…` confere que o contador dá `3 - 2`.

**C3** — Sem arquivo de fotografia, `Fotografia::ler` devolve `None`, a posição fica 0 e o registro inteiro é aplicado, atravessando os segmentos fechados (limite 2 no teste). O teste `c3_…` compara as leituras e confere `aplicadas_na_recuperacao == 5`.

**C4** — Um JSON truncado não passa no `serde_json::from_str`, então `Fotografia::ler` devolve `None` e a partição relê o registro inteiro. O teste `c4_…` trunca o arquivo pela metade e confere as leituras e o contador 3.

**C5** — A fotografia é gravada em `p0.fotografia.tmp`, sincronizada e depois renomeada (`gravar_atomicamente`). Se a gravação para no meio, o arquivo que vale continua sendo o anterior. O teste `c5_…` deixa um temporário incompleto e confere o contador `4 - 2`. Ressalva: o teste simula a queda deixando um `.tmp` incompleto no disco. Ele não interrompe a gravação de verdade.

**C6** — Os prazos pendentes (`PrazoPendente`) e `proximo_prazo` vão para a fotografia e voltam no `restaurar`. O teste `c6_…` reinicia com `aplicadas_na_recuperacao == 0`, o que prova que o prazo veio da fotografia e não de uma releitura do registro. Depois chama `processar_prazos()` e confere que a última entrada é `expiracao`.

**C7** — As chaves aceitas são gravadas como `ChaveAceita` e voltam como `Lembrada` com a `Decisao::Aceita` original. `escrever` devolve a decisão lembrada antes de decidir. O teste `c7_…` confere que a decisão repetida é igual à original e que o total continua 2. Observação: recusas com chave ficam só em memória (`instante: None`) e não vão para a fotografia. Isso já era assim antes, pois recusas nunca chegaram ao registro.

**C8** — `fotografar` descarta as chaves com `instante < ultimo_instante - janela`. `ultimo_instante` sai das entradas aplicadas, não do relógio. A janela é lida de `dominio.fontes[fonte].janela_de_idempotencia`, e sem declaração não há filtro. O teste `c8_…` confere que `velha/reserva` não está e que `nova/reserva` está. Observação: o mesmo `retain` apaga as chaves vencidas também da memória. Daí em diante, a partição já não reconhece uma chave vencida, mesmo sem reiniciar.

**C9** — `estado` é um `HashMap<(entidade, relação), Vigente>`, e `fotografar` grava um `ValorVigente` por par. O teste `c9_…` faz 1000 emissões e conta 1 ocorrência do par na fotografia.

**C10** — O `estado` agora guarda só `Vigente`, um valor por par. O `Historico` e as `ligacoes` saíram da memória e passaram a ser lidos dos segmentos. `memoria()` mostra o retrato, e o teste `c10_…` confere `pares == 1` depois de 1000 alterações e do reinício. Ressalva: a partição também guarda em memória as entradas do segmento aberto (`Segmentos::aberto`), até `limite_de_segmento`, que por padrão é 100 000. Isso é histórico recente, limitado pelo tamanho do segmento. A asserção do teste `entradas_do_segmento_aberto <= 100` sempre passa: 1000 é múltiplo de 100, então o segmento aberto fica vazio.

**C11** — `ler_em` devolve o vigente se ele já valia em `t`. Senão, procura em `segmentos.valor_em`: primeiro no aberto, do mais novo ao mais velho, depois no índice de cada fechado, com `partition_point` pelo instante. O teste `c11_…` usa segmentos de 3, reinicia com fotografia e confere os valores em t=1, 2 e 3, todos de um segmento fechado, e `None` em t=0.

**C12** — `acrescentar` chama `fechar` quando o segmento aberto chega ao limite. `fechar` grava o índice, renomeia o aberto para `p0/<posição com 20 dígitos>.jsonl` e abre um aberto novo. Nada volta a escrever no fechado. O teste `c12_…` confere que os bytes do fechado não mudam depois de mais duas escritas e que o aberto tem 2 linhas.

**C13** — `por_que` → `entrada(posição)`. Num fechado, `entrada` lê o deslocamento no índice e lê só aquela linha do segmento, somando 1 ao contador. O índice não conta como segmento lido. O teste `c13_…` monta três segmentos fechados e confere que a origem é `banco/p0/3` e que o contador subiu exatamente 1.

**C14** — `Segmentos::desde` percorre os fechados com `ultima() > posicao`, pula o prefixo do primeiro e acrescenta o aberto. `Particao::desde` expõe esse método. O teste `c14_…` (segmentos de 2, 7 entradas, pedido a partir da posição 3, que está num fechado) confere as posições 4, 5 e 6, que estão em fechados, e a 7, que está no aberto, nessa ordem.

**C15** — A validade da fotografia depende só de fonte, índice e `posicao <= total`, e não da versão dos tipos. A recuperação aplica os efeitos gravados sem chamar `decidir`. O teste `c15_…` reinicia com `reserva` na versão 2 e confere as leituras e `aplicadas_na_recuperacao == 1`, o que prova que a fotografia foi usada.
