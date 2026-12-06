# 21-colunar — veredito

Fonte: `docs/specs/21-colunar.md` e `git diff 16279dd..71578a0 -- nucleo/` (`nucleo/src/colunar.rs`, `nucleo/src/dominio.rs`, `nucleo/src/lib.rs`, `nucleo/tests/colunar.rs`). Veredito por leitura do código e dos testes. Os testes não foram executados.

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
- **C13** — atendido (com ressalva)
- **C14** — atendido
- **C15** — atendido

## Por quê

**C1.** `RelacaoDeclarada` ganhou `perfil_de_uso: Option<String>`. Na construção da relação, um valor fora de `PERFIS_DE_USO` (`quente_pontual`, `ligacao`, `historico_analitico`, `textual`) devolve `Err("…: perfil de uso desconhecido…")`. O teste `c1_…` aceita os quatro valores e recusa `"frio"`.

**C2.** `Relacao::colunar()` vale só para `quente_pontual` e `historico_analitico`. `gravar` acrescenta cada efeito dessas relações, e `linhas` devolve `Linha { entidade, instante, valor, efeito }`. O campo `efeito` é `<id do acontecimento>#<posição>`, então leva o acontecimento. O teste `c2_…` cobre os dois perfis.

**C3.** `processar_pendentes` e `gravar` ignoram os efeitos de relações fora de `colunares`, e o diretório `colunar/<relação>` só é criado para segmentos tocados. O teste `c3_…` cobre os três casos: sem perfil, `ligacao` e `textual`.

**C4.** `agregar` percorre `linhas` do período: soma 1 à contagem por linha e acumula soma, mínimo e máximo por unidade em cada `Valor::Quantia`. O teste `c4_…` confere 3 / 600 / 100 / 300.

**C5.** `linhas`, e por meio dela `agregar`, leem só `colunar/<relação>/<dia>.json`. Usam `propositos` e `colunares`, copiados do domínio na abertura, e não chamam o `Ecossistema`. O teste `c5_…` apaga `loja/` e `cofre/` e compara os resultados de antes e de depois.

**C6.** `linhas` lista os dias com `read_dir`, que não abre os arquivos, e abre (`Segmento::ler`) só os dias em `[desde/DIA, (ate-1)/DIA]`, somando 1 em `lidos` a cada abertura. O teste `c6_…` usa 3 dias, consulta 1 e confere que o contador subiu 1.

**C7.** Cada linha custa um índice de entidade, um delta de instante, um índice de sensibilidade, `[q,idx]` e a string do efeito. A entrada no registro leva id, tipo, papéis, dados, autor, propósito, efeitos e sensibilidade, o que dá várias vezes mais bytes. O teste `c7_…` grava 10.000 compras e confere `colunar*3 <= registro`. Esse lado do registro é medido pela serialização JSON de cada `Entrada` mais 1 byte, e não pelo tamanho do arquivo no disco. Sem a execução, a margem é estimada e não foi medida.

**C8.** `linhas` só inclui uma linha se `propositos[proposito]` contém a sensibilidade gravada nela, e um propósito desconhecido não alcança nenhuma. `agregar` deriva de `linhas`. O teste `c8_…` confere que `analise` não vê `saude` e que `medico` vê.

**C9.** Cada segmento carrega `vistos` (o conjunto da coluna `efeito`), e `gravar` pula um efeito já visto. O teste `c9_…` apaga `leitores/colunar.json`, reprocessa as 2 entradas e continua com 2 linhas.

**C10.** A projeção é derivada só do fluxo e a ordem dentro do segmento segue a de entrega. Assim, reconstruir com `colunar/` apagado produz as mesmas linhas. Os testes `c10_…` comparam as `linhas`, e também o `agregar` depois de um esquecimento.

**C11.** O leitor é o `fluxo::Leitor` com nome `"colunar"`. `processar_pendentes` grava os segmentos e só depois chama `confirmar()`. O teste `c11_…` reabre e encontra `atraso == 1` e 1 entrada processada.

**C12.** `escrever` não passa pelo módulo colunar. `atraso` delega a `Leitor::atraso`. O teste `c12_…` encontra atraso 3 e nenhuma linha antes de processar, e atraso 0 e 3 linhas depois.

**C13.** Ao processar um `titular_esquecido`, `gravar` percorre os segmentos no disco e os do trecho. Em cada segmento que cita o titular, `anonimizar` troca a entrada no dicionário de entidades, e também valores `Referencia`/`Texto` iguais ao titular, por `anonimo:<n>`, e então regrava o segmento. O titular entra em `estado.json`. Os testes cobrem o esquecimento em outro trecho e o fato no mesmo trecho do esquecimento.
Ressalva: um fato processado depois do esquecimento só é anonimizado na entrada quando o titular é a **entidade** (`if self.estado.esquecidos.contains(entidade)`). Se esse fato tiver outra entidade e um valor `Referencia`/`Texto` igual ao titular, o identificador fica gravado no segmento. Pela letra do critério isso falharia, mas só se o domínio aceitar esse fato depois do esquecimento. Isso não se decide pelo diff, e nenhum teste exercita o caso.

**C14.** A anonimização só troca o dicionário de entidades e valores de texto ou referência. Quantias, unidades, sensibilidades e o número de linhas não mudam. O teste `c14_…` compara os `agregar` de antes e de depois.

**C15.** `gravar` processa primeiro os fatos do trecho e anonimiza na entrada toda entidade que esteja em `estado.esquecidos`. Os esquecimentos do trecho vêm por último e alcançam também os segmentos abertos naquele trecho. Os testes `c15_…` reprocessam do zero, uma entrada por vez, com e sem `estado.json`, e conferem as linhas anônimas e a ausência do identificador nos segmentos.

## Execução como prova (ROTEIRO, decisão 5)

O primeiro veredito, em 956697b, deu C10, C13 e C15 como não atendidos. A varredura do esquecimento não via os segmentos abertos no mesmo trecho. A correção está em 71578a0, e este veredito é o segundo, sobre ela. A ressalva dele sobre C13 (um valor que cita o titular, chegando depois do esquecimento) foi fechada no commit seguinte: o valor entra anônimo, e o teste é `c13_valor_que_cita_esquecido_depois_do_esquecimento`.

`cargo test -p nucleo --test colunar`: `test result: ok. 19 passed; 0 failed`. O C7 roda com 10.000 quantias e afirma `colunar * 3 <= registro`. Workspace inteiro: nenhuma falha. `uv run pytest -q`: 72 passed.
