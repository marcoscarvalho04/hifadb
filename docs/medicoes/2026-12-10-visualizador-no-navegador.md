# 2026-12-10 — o visualizador no navegador (spec 57)

Roteiro: `porta/tests/navegador/provar57.mjs`. Ele abre `GET /ver` num Edge sem janela, dirigido pelo protocolo de
depuração, e lê a árvore do Explorador pelo DOM.

Ambiente: a porta da Câmara (`exemplos/camara/no.json`, binário release do commit desta medição), com o token
`t-agente-camara` e o propósito `consultar`; e o modo demonstração (`/ver?demo`), com o propósito `atendimento`.

## Como rodar

```
node porta/tests/navegador/provar57.mjs http://127.0.0.1:7400/ver t-agente-camara consultar <pasta>
node porta/tests/navegador/provar57.mjs http://127.0.0.1:7400/ver demo atendimento <pasta>
```

## O que cada chave prova

| chave | critério | o que o roteiro observa |
|---|---|---|
| `C4_especies`, `C4_arvore` | C4 | a pasta Entidades tem uma linha por espécie, com a contagem ao lado |
| `C5_lista`, `C5_primeiras`, `C5_quantas` | C5 | abrir `deputado` traz 50 linhas, com o nome (rótulo) e o identificador ao lado |
| `C6_mais`, `C6_depois`, `C6_sem_repetir` | C6 | a linha **mais…** existe, e clicar nela leva a lista a 100 sem repetir |
| `C7_ficha` | C7 | clicar na primeira entidade abre a aba da ficha dela |
| `C8_pf`, `C8_sem_texto_da_referencia` | C8 | fornecedor pessoa física aparece com cadeado e "protegido", e nenhuma linha da árvore contém `cofre:` |
| `C9_recarregou`, `C9_voltou` | C9 | trocar o propósito para `marketing` recarrega as espécies e mostra a recusa da porta; voltar a `consultar` as traz de novo |
| a saída da demonstração | C10 | o mesmo roteiro, sem porta: espécies, lista pelo apelido e ficha aberta pela lista |

Nos erros de console, o 404 é o `favicon.ico`, que a porta não serve, e o 403 é o pedido do C9 com o propósito não
concedido, que é o esperado.

Em `C4_arvore` da demonstração, a linha `pessoa:7` não é espécie: é a entidade aberta em "Entidades abertas", que
casa com o mesmo filtro do roteiro.

## Saída, porta da Câmara

```json
{
  "C4_especies": true,
  "C4_arvore": [
    "bancada23",
    "deputado581",
    "fornecedor:pf211",
    "fornecedor:pj22.162",
    "fornecedor:sem_documento0",
    "participante:sistema1",
    "partido20",
    "proposicao6.672",
    "votacao448"
  ],
  "C5_lista": true,
  "C5_primeiras": [
    "Hildo do Candango100689",
    "Luciano Azevedo103758",
    "Socorro Neri104552",
    "Gleisi Hoffmann107283",
    "Ana Paula Leão107970"
  ],
  "C5_quantas": 50,
  "C6_mais": true,
  "C6_depois": 100,
  "C6_sem_repetir": true,
  "C8_pf": [
    "030b7bc2f3e63a2b1f98efba4f22b008protegido",
    "03886b3f262a68874c7124edd884af75protegido",
    "0523626c62f4e67846c73d43b4c29e0dprotegido"
  ],
  "C8_sem_texto_da_referencia": true,
  "C7_ficha": "deputado:100689 — Ficha",
  "C9_recarregou": true,
  "C9_voltou": true,
  "erros_no_console": [
    "Failed to load resource: the server responded with a status of 404 (Not Found)",
    "Failed to load resource: the server responded with a status of 403 (Forbidden)"
  ]
}
```

## Saída, demonstração

```json
{
  "C4_especies": true,
  "C4_arvore": [
    "anonimo1",
    "endereco1",
    "loja2",
    "pedido5",
    "pessoa3",
    "pessoa:7"
  ],
  "C5_lista": true,
  "C5_primeiras": [
    "Beatriz5",
    "Carlos6",
    "Ana7"
  ],
  "C5_quantas": 3,
  "C7_ficha": "pessoa:7 — Ficha | pessoa:5 — Ficha",
  "erros_no_console": [
    "Failed to load resource: the server responded with a status of 404 (Not Found)"
  ]
}
```
