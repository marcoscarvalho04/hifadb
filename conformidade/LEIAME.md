# Suíte de conformidade

O comportamento do núcleo descrito como dado. Toda implementação do núcleo (a de referência, em Python, e a de Rust)
executa estes cenários e precisa passar em todos. O formato do registro e dos valores está em
[`docs/formato-do-registro.md`](../docs/formato-do-registro.md).

```
conformidade/
  dominios/      relações e tipos de acontecimento, em JSON
  cenarios/      passos e expectativas, um arquivo por cenário
  cobertura.json critérios das specs que precisam estar cobertos por algum passo
```

## Domínio

```json
{
  "relacoes": [{"nome", "significado", "tipo", "dona", "invariantes": [{"nome", "texto", "comparacao", "limite", "versao"}]}],
  "tipos":    [{"nome", "fonte", "papeis", "ancora", "permissao": {"texto", "autores", "proposito"},
                "efeitos": [{"papel", "relacao", "operacao", "campo"}],
                "versao", "prazo_campo", "ao_vencer", "sensibilidade"}]
}
```

- `tipo` de relação: `"texto"`, `"instante"`, `"booleano"`, `{"quantia": "<unidade>"}`, `{"referencia": "<espécie>"}`
  ou `{"registro": {"<campo>": <tipo>, ...}}`.
- `operacao`: `=`, `+=` ou `-=`. `comparacao`: `>=`, `<=`, `>`, `<` ou `==`.
- `fontes` (opcional): `{"<fonte>": {"janela_de_idempotencia": <ms>}}`. Por quanto tempo uma chave de idempotência
  continua valendo depois da fotografia, contado do último instante do registro da partição. Sem declaração, não expira.
  A implementação de referência não fotografa e ignora este campo.
- Opcionais e seus padrões: `invariantes` `[]`, `efeitos` `[]`, `versao` `1`, `prazo_campo` e `ao_vencer` ausentes,
  `sensibilidade` `"comum"`.
- Carregar falha, antes de qualquer escrita, quando um efeito aponta para uma relação desconhecida, quando `+=`/`-=`
  incide sobre uma relação que não é de quantia, ou quando há invariante numa relação que não é de quantia.

## Cenário

```json
{"descricao": "...", "dominio": "nucleo.json", "particoes": {"banco": 2}, "passos": [ ... ]}
```

Cada passo tem **exatamente uma operação** e, opcionalmente, `espera` (o que o passo deve obter), `guardar` (um nome
para o acontecimento aceito, usado por passos seguintes), `cobre` (critérios de spec que o passo prova) e `nota`.

| Operação | Argumento | Obtido |
|---|---|---|
| `escrever` | acontecimento | decisão |
| `escrever_lote` | lista de acontecimentos | lista de decisões, na ordem de entrada; igual a escrevê-los um a um |
| `simular` | acontecimento | decisão, sem gravar nada |
| `ler` | `{"entidade", "relacao"}` | valor, ou `null` |
| `ler_em` | `{"entidade", "relacao", "instante"}` ou `{..., "antes_de": <guardado>}` | valor vigente no instante (ou no instante do guardado menos 1) |
| `avancar` | `n` | soma `n` ao relógio |
| `processar_prazos` | `{}` | `{"aceitas": n}`: quantos acontecimentos de prazo foram aceitos |
| `reiniciar` | `{}` | descarta tudo em memória e recria o ecossistema só a partir dos arquivos |
| `registro` | `{"fonte", "entidade"}` ou `{"fonte", "indice"}` | `{"total": n, "ultima": <entrada ou null>}` da partição |
| `ligacoes` | `{"de": <guardado>}` | papel → entidade do acontecimento guardado |
| `carregar_dominio` | nome do arquivo em `dominios/` | `"falha"` ou `"carregado"`, num ecossistema à parte |

**Acontecimento:** `{"tipo", "papeis", "dados", "autor", "proposito", "chave"}`; `dados` usa o formato de valor e
`chave` é opcional.

**Decisão:** aceita → `{"aceita": true, "id": "<id>"}`; recusada → `{"aceita": false, "regra", "versao", "detalhes"}`.
Em `espera`, `"mesmo_id_de": "<guardado>"` exige que o id seja o do acontecimento guardado com esse nome.

**Comparação:** objetos esperados são comparados como **subconjunto** do obtido (o obtido pode ter campos a mais); o
resto, por igualdade. Listas são comparadas elemento a elemento, com o mesmo tamanho, pela mesma regra.

## Relógio do cenário

- Começa em **0**. Cada leitura soma **1** e devolve o valor novo. `avancar n` soma `n` sem ler.
- O relógio é lido **uma vez por escrita aceita** (o instante da entrada) e **uma vez por chamada de
  `processar_prazos`**, qualquer que seja o número de partições: o mesmo "agora" vale para todas. Os acontecimentos de
  prazo aceitos leem o relógio de novo, como qualquer escrita aceita, na ordem das partições (fonte, índice) e, dentro
  de cada uma, na ordem de vencimento.
- `processar_prazos` alcança **todas** as partições de cada fonte, inclusive as que ninguém leu desde o reinício.
- Recusas, simulações e repetições idempotentes não leem o relógio.
- Com isso, ids e instantes de um cenário são os mesmos em qualquer implementação.

## Divisão em partições

- **Chave de agrupamento** de uma entidade: o trecho depois do último `@` (`reserva:R1@cartao:4411` →
  `cartao:4411`); sem `@`, a própria entidade.
- **Partição**: CRC-32 (IEEE 802.3, o de zlib) dos bytes UTF-8 da chave de agrupamento, módulo o número de partições
  da fonte. Exemplo: `cartao:4411` → 2659263849 → partição 1 de 2; `cartao:1234` → 4019077092 → partição 0 de 2.
- Um acontecimento vai para a partição da entidade no papel `ancora` do seu tipo, na fonte do tipo. Uma leitura vai
  para a partição da entidade na fonte **dona** da relação.
- Arquivo de registro de cada partição: `<diretório>/<fonte>/p<indice>.jsonl`.

## Fora do núcleo

Cartório, marketplace, leitores do fluxo, vizinhança, avisos e consulta em profundidade **não** estão aqui: são
leitores e orquestradores sobre o núcleo, e continuam testados só na implementação de referência.
