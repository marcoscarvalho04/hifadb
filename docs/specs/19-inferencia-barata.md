# 19-inferencia-barata

## Intenção
O ecossistema descobre sozinho que duas identidades são a mesma pela parte barata da escada: primeiro identificador exato, depois estrutura normalizada. Compara só candidatos que compartilham a chave, e só a partir do que mudou. O resultado é um entendimento com certeza e evidência, escrito como acontecimento de um agente pelo caminho normal. Ele só vira estado por promoção, que tem autor e pode ser compensada (MANIFESTO P21, P22, P25; MODELO 3, 8, 9.2, 9.3, 10.3; ARQUITETURA 8; ROTEIRO, decisão 4).

## Depende de
12-vizinhanca

## Critérios
- [ ] **C1** `[dominio]` — O domínio declara `"inferencia"` com chaves de identidade. Uma chave que cita relação desconhecida falha ao carregar.
- [ ] **C2** `[dominio]` — Duas entidades com o mesmo valor numa chave de degrau `identificador` geram, quando o leitor `inferencia` processa, um acontecimento `entendimento` na fonte `inferencia`, com autor `agente:inferencia` e as duas entidades como papéis `a` e `b`.
- [ ] **C3** `[dominio]` — O entendimento traz `relacao` `mesma_que`, a `certeza` da chave em milésimos, o `degrau`, e como `evidencia` os ids dos acontecimentos que deram os valores comparados.
- [ ] **C4** `[dominio]` — Um entendimento não muda nenhum estado das entidades comparadas.
- [ ] **C5** `[dominio]` — Uma chave de degrau `estrutura` compara valores normalizados (minúsculas, só letras e dígitos), de modo que `01310-100` e `01310100` casam.
- [ ] **C6** `[dominio]` — Um par que casa numa chave de `identificador` e numa de `estrutura` gera um entendimento só, do degrau `identificador`.
- [ ] **C7** `[performance]` — Com 1.000 entidades de valores distintos já processadas, processar uma entidade nova faz no máximo tantas comparações quantas entidades compartilham o valor dela, contadas por `comparacoes()`.
- [ ] **C8** `[persistencia]` — Reprocessar o mesmo trecho do fluxo não duplica entendimentos.
- [ ] **C9** `[seguranca]` — Um entendimento cuja evidência tem sensibilidade `saude` tem sensibilidade `saude`, e uma travessia com propósito que não alcança `saude` não o atravessa.
- [ ] **C10** `[dominio]` — Quando o valor que sustentou um entendimento muda e o par não casa mais, `situacao_do_entendimento` passa a `a_reavaliar`.
- [ ] **C11** `[dominio]` — Uma `promocao` escrita por uma autoridade declarada deixa o entendimento `promovido`, e `mesma_que(a)` passa a conter `b`.
- [ ] **C12** `[seguranca]` — Uma `promocao` escrita por autor que não é autoridade declarada é recusada.
- [ ] **C13** `[dominio]` — Com `promover_a_partir_de` declarado, um entendimento de certeza igual ou maior é promovido pelo próprio agente, com uma `promocao` dele.
- [ ] **C14** `[dominio]` — Uma `compensacao_de_promocao` separa o grupo: `mesma_que(a)` deixa de conter `b`, e os acontecimentos anteriores continuam no registro.
- [ ] **C15** `[persistencia]` — Depois de reabrir, uma entidade nova que casa com uma antiga gera entendimento, e o leitor não relê o registro desde o início.

## Contrato técnico
- Declaração: `"inferencia": {"chaves": [{"nome", "degrau": "identificador"|"estrutura", "certeza": milésimos, "componentes": [[relações equivalentes], ...]}], "autoridades": [autores], "promover_a_partir_de"?: milésimos}`. Uma entidade tem valor para a chave quando cada componente tem valor numa das suas relações.
- Ao carregar, o domínio ganha: a relação `situacao_do_entendimento` (texto, dona `inferencia`) e os tipos `entendimento`, `reavaliacao`, `promocao` e `compensacao_de_promocao`, todos ancorados na entidade `entendimento:<a>|<b>`, com `a < b`. Para cada sensibilidade diferente de `comum` declarada nos tipos, o domínio ganha também `entendimento_<sensibilidade>`. Se a evidência tem mais de uma sensibilidade diferente de `comum`, o par não é inferido.
- `nucleo/src/inferencia.rs`, leitor `inferencia`. Os valores das chaves vêm de `Entrada::efeitos`, e o índice de candidatos vai de (chave, valor) para entidades. O estado é gravado por troca atômica em `<diretório>/inferencia/estado.json` antes de confirmar a posição.
- Chaves de idempotência: `<par>/<geração>` para o entendimento e `<par>/reavaliacao/<geração>` para a reavaliação. Um par reavaliado que volta a casar ganha nova geração.

## Fora de escopo
- O degrau semântico (modelos de linguagem): fica com agentes externos, que escrevem entendimentos pela porta (ROTEIRO, decisão 4).
- Fila por valor (entidades muito usadas primeiro): numa máquina só, o leitor processa na ordem do fluxo.
- Relações inferidas além de `mesma_que`.

## Plano
1. `nucleo/src/dominio.rs`: declaração, validação, relação e tipos acrescentados (C1, C9, C12).
2. `nucleo/src/inferencia.rs`: índice, escada, entendimentos, reavaliação, promoção automática, grupos, estado gravado (C2–C8, C10–C15).
3. `nucleo/tests/inferencia.rs`, com bancos e escolas como fontes.

## Perguntas em aberto
