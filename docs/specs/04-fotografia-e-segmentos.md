# 04-fotografia-e-segmentos

## Intenção
Uma partição reinicia num tempo que depende das entidades ativas e do registro escrito desde a última fotografia, e não da idade do sistema; o histórico deixa a memória sem deixar de ser consultável (ARQUITETURA 4.1, 4.2, 10; MANIFESTO P1, P17).

## Depende de
07-nucleo-em-rust

## Critérios
- [ ] **C1** `[persistencia]` — Depois de uma fotografia na posição N e de mais escritas, uma partição reiniciada devolve em `ler` os mesmos valores que devolvia antes do reinício.
- [ ] **C2** `[performance]` — Ao reiniciar com fotografia na posição N, a partição aplica exatamente as entradas do registro posteriores a N (o contador de entradas aplicadas na recuperação é total − N).
- [ ] **C3** `[persistencia]` — Sem fotografia no disco, a partição reiniciada devolve em `ler` os mesmos valores que a original.
- [ ] **C4** `[persistencia]` — Com o arquivo da fotografia truncado, a partição reiniciada a descarta e devolve em `ler` os mesmos valores que a original.
- [ ] **C5** `[persistencia]` — Se a gravação de uma fotografia é interrompida antes de completar, a partição reiniciada recupera a partir da fotografia anterior, com o contador de C2 igual a total − posição da anterior.
- [ ] **C6** `[dominio]` — Uma reserva feita antes da fotografia, cujo prazo vence depois do reinício, gera a `expiracao` ao chamar `processar_prazos()` na partição reiniciada.
- [ ] **C7** `[dominio]` — Repetir, depois do reinício, uma escrita cuja chave de idempotência ainda está na janela devolve a decisão original, sem nova entrada no registro.
- [ ] **C8** `[performance]` — Uma chave de idempotência cujo acontecimento é mais antigo que a janela de validade da fonte, contada a partir do último instante do registro da partição, não está presente na fotografia.
- [ ] **C9** `[performance]` — Depois de 1000 alterações em `cartao:4411 / limite_disponivel`, a fotografia contém um único valor para esse par.
- [ ] **C10** `[performance]` — Depois do reinício, o estado em memória da partição guarda só o valor vigente de cada (entidade, relação), sem histórico.
- [ ] **C11** `[dominio]` — Depois do reinício, `ler_em(cartao:4411, limite_disponivel, t)` com t anterior à fotografia devolve o valor vigente em t.
- [ ] **C12** `[persistencia]` — Ao atingir o limite declarado de entradas, o registro passa a escrever num segmento novo, e o conteúdo do segmento fechado não muda com escritas posteriores.
- [ ] **C13** `[performance]` — `por_que` de um valor produzido num segmento fechado lê exatamente um segmento (contador de segmentos lidos = 1).
- [ ] **C14** `[dominio]` — O fluxo da partição, pedido a partir de uma posição que está num segmento fechado, entrega todas as entradas posteriores a ela, em ordem, atravessando segmentos fechados e o aberto.
- [ ] **C15** `[dominio]` — Uma fotografia gravada antes de um tipo de acontecimento mudar de versão continua válida: a partição reiniciada com o tipo novo devolve em `ler` os mesmos valores.

## Contrato técnico
- O registro continua sendo a verdade: nenhuma informação existe só na fotografia.
- A fotografia é gravada num arquivo temporário e só passa a valer por troca atômica de nome.
- A fotografia guarda: posição N, estado vigente, prazos pendentes, chaves de idempotência dentro da janela. Não guarda histórico nem registro.
- A recuperação aplica efeitos gravados; nunca chama `decidir`.
- A janela de idempotência é declarada por fonte no domínio (`"fontes": {"<fonte>": {"janela_de_idempotencia": <ms>}}`); sem declaração, as chaves não expiram. Fotografar não lê o relógio: a idade é medida a partir do último instante do registro.
- O limite de entradas por segmento é parâmetro do ecossistema.
- Os contadores de C2 e C13 e o retrato da memória de C10 são expostos pela partição para observação, sem efeito no comportamento.
- Layout: o segmento aberto continua em `<fonte>/p<i>.jsonl`; os fechados ficam em `<fonte>/p<i>/<primeira posição>.jsonl`, com o índice ao lado; a fotografia, em `<fonte>/p<i>.fotografia.json`. A implementação de referência lê segmentos fechados na recuperação.
- Os cenários de conformidade rodam também com segmentos de 2 entradas e fotografia antes de cada `reiniciar`, e precisam passar do mesmo jeito.

## Fora de escopo
- Réplicas e troca de decisor: pedem rede e consenso, demanda própria.
- Descer segmentos para armazenamento frio: a fronteira (segmento fechado e imutável) fica pronta aqui; o meio de armazenamento vem depois.
- Fotografia automática por tempo ou volume: aqui ela é pedida explicitamente, para que os testes controlem o momento.
- Medição de vazão e latência: é a demanda de medição, que usa esta como insumo.
- Fotografia e segmentos na implementação de referência: ela só precisa ler segmentos fechados; o Python não é o motor.

## Plano
1. `nucleo/src/segmentos.rs` (novo): segmento aberto, segmentos fechados imutáveis com índice por posição e por (entidade, relação); leitura por posição e fluxo a partir de uma posição (C12–C14).
2. `nucleo/src/particao.rs`: estado só com o vigente; histórico, ligações e `por_que` lidos dos segmentos (C10, C11, C13).
3. `nucleo/src/fotografia.rs` (novo): gravação atômica, recuperação a partir de N, descarte de fotografia inválida, contadores (C1–C5, C15).
4. `nucleo/src/dominio.rs`, `particao.rs`: prazos e chaves com janela na fotografia (C6–C9).
5. `src/ecossistema/particao.py`: recuperação lê segmentos fechados; `docs/formato-do-registro.md` e `conformidade/LEIAME.md` com o layout.
6. `nucleo/tests/fotografia.rs`, `nucleo/tests/segmentos.rs`; variante dos cenários com segmentos pequenos e fotografia em `nucleo/tests/conformidade.rs`.

## Perguntas em aberto
