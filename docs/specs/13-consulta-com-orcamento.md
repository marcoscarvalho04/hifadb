# 13-consulta-com-orcamento

## Intenção
Um agente navega em Rust pelas ligações a partir de uma entidade, sempre com orçamento de tempo, saltos e entidades, e com o propósito filtrado a cada salto; quando o orçamento acaba, a resposta diz até onde chegou em vez de falhar (ARQUITETURA 7; MODELO 10.2, 10.3; MANIFESTO P16, P18).

## Depende de
12-vizinhanca

## Critérios
- [ ] **C1** `[dominio]` — Uma travessia de 1 salto a partir de `pessoa:Maria` não devolve entidades a 2 saltos.
- [ ] **C2** `[dominio]` — Uma travessia de 2 saltos devolve as entidades a 2 saltos, cada uma com o número do salto em que foi alcançada.
- [ ] **C3** `[dominio]` — Uma travessia que esgota o orçamento de entidades volta marcada como interrompida, com motivo `entidades` e o último salto completo.
- [ ] **C4** `[performance]` — Uma travessia com orçamento de tempo zero volta marcada como interrompida, com motivo `tempo`.
- [ ] **C5** `[seguranca]` — Uma ligação cuja sensibilidade o propósito não alcança não aparece na travessia.
- [ ] **C6** `[seguranca]` — Uma entidade alcançável só por uma ligação fora do propósito não aparece na travessia.
- [ ] **C7** `[seguranca]` — Com um propósito não declarado no domínio, a travessia devolve só a origem.
- [ ] **C8** `[dominio]` — O domínio declara os propósitos em `"propositos": {nome: [sensibilidades]}`; uma declaração que não é lista de textos falha ao carregar.
- [ ] **C9** `[dominio]` — `Orcamento::default()` é 500 ms, 3 saltos e 10.000 entidades.
- [ ] **C10** `[dominio]` — O resultado traz a marca de frescor da vizinhança usada.
- [ ] **C11** `[dominio]` — Com `detalhe` pedido, o resultado traz as entradas dos acontecimentos atravessados; sem ele, não traz.
- [ ] **C12** `[dominio]` — Uma travessia restrita a um período só atravessa ligações com instante dentro dele.
- [ ] **C13** `[dominio]` — O resultado lista no máximo `Orcamento::acontecimentos` acontecimentos atravessados, e marca quando cortou a lista.

## Contrato técnico
- `nucleo/src/consulta.rs`: `Orcamento`, `Travessia` (origem, propósito, orçamento, período, detalhe), `Resultado`.
- Um salto vai de uma entidade a outra através de um acontecimento: o sentido de volta vem da vizinhança e o de ida, da própria entrada na partição dona (`Ecossistema::entrada(id)`).
- Busca em largura; o propósito é testado antes de atravessar cada ligação, nunca depois.
- Escada de leitura (ARQ 7): resumos e entendimentos entram quando existirem (spec 19); aqui, vizinhança e, se pedido, detalhe bruto.

## Fora de escopo
- Resposta em linguagem natural: a consulta devolve estrutura, e resumir é do agente.
- Travessia em paralelo entre partições: numa máquina só, a busca é sequencial; o paralelismo vem com a distribuição.

## Plano
1. `nucleo/src/dominio.rs`: `propositos` (C8).
2. `nucleo/src/ecossistema.rs`: `entrada(id)`.
3. `nucleo/src/consulta.rs`: travessia (C1–C7, C9–C13).
4. `nucleo/tests/consulta.rs`.

## Perguntas em aberto
