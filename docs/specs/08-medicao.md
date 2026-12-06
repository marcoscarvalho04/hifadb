# 08-medicao

## Intenção
As metas de desenho da ARQUITETURA (seção 12) deixam de ser hipótese: o núcleo em Rust tem números medidos de vazão de escrita, latência de leitura e tempo de recuperação, gravados no repositório com a máquina em que foram obtidos.

## Depende de
04-fotografia-e-segmentos

## Critérios
- [ ] **C1** `[performance]` — `cargo run --release --example medir` em `nucleo/` termina sem erro e grava `docs/medicoes/<AAAA-MM-DD>.md`.
- [ ] **C2** `[performance]` — O relatório tem uma tabela de vazão de escrita sincronizada com 1, 2, 4 e 8 partições, cada uma na sua thread, com escritas por segundo no total e por partição.
- [ ] **C3** `[performance]` — O relatório tem uma tabela de latência de `ler` (mediana e p99) sobre registros de 10 mil, 100 mil e 1 milhão de entradas.
- [ ] **C4** `[performance]` — O relatório tem uma tabela de latência de `ler_em` num instante anterior ao último segmento fechado (mediana e p99), para os mesmos tamanhos.
- [ ] **C5** `[performance]` — O relatório tem uma tabela de tempo de abertura da partição, sem e com fotografia, para os mesmos tamanhos, com o número de entradas aplicadas em cada caso.
- [ ] **C6** `[performance]` — Na abertura com fotografia, o número de entradas aplicadas é 0 em todos os tamanhos.
- [ ] **C7** `[performance]` — O relatório registra o sistema operacional, o número de núcleos, o perfil de compilação e o limite de entradas por segmento.
- [ ] **C8** `[performance]` — O relatório declara o que não foi medido e por quê.

## Contrato técnico
- Programa em `nucleo/examples/medir.rs`; sem dependências novas.
- Vazão: cada thread abre a própria partição, num diretório próprio, e escreve durante um tempo fixo; toda escrita é sincronizada com o disco, como em produção.
- Registros grandes são montados escrevendo os arquivos de segmento direto no formato de `docs/formato-do-registro.md`, sem passar pela escrita sincronizada; o núcleo os abre como abriria qualquer registro.
- Leituras sorteiam entidades com gerador determinístico, para a medição ser repetível.
- `ARQUITETURA.md`, seção 12, passa a apontar para o relatório e a comparar meta e medido.

## Fora de escopo
- Travessia em profundidade: a vizinhança só existe na implementação de referência em Python, e medir ali mede o Python.
- Agrupar escritas num único sync (*group commit*): é a resposta provável ao que esta medição mostrar, e vira demanda própria.
- Várias máquinas e replicação: não existem ainda.

## Plano
1. `nucleo/examples/medir.rs`: montagem de registros, as quatro medições, relatório em markdown (C1–C8).
2. Rodar e versionar `docs/medicoes/<data>.md`.
3. `ARQUITETURA.md`, seção 12: coluna "medido".

## Perguntas em aberto
