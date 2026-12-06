# 05-valores-compostos

## Intenção
Uma relação de estado guarda, além de quantias com unidade, texto, instante, sim/não, referência a outra entidade e registro com campos, com o formato gravado no registro fixado antes de o núcleo ser reescrito (MODELO 9.4 "Valores têm tipo e unidade", 15 item 4; ARQUITETURA 4).

## Depende de
01-nucleo-de-particao
02-compromisso-e-acordo

## Critérios
- [ ] **C1** `[dominio]` — Uma escrita que atribui um texto a uma relação do tipo `texto` é aceita, e `ler` devolve o mesmo texto.
- [ ] **C2** `[dominio]` — Uma escrita que atribui uma quantia a uma relação do tipo `texto` é recusada com a regra `tipo`, e os detalhes nomeiam o tipo esperado e o recebido.
- [ ] **C3** `[dominio]` — Depois de uma compra, `ler(pedido:<acordo>, pedido_vigente)` devolve sim; depois do cancelamento, devolve não.
- [ ] **C4** `[dominio]` — Uma escrita que atribui um instante a uma relação do tipo `instante` é aceita, e `ler` devolve o mesmo instante.
- [ ] **C5** `[dominio]` — Uma referência a `pessoa:Joao` atribuída a uma relação do tipo `referencia(endereco)` é recusada com a regra `tipo`.
- [ ] **C6** `[dominio]` — Uma referência em `dados` aparece em `ligacoes_de(<acontecimento>)` com o nome do campo como papel.
- [ ] **C7** `[dominio]` — Um endereço com rua, número e cidade atribuído a uma relação do tipo `registro` com esses campos é aceito, e `ler` devolve os três campos.
- [ ] **C8** `[dominio]` — Um registro sem um campo declarado é recusado com a regra `tipo`, e os detalhes nomeiam o campo ausente.
- [ ] **C9** `[dominio]` — Um registro com um campo de tipo errado é recusado com a regra `tipo`, e os detalhes nomeiam o campo.
- [ ] **C10** `[dominio]` — Registrar um tipo de acontecimento com efeito `+=` sobre uma relação que não é de quantia falha no registro, antes de qualquer escrita.
- [ ] **C11** `[dominio]` — Declarar uma invariante de comparação numa relação que não é de quantia falha na declaração.
- [ ] **C12** `[persistencia]` — Uma partição nova, criada só a partir do arquivo de registro, devolve em `ler` valores iguais aos originais para texto, instante, sim/não, referência e registro.
- [ ] **C13** `[persistencia]` — Todo valor gravado no registro é um objeto com o campo `t` que nomeia seu tipo, na forma descrita em `docs/formato-do-registro.md`.
- [ ] **C14** `[dominio]` — Um inscrito numa relação do tipo `texto` recebe um aviso cujo valor é o texto novo.

## Contrato técnico
- Tipos de valor: `quantia(unidade)`, `texto`, `instante` (milissegundos), `booleano`, `referencia(especie)` e `registro(campos)`. A espécie de uma entidade é o trecho antes do primeiro `:`.
- `+=` e `-=` só existem para quantia; `=` vale para todos os tipos.
- Quantia de unidade diferente continua recusada com a regra `unidade` (spec 01, C14).
- Critério provisório do MODELO 15.4: um valor que pode ser compartilhado e ligado é entidade (use `referencia`); um que não pode é `registro`.
- O formato de cada valor no registro é fixado em `docs/formato-do-registro.md`. É o contrato que o núcleo em Rust vai ler.

## Fora de escopo
- Atualizar um campo de um registro sem reescrever o registro inteiro: `=` substitui o valor todo.
- Listas e conjuntos como valor: um conjunto de coisas ligáveis é um conjunto de ligações, não um valor.
- Invariantes sobre texto, instante e registro (faixas de data, formato de texto): ficam para a linguagem das regras.
- Compatibilidade com o formato antigo `{"q","u"}`: não há registro em produção para migrar.

## Plano
1. `src/ecossistema/modelo.py`: valores (`Quantia`, `Texto`, `Instante`, `Booleano`, `Referencia`, `Registro`), tipos de valor com validação e codificação (C1, C4, C7, C13).
2. `src/ecossistema/regras.py`: validação pelo tipo da relação, recusa `tipo` com detalhes (C2, C5, C8, C9).
3. `src/ecossistema/ecossistema.py`: validação ao registrar tipos e relações (C10, C11).
4. `src/ecossistema/particao.py`: referências em `dados` como ligações (C6); gravação e leitura com o formato novo (C12).
5. `src/ecossistema/compromisso.py`, `cartorio.py`: `pedido_vigente` booleano (C3).
6. `docs/formato-do-registro.md` (C13).
7. `tests/test_valores.py`; ajuste de `tests/test_nucleo.py` aos nomes novos.

## Perguntas em aberto
