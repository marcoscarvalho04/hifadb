# Veredito — 01-nucleo-de-particao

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

## Por quê

Evidência: `tests/test_nucleo.py` com 14 testes, um por critério. Todos passam (`pytest tests/test_nucleo.py`: 14 passed). Os casos-limite que a suíte não cobre foram conferidos com um script descartável fora do repositório. Os arquivos lidos foram `src/ecossistema/{modelo,regras,particao,ecossistema,__init__}.py`, `tests/conftest.py`, `tests/test_nucleo.py` e `pyproject.toml`.

- **C1**: o cartão é emitido com 5000 BRL (500000 centavos). Uma `reserva` de 1800 BRL é aceita, e `eco.ler(cartao:4411, limite_disponivel)` devolve `Valor(320000, "BRL")`. Teste: `test_c1`.
- **C2**: `regras.decidir` aplica os efeitos numa cópia provisória e confere as invariantes antes de qualquer gravação. Uma reserva de 6000 BRL é recusada e a leitura continua em 5000 BRL. Teste: `test_c2`.
- **C3**: a `Recusa` traz `regra="nunca_negativo"`, `versao=3` (a versão da invariante) e `detalhes["valor_resultante"]=-20000`, que é o valor que o estado assumiria. Teste: `test_c3`.
- **C4**: a permissão é verificada primeiro (`regra="permissao"`). `Particao.escrever` só grava em disco e em memória quando `decisao.aceita` é verdadeira, então o tamanho do registro não muda. Teste: `test_c4`.
- **C5**: o mesmo caminho do C4, desta vez pelo propósito diferente de `autorizar_pagamento`. O registro não muda. Teste: `test_c5`.
- **C6**: uma escrita aceita grava uma única linha JSONL e uma única entrada em `_registro`. A entrada contém `tipo`, `papeis`, `dados`, `autor`, `fonte`, `proposito` e `instante`, além de outros campos. Teste: `test_c6` (tamanho anterior + 1, todos os campos preenchidos).
- **C7**: `ler_em` percorre o histórico por instante. No instante t-1 devolve 5000 BRL e no instante t devolve 3200 BRL. Teste: `test_c7`.
- **C8**: a segunda escrita com a mesma chave devolve a mesma `Decisao`, e o registro e o estado ficam iguais (`test_c8`). O script confirmou que uma decisão de recusa também é devolvida igual quando repetida, mesmo com outros dados, sem gravar nada.
- **C9**: `simular` chama o mesmo `decidir` e não grava nada. O registro e o estado ficam iguais (`test_c9`). O script confirmou que a decisão simulada é igual à da escrita real tanto no aceite (ignorando o `acontecimento_id`, que só existe depois de gravar) quanto na recusa.
- **C10**: uma `Particao` nova é construída a partir do arquivo JSONL e reaplica os efeitos registrados sem decidir de novo. Ela lê os mesmos valores e tem o mesmo registro (`test_c10`). O script confirmou o resultado com o arquivo copiado para outro caminho: o `_estado` reconstruído é idêntico ao original. A partição recebe o catálogo de relações e tipos, mas o estado vem apenas do arquivo.
- **C11**: `_aplicar` guarda `papeis` como as ligações do acontecimento. `ligacoes_de(id)` devolve `{"cartao": "cartao:4411", "a_favor_de": "fonte:marketplace"}`, uma ligação por papel declarado. Teste: `test_c11`.
- **C12**: `decidir` recusa com `regra="dono_unico"` quando `relacao.dona != tipo.fonte`. O tipo `desconto_direto`, da fonte `marketplace`, alterando `limite_disponivel`, que pertence a `banco`, é recusado e o estado não muda. Teste: `test_c12`.
- **C13**: o `Ecossistema` roteia pelo crc32 da entidade âncora. A escrita em um cartão da partição 0 deixa o registro da partição 1 inalterado. Teste: `test_c13`.
- **C14**: a unidade é verificada antes da operação, seja qual for o `op`. O teste usa um efeito `-=` (`test_c14`). O script confirmou com um efeito `+=` ("soma"), como diz o critério: o valor `quantidade` sobre a relação BRL foi recusado com `regra="unidade"` e nada foi gravado.

Observação fora dos critérios: o ambiente `.venv` roda Python 3.14.3, e o contrato técnico pede Python 3.12. Como `pyproject.toml` declara `>=3.12`, isso não afeta nenhum critério.
