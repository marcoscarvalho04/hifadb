# Veredito — 06-suite-de-conformidade

Base: `git diff 2930234..e7327b7 -- .`. Os testes não foram executados; o veredito vem só da leitura da spec e do diff.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido

## Porquê

**C1.** Em `src/ecossistema/compromisso.py`, `registrar_dominio` virou `carregar_dominio(eco, DOMINIO_DA_COMPRA)`, com `DOMINIO_DA_COMPRA = Path(__file__).resolve().parents[2] / "conformidade" / "dominios" / "compra.json"`. O hunk cobre todo o início do arquivo, imports incluídos: o import de `.modelo` ficou só com `Acontecimento, Decisao, Quantia`. `Relacao`, `TipoDeAcontecimento`, `Efeito`, `Permissao`, `Invariante` e `TipoQuantia` saíram, junto com todas as construções. O resto do arquivo não mudou e não importa nenhum desses nomes, então também não consegue construí-los. A carga de fato está em `src/ecossistema/dominio.py`.

**C2.** `tests/test_conformidade.py` usa `@pytest.mark.parametrize("cenario", CENARIOS, ids=[c.name for c in CENARIOS])`, com `CENARIOS = sorted((RAIZ / "cenarios").glob("*.json"))`. Cada arquivo vira um caso, e o id é o nome do arquivo (`01-nucleo.json`, `01-particoes.json`, `02-compromisso.json`, `05-valores.json`, `07-prazos.json`).

**C3.** `Executor.executar` lança `Divergencia` com a mensagem `f"{self.nome} passo {indice} ({operacao}): esperado {passo['espera']!r}, obtido {obtido!r}"`, em que `self.nome` é o nome do arquivo. Ela traz o cenário, o índice do passo, o esperado e o obtido. `test_c3_divergencia_nomeia_cenario_passo_esperado_e_obtido` confere os quatro sobre `tests/fixtures/cenario-divergente.json`.

**C4.** Conferi cada identificador de `cobertura.json` contra os campos `cobre` dos cenários do diff. Todos aparecem:
- **01.C1–C12 e 01.C14:** em `01-nucleo.json`.
- **01.C13:** em `01-particoes.json`.
- **02.C1–C6, 02.C10 e 05.C3:** em `02-compromisso.json`.
- **05.C1, 05.C2, 05.C4–C13:** em `05-valores.json`.
- **07.C5 e 07.C6:** em `07-prazos.json`.

O teste `test_c4_todo_criterio_exigido_e_coberto` faz a mesma verificação.

**C5.** `conformidade/cobertura.json` lista exatamente 01.C1–C14, 02.C1–C6, 02.C10, 05.C1–C13, 07.C5 e 07.C6, sem nenhum identificador a mais. `test_c5_cobertura_lista_os_criterios_de_nucleo` compara a lista com esse conjunto.

**C6.** `_reiniciar` troca `self.eco` por `_novo_ecossistema()`. Esse método cria um `Ecossistema` novo sobre o mesmo `self.diretorio` e só carrega o domínio JSON; nenhum estado do ecossistema anterior é repassado. `test_c6_reiniciar_usa_so_os_arquivos_do_diretorio` confere três coisas: o objeto é outro, `particoes()` está vazio antes da primeira leitura, e a leitura depois do reinício bate com a de antes. O relógio e os `guardados` continuam no executor de propósito, porque são do cenário e não do ecossistema.

**C7.** `test_c7_mesmo_cenario_produz_os_mesmos_registros` roda cada cenário em dois diretórios e compara as entradas JSON de todos os `.jsonl`, `id` e `instante` incluídos. Também exige que haja registros. O relógio do cenário (`RelogioDeCenario`) é determinístico, o que dá base ao resultado.

**C8.** `conformidade/LEIAME.md` cobre os três assuntos:
- **Passos:** a seção "Cenário" traz a tabela de operações, a regra de "exatamente uma operação" e o significado de `espera`, `guardar`, `cobre` e `nota`.
- **Relógio:** a seção "Relógio do cenário" diz que ele começa em 0, que soma 1 por leitura, como `avancar` funciona, que é lido uma vez por escrita aceita e uma vez por `processar_prazos`, e que recusas não o leem.
- **Partições:** a seção "Divisão em partições" diz que a chave de agrupamento é o trecho depois do último `@`, que a partição é o CRC-32 IEEE dos bytes UTF-8 módulo o número de partições, e como a âncora e a fonte dona entram na escolha. Traz exemplos.
