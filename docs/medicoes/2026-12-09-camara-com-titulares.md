# Câmara com titulares opacos (spec 55) — 2026-12-09

Ecossistema `dados/camara/eco` apagado e recarregado com `exemplos/camara/carregar.py` (release, nó local); SQLite remontado com `exemplos/camara/sqlite.py`.

## C3 — identificadores opacos

211 fornecedores pessoa física ou sem documento; fora do formato `<espécie>:<32 hexadecimais>`: 0.
Travessia a partir de `fornecedor:pf:030b7bc2f3e63a2b1f98efba4f22b008`: 200, 3 entidades alcançadas.

## C4 — nomes fora do disco

216 nomes de fornecedor pessoa física ou sem documento na planilha; amostra de 50 (nas formas declarada e normalizada) procurada como valor inteiro (o texto JSON, entre aspas) em todos os arquivos de `dados/camara/eco`: 0 achados.

Como trecho solto, 2 formas aparecem ('MARCOS JOSE', 'SN'), todas dentro de nomes de pessoa jurídica (por exemplo `MARCOS JOSE BIANCHINI E CIA LTDA`); nenhuma como valor próprio.

## C7 — totais de despesas

| deputado | antes | depois | igual |
|---|---|---|---|
| deputado:100689 | 13769105 | 13769105 | sim |
| deputado:103758 | 36732171 | 36732171 | sim |
| deputado:104552 | 48982430 | 48982430 | sim |
| deputado:107283 | 52694532 | 52694532 | sim |
| deputado:107970 | 45759692 | 45759692 | sim |
| deputado:109429 | 56626000 | 56626000 | sim |
| deputado:115200 | 19540867 | 19540867 | sim |
| deputado:116379 | 41090127 | 41090127 | sim |
| deputado:121948 | 55161032 | 55161032 | sim |
| deputado:122158 | 40136716 | 40136716 | sim |
| deputado:122195 | 17794554 | 17794554 | sim |
| deputado:122974 | 55271166 | 55271166 | sim |
| deputado:123086 | 58014983 | 58014983 | sim |
| deputado:123756 | 57244127 | 57244127 | sim |
| deputado:128760 | 13889561 | 13889561 | sim |
| deputado:133439 | 51758004 | 51758004 | sim |
| deputado:133810 | 27422441 | 27422441 | sim |
| deputado:136811 | 55660407 | 55660407 | sim |
| deputado:137070 | 27703048 | 27703048 | sim |
| deputado:138286 | 28117587 | 28117587 | sim |

20 de 20 iguais.

## C8 e C9 — quem lê o nome

Referência `cofre:fornecedor:pf:030b7bc2f3e63a2b1f98efba4f22b008/1` (lida por `t-agente-camara` com `consultar`: o grafo mostra só a referência).

- `t-agente-camara`, `prestacao_de_contas`: 403 (propósito não concedido a agente:pesquisador: prestacao_de_contas).
- `t-carga-camara`, `prestacao_de_contas`: 200; o texto devolvido está entre os nomes da planilha: sim; a leitura ficou registrada como `cofre/p0/2`.

