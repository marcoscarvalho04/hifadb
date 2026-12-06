# 03-fluxo-e-profundidade

## Intenção
Um agente consegue perguntar por que um estado mudou e navegar pelas ligações, com orçamento e filtro de propósito, alimentado por leitores do registro que nunca atrasam a escrita (MANIFESTO P11, P14, P16, P18, P20, P26; ARQUITETURA 5–7).

## Depende de
01-nucleo-de-particao

## Critérios
- [ ] **C1** `[dominio]` — Um leitor do fluxo de uma partição recebe os acontecimentos na mesma ordem do registro.
- [ ] **C2** `[dominio]` — Um leitor guarda sua posição, e ao retomar recebe só os acontecimentos posteriores a ela.
- [ ] **C3** `[dominio]` — Depois de o leitor de vizinhança processar a compra, `ligações_de(pessoa:Maria)` contém a compra (sentido de volta).
- [ ] **C4** `[dominio]` — Antes de o leitor de vizinhança processar, uma escrita já está aceita e legível na superfície.
- [ ] **C5** `[dominio]` — A marca de frescor da vizinhança informa a posição e o instante do último acontecimento processado.
- [ ] **C6** `[dominio]` — Um participante inscrito em mudanças de `limite_disponível` recebe um aviso com o novo valor quando ele muda.
- [ ] **C7** `[dominio]` — `por_que(cartão:4411, limite_disponível)` devolve o acontecimento que produziu o valor vigente.
- [ ] **C8** `[dominio]` — Uma travessia com orçamento de 1 salto a partir de `pessoa:Maria` não devolve entidades a 2 saltos.
- [ ] **C9** `[dominio]` — Uma travessia que esgota o orçamento de entidades indica que foi interrompida e até onde chegou.
- [ ] **C10** `[seguranca]` — Uma ligação de relação com sensibilidade fora do propósito da consulta não aparece na travessia.
- [ ] **C11** `[seguranca]` — Uma entidade alcançável só por uma ligação fora do propósito também não aparece na travessia.

## Contrato técnico
- O fluxo é a leitura do registro da partição; os leitores não chamam a escrita.
- Processamento dos leitores é explícito (`processar_pendentes`) no protótipo, para que os testes controlem o atraso.

## Fora de escopo
- Inferência estrutural e semântica: depois de a navegação declarada estar provada.
- Respostas em linguagem natural: a consulta devolve estrutura; resumir é tarefa do agente.

## Plano
1. `src/ecossistema/fluxo.py`: leitores com posição sobre o registro (C1, C2).
2. `src/ecossistema/vizinhanca.py`: sentido de volta, marca de frescor (C3–C5).
3. `src/ecossistema/avisos.py`: inscrições por relação (C6).
4. `src/ecossistema/consulta.py`: `por_que`, travessia com orçamento e propósito (C7–C11).
5. `tests/test_fluxo.py`, `tests/test_consulta.py`.

## Perguntas em aberto
