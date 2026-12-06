# Formato do registro

O contrato entre implementações do núcleo. Um registro gravado por uma implementação precisa ser lido por qualquer
outra. Este documento é a referência; a suíte de conformidade é a prova.

## Arquivo

- Um arquivo por partição, em UTF-8, com **uma entrada JSON por linha** (JSON Lines), terminada por `\n` (LF) em qualquer sistema operacional.
- Uma entrada só existe no arquivo depois de sincronizada com o disco. A partição só responde "aceita" depois disso.
- Linhas em branco são ignoradas na leitura.

### Segmentos e fotografia

O registro de uma partição pode estar dividido em segmentos (ARQUITETURA 4.2). Para a partição `i` da fonte `f`:

| Caminho | Conteúdo |
|---|---|
| `f/p<i>.jsonl` | Segmento **aberto**: recebe as escritas |
| `f/p<i>/<posição>.jsonl` | Segmento **fechado**, imutável; `<posição>` é a da primeira entrada, com 20 dígitos |
| `f/p<i>/<posição>.indice.json` | Índice do segmento fechado: deslocamento de cada entrada e mudanças por (entidade, relação) |
| `f/p<i>.fotografia.json` | Fotografia da partição (ARQUITETURA 4.1); um atalho, nunca a verdade |

- O registro completo é a concatenação dos segmentos fechados, em ordem de posição, seguida do aberto.
- Qualquer implementação que leia o registro precisa ler os fechados. Índice e fotografia são opcionais para quem lê:
  podem ser ignorados e refeitos a partir dos segmentos.

## Entrada

| Campo | Tipo | Significado |
|---|---|---|
| `id` | texto | `"{fonte}/p{indice}/{n}"`, com `n` começando em 1 e sem lacunas |
| `tipo` | texto | Nome do tipo de acontecimento |
| `versao_tipo` | inteiro | Versão do tipo quando o acontecimento foi decidido |
| `fonte` | texto | Fonte dona da partição |
| `papeis` | objeto texto → texto | Papel → entidade |
| `dados` | objeto texto → valor | Campo → valor (ver abaixo) |
| `autor` | texto | Quem pediu o acontecimento |
| `proposito` | texto | Para quê |
| `chave` | texto ou `null` | Chave de idempotência |
| `instante` | inteiro | Milissegundos, dado pelo relógio da partição |
| `sensibilidade` | texto | Classe das ligações que o acontecimento cria |
| `efeitos` | lista de `[entidade, relação, valor]` | O estado novo de cada par tocado, já decidido |

A recuperação aplica `efeitos` como estão: **nunca decide de novo**. Por isso uma entrada continua válida depois de
as regras mudarem de versão.

## Valor

Todo valor é um objeto com o campo `t`, que nomeia o tipo.

| `t` | Forma | Exemplo |
|---|---|---|
| `quantia` | `{"t":"quantia","q":<inteiro>,"u":<unidade>}` | `{"t":"quantia","q":180000,"u":"BRL"}` |
| `texto` | `{"t":"texto","v":<texto>}` | `{"t":"texto","v":"Rua das Flores"}` |
| `instante` | `{"t":"instante","v":<inteiro ms>}` | `{"t":"instante","v":1764979200000}` |
| `booleano` | `{"t":"booleano","v":<true/false>}` | `{"t":"booleano","v":true}` |
| `referencia` | `{"t":"referencia","v":<entidade>}` | `{"t":"referencia","v":"endereco:123"}` |
| `registro` | `{"t":"registro","v":{<campo>:<valor>,...}}` | `{"t":"registro","v":{"cidade":{"t":"texto","v":"Recife"}}}` |

- Dinheiro é quantia em **centavos inteiros**. Não existe número com casas decimais no registro.
- A espécie de uma entidade é o trecho antes do primeiro `:` (`pessoa:Maria` é da espécie `pessoa`).

## Ligações de uma entrada

As ligações de um acontecimento são seus `papeis` mais **toda referência nos `dados`**, inclusive dentro de registros.
O papel de uma referência é o caminho do campo: `entrega` para um campo de topo, `endereco.condominio` para um campo
dentro de um registro.

## Posição de um leitor do fluxo

Cada leitor do fluxo (spec 11) guarda até onde leu em `<diretório do ecossistema>/leitores/<nome>.json`, gravado por
troca atômica de arquivo (temporário `.tmp`, depois troca de nome). O nome só tem letras minúsculas, dígitos, `-` e `_`.

```json
{"particoes": [{"fonte": "banco", "indice": 0, "posicao": 1042, "instante": 1764979200000}]}
```

`posicao` é quantas entradas da partição o leitor já tratou: a próxima a entregar é a `posicao + 1`. `instante` é o da
última tratada, ou `null` se nenhuma foi. Uma partição ausente da lista ainda não foi lida.

## Vizinhança

O sentido de volta das ligações (spec 12) fica em `<diretório do ecossistema>/vizinhanca/v<i>.jsonl`, uma ligação por
linha, terminada em LF. A ligação vai para a parte `i` da **entidade citada**, pelo CRC-32 da chave de agrupamento
módulo o número de partes, a mesma regra das partições: o sentido de volta mora com a entidade.

```json
{"entidade":"pessoa:Maria","acontecimento":"marketplace/p0/7","tipo":"pedido_criado","papel":"comprador","instante":1764979200000,"sensibilidade":"comum"}
```

Os arquivos são uma projeção do registro: podem ser apagados e refeitos lendo o fluxo desde o início. Uma linha
repetida (mesma entidade, acontecimento e papel) vale uma vez só; uma linha final cortada por queda é ignorada. A
posição do leitor `vizinhanca` só é gravada depois de as linhas do trecho estarem sincronizadas.
