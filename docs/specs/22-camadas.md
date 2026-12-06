# 22-camadas

## Intenção
Esquecer por relevância é, fisicamente, descer de camada (MANIFESTO P17; ARQUITETURA 10). Os segmentos fechados antigos do registro saem do disco rápido e vão para um armazenamento frio. Nada sai do ecossistema. Ler uma posição antiga continua igual, só mais devagar. A superfície e a escrita não dependem do frio: com ele fora do ar, escrever e ler o estado vigente continuam.

## Depende de
10-indices-em-memoria

## Critérios
- [ ] **C1** `[arquitetura]` — `Opcoes` ganha `frio: Option<PathBuf>`. Sem diretório frio, `descer` não move nada e devolve 0.
- [ ] **C2** `[persistencia]` — `Particao::descer(manter)` deixa no disco morno só os `manter` segmentos fechados mais recentes. Os outros passam ao diretório frio.
- [ ] **C3** `[persistencia]` — O segmento aberto nunca desce, nem com `manter` igual a 0.
- [ ] **C4** `[persistencia]` — O arquivo frio tem os mesmos bytes que o segmento morno tinha antes de descer.
- [ ] **C5** `[dominio]` — Depois de descer, `entrada(posicao)` devolve, para uma posição de segmento frio, a mesma entrada de antes.
- [ ] **C6** `[dominio]` — Depois de descer, `trecho` desde a posição 0 devolve a mesma sequência de antes, atravessando o frio e o morno.
- [ ] **C7** `[dominio]` — Depois de descer, `valor_em` num instante coberto só pelo frio devolve o mesmo valor de antes.
- [ ] **C8** `[dominio]` — Um leitor do fluxo aberto depois de descer entrega todas as entradas, em ordem.
- [ ] **C9** `[performance]` — Ler uma entrada de segmento morno não abre arquivo frio, contado por `frios_lidos`.
- [ ] **C10** `[performance]` — Com o diretório frio indisponível, uma escrita nova é aceita.
- [ ] **C11** `[performance]` — Com o diretório frio indisponível, `ler` devolve o estado vigente.
- [ ] **C12** `[persistencia]` — Com o diretório frio indisponível, ler uma posição fria devolve erro, e não `None`.
- [ ] **C13** `[persistencia]` — Depois de reabrir o ecossistema, `total()` e as entradas frias continuam as mesmas.
- [ ] **C14** `[persistencia]` — Um segmento que está nos dois lugares (queda entre copiar e apagar) é contado uma vez ao reabrir, e a cópia morna é apagada.
- [ ] **C15** `[persistencia]` — Chamar `descer` de novo com o mesmo `manter` não move nada e devolve 0.

## Contrato técnico
- Caminho frio: `<frio>/<fonte>/p<índice>/<primeira posição>.jsonl`, espelhando o morno. O índice do segmento desce junto.
- Ordem ao descer:
  1. copiar para um temporário frio, sincronizar e trocar o nome;
  2. reler a cópia e conferir o crc32 contra o morno;
  3. só então apagar o morno.
  Se a conferência falha, nada é apagado e `descer` devolve erro.
- A lista de fechados guarda em qual camada cada segmento está. A leitura resolve o caminho por ela e conta `frios_lidos`. O cache de índices e as faixas continuam valendo para os dois.
- `Ecossistema::descer(manter)` chama `descer` em todas as partições e soma o que desceu.

## Fora de escopo
- Descer a projeção colunar, as fotografias e a vizinhança: o roteiro trata aqui só do registro, que é o maior.
- Política automática (por idade ou por espaço): `descer` é chamado por quem opera. A regra de quando chamar fica para a medição final.
- Armazenamento de objetos remoto: o frio é um diretório, que pode estar montado em qualquer meio.

## Plano
1. `nucleo/src/ecossistema.rs`: `Opcoes::frio` e `Ecossistema::descer` (C1).
2. `nucleo/src/segmentos.rs`: camada por fechado, abertura que une morno e frio, `descer` com conferência, `frios_lidos` (C2–C9, C12–C15).
3. `nucleo/src/particao.rs`: repassar o diretório frio e `descer` (C2, C10, C11).
4. `nucleo/tests/camadas.rs`.

## Perguntas em aberto
