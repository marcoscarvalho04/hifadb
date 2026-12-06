# 21-colunar

## Intenção
Análises leem uma projeção própria e não o registro. Essa projeção junta as afirmações de cada relação, separa-as por dia e as comprime por coluna, e um leitor do fluxo a mantém em segundo plano. Uma análise pesada nunca disputa a máquina com a escrita. A projeção pode ser reconstruída do registro. Quando um titular é esquecido, os totais permanecem e as linhas dele ficam anônimas (MODELO 11.4, 13; ARQUITETURA 9.1).

## Depende de
20-cofre-e-esquecimento

## Critérios
- [ ] **C1** `[dominio]` — Uma relação pode declarar `"perfil_de_uso"` com um destes valores: `quente_pontual`, `ligacao`, `historico_analitico` ou `textual`. Qualquer outro valor falha ao carregar o domínio.
- [ ] **C2** `[dominio]` — Depois de o leitor `colunar` processar, `linhas(relacao, proposito, desde, ate)` devolve cada efeito sobre uma relação `quente_pontual` ou `historico_analitico`, com entidade, instante, valor e acontecimento.
- [ ] **C3** `[dominio]` — Uma relação sem perfil, ou com perfil `ligacao` ou `textual`, não ganha arquivo colunar.
- [ ] **C4** `[dominio]` — `agregar(relacao, proposito, desde, ate)` devolve a contagem e, por unidade, soma, mínimo e máximo das quantias do período.
- [ ] **C5** `[performance]` — Com os diretórios das partições apagados, `linhas` e `agregar` devolvem o mesmo que antes: a análise não toca o registro.
- [ ] **C6** `[performance]` — Uma análise de um dia abre só o arquivo daquele dia, contado por `arquivos_lidos()`.
- [ ] **C7** `[performance]` — Com 10.000 quantias numa relação, os arquivos colunares dela somam no máximo um terço dos bytes das entradas correspondentes no registro.
- [ ] **C8** `[seguranca]` — Uma linha de sensibilidade que o propósito não alcança não aparece em `linhas` e não entra em `agregar`.
- [ ] **C9** `[persistencia]` — Reprocessar o fluxo depois de apagar o estado do leitor não duplica linhas.
- [ ] **C10** `[persistencia]` — Depois de apagar `colunar/` e processar desde o início, `linhas` devolve o mesmo que antes.
- [ ] **C11** `[persistencia]` — Depois de reabrir, o leitor continua da posição confirmada e não relê o registro desde o início.
- [ ] **C12** `[dominio]` — Escrever não espera a projeção: antes de o leitor processar, `atraso` conta as entradas novas e `linhas` ainda não as tem.
- [ ] **C13** `[seguranca]` — Depois de processado um `titular_esquecido`, nenhum segmento colunar (`colunar/<relação>/<dia>.json`) contém o identificador do titular, e as linhas dele aparecem com entidade `anonimo:<n>`.
- [ ] **C14** `[dominio]` — `agregar` devolve o mesmo antes e depois do esquecimento de um titular.
- [ ] **C15** `[persistencia]` — Um efeito de um titular já esquecido, reprocessado depois do esquecimento, entra anônimo.

## Contrato técnico
- `nucleo/src/colunar.rs`, leitor `colunar`, sem dependência nova. O módulo grava `colunar/<relação>/<dia>.json`, com dia = `instante.div_euclid(86_400_000)`, por troca atômica, antes de confirmar a posição.
- Um segmento é colunar:
  - dicionários de entidades, unidades e sensibilidades;
  - colunas de índices nesses dicionários;
  - instantes em delta a partir do anterior;
  - quantias como `[q, índice da unidade]` (os outros valores vão como `Valor`);
  - a coluna `efeito`, com `<id do acontecimento>#<posição do efeito>`. O reprocessamento é deduplicado por ela.
- O esquecimento troca a entrada do titular no dicionário de cada segmento que a tem. Os titulares esquecidos ficam em `colunar/estado.json`, para que um reprocessamento já anonimize na entrada.
- Propósito: a mesma regra dos avisos e da consulta, ou seja, o propósito alcança a sensibilidade da entrada.

## Fora de escopo
- Armazenamento barato separado e processamento elástico: numa máquina só, a separação é o leitor e os arquivos próprios. A descida para o armazenamento frio é a spec 22.
- Compressão binária (codecs de propósito geral): o núcleo continua com três dependências, e a compressão vem do formato por coluna.
- Rotas da porta para análises.

## Plano
1. `nucleo/src/dominio.rs`: `perfil_de_uso` na relação, validado (C1).
2. `nucleo/src/colunar.rs`: segmento, leitor, `linhas`, `agregar`, `arquivos_lidos`, esquecimento (C2–C15). `nucleo/src/lib.rs` exporta o módulo.
3. `nucleo/tests/colunar.rs`.

## Perguntas em aberto
