# 52-significado-sem-manual

## Intenção
Medir a promessa do MANIFESTO de que o dado carrega o significado que o governa. Os dois agentes perdem o manual
escrito à mão sobre os dados da Câmara. O do ecossistema descobre o que cada coisa significa pelo próprio domínio; o
do SQLite, pelo esquema das tabelas.

## Depende de
51-busca-parcial

## Critérios
- [ ] **C1** `[nucleo]` — Um tipo de acontecimento pode declarar `significado`, `significado_dos_papeis`
  (papel -> texto) e `significado_dos_dados` (campo -> texto); o domínio carregado guarda os três.
- [ ] **C2** `[nucleo]` — Um papel em `significado_dos_papeis` que não está em `papeis` recusa o domínio, com um erro
  que nomeia o papel.
- [ ] **C3** `[nucleo]` — Com `dados_permitidos` declarado, um campo em `significado_dos_dados` fora dele recusa o
  domínio, com um erro que nomeia o campo.
- [ ] **C4** `[porta]` — `GET /dominio` devolve as relações (nome, significado, tipo, dona) e os tipos (nome,
  significado, fonte, papéis e dados com significado, efeitos, texto da permissão) a quem tem token.
- [ ] **C5** `[porta]` — `GET /dominio` sem token é recusado com 401.
- [ ] **C6** `[dados]` — No domínio da Câmara (`exemplos/camara/dominio.json`), todo tipo tem `significado`, e todo
  papel de todo tipo tem significado.
- [ ] **C7** `[dados]` — No domínio da Câmara, todo campo que a carga grava em `dados` tem significado.
- [ ] **C8** `[agente]` — No modo sem manual, o texto de sistema dos dois agentes não traz o texto `DOMINIO` nem a
  lista de relações e tipos do ecossistema.
- [ ] **C9** `[agente]` — No modo sem manual, o agente do ecossistema tem a ferramenta `dominio`, que chama
  `GET /dominio`.
- [ ] **C10** `[agente]` — No modo sem manual, o agente do SQLite tem `esquema` e `consultar_sql`, como antes.
- [ ] **C11** `[agente]` — `avaliar.py --sem-manual` roda nesse modo, e o relatório diz que a rodada foi sem manual.
- [ ] **C12** `[medicao]` — `docs/medicoes/2026-12-09-sem-manual.md` traz a rodada das 25 perguntas sem manual nas
  duas bases, com a coluna da rodada com manual `2026-12-08-5b`.

## Contrato técnico
- As 25 perguntas não mudam: a única variável é o manual. O que diz como responder (prefixo dos identificadores,
  reais com ponto, datas AAAA-MM-DD) continua nos dois agentes, porque é a regra da correção e não um fato dos dados.
- O que o manual dizia sobre os dados passa ao domínio da Câmara, como significado. O SQLite fica com o esquema que já
  tinha, sem comentários: é o que um banco comum carrega.
- O guia de uso das ferramentas do ecossistema (`com`, `origens`, `onde`, `faltaram`) continua: é sobre a porta, e não
  sobre os dados.

## Fora de escopo
- Regras por propósito e procedência: ficam para a spec 53.
- Mudar as perguntas ou os gabaritos.

## Plano
1. `nucleo/src/dominio.rs`: os três campos e as recusas; `nucleo/tests/dominio_com_significado.rs` (C1–C3).
2. `porta/src/lib.rs`: `GET /dominio`; `porta/tests/dominio.rs` (C4, C5).
3. `exemplos/camara/dominio.json`: os significados; `tests/test_camara.py` (C6, C7).
4. `exemplos/camara/agente.py`, `ferramentas.py`, `avaliar.py`: o modo sem manual; `tests/test_agente_camara.py`
   (C8–C11).
5. Rodar a avaliação sem manual (C12).

## Perguntas em aberto
