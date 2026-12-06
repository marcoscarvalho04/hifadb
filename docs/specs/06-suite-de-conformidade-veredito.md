# Veredito — 06-suite-de-conformidade

Base: `docs/specs/06-suite-de-conformidade.md` (versão atual no disco) contra o diff `2930234..ca70bc3`. Este veredito vem só da leitura: os testes não foram executados.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — não atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — atendido

## Porquê

**C1.** `registrar_dominio` agora só chama `carregar_dominio(eco, DOMINIO_DA_COMPRA)`, e `DOMINIO_DA_COMPRA` aponta para `conformidade/dominios/compra.json`. O import de `.modelo` em `compromisso.py` passou a ser só `Acontecimento, Decisao, Quantia`. Todas as construções de `Relacao(...)` e `TipoDeAcontecimento(...)` foram removidas. Sem esses imports, o módulo não tem como construir nenhum dos dois.

**C2.** `tests/test_conformidade.py::test_cenario` usa `@pytest.mark.parametrize` sobre `sorted((RAIZ / "cenarios").glob("*.json"))` com `ids=[c.name for c in CENARIOS]`. Isso gera um teste por arquivo, identificado pelo nome do arquivo.

**C3.** `Executor.executar` lança `Divergencia` com a mensagem `f"{self.nome} passo {indice} ({operacao}): esperado {...!r}, obtido {...!r}"`. A mensagem traz o nome do arquivo, o índice do passo, o esperado e o obtido. `test_c3_divergencia_nomeia_cenario_passo_esperado_e_obtido` confere os quatro com a fixture `tests/fixtures/cenario-divergente.json`.

**C4.** Conferi cada um dos 34 identificadores de `conformidade/cobertura.json` contra os campos `cobre` dos cenários:
- 01.C1–C12 e C14 estão em `01-nucleo.json`.
- 01.C13 está em `01-particoes.json`.
- 02.C1–C6, 02.C10 e 05.C3 estão em `02-compromisso.json`.
- 05.C1, C2 e C4–C13 estão em `05-valores.json`.

Todos aparecem em pelo menos um passo. O teste `test_c4_todo_criterio_exigido_e_coberto` faz essa mesma checagem.

**C5.** O critério, na versão atual da spec, exige 01.C1–C14, 02.C1–C6, 02.C10, 05.C1–C13 **e 07.C5–C6**. O `conformidade/cobertura.json` do diff não lista 07.C5 nem 07.C6. O teste `test_c5_cobertura_lista_os_criterios_de_nucleo` fixa exatamente a lista antiga, sem os da spec 07. A spec gravada no próprio commit ca70bc3 ainda tinha o texto anterior, sem 07. O diff atende aquela versão, mas não a atual.

**C6.** `_reiniciar` troca `self.eco` por um `Ecossistema` novo. Esse ecossistema é criado com o mesmo diretório, a partição e o domínio carregado do arquivo JSON, sem nada passado do objeto anterior. O relógio continua, mas ele é do cenário, não do ecossistema. Há duas checagens:
- `test_c6_reiniciar_usa_so_os_arquivos_do_diretorio` confere que o objeto é outro, que `particoes()` está vazio antes de ler o disco e que a leitura depois de reiniciar dá o mesmo valor de antes.
- Os cenários `01-nucleo.json` (01.C10) e `05-valores.json` (05.C12) leem valores logo após `reiniciar`.

**C7.** O relógio do cenário é determinístico: começa em 0, soma 1 a cada leitura e `avancar` soma n. `test_c7_mesmo_cenario_produz_os_mesmos_registros` roda cada cenário em dois diretórios. Depois compara, arquivo por arquivo, todas as entradas `.jsonl` já decodificadas, ids e instantes inclusive, e confere que existe algum registro.

**C8.** `conformidade/LEIAME.md` cobre os três pontos:
- Os passos: a seção "Cenário" tem a tabela das operações, os campos `espera`, `guardar`, `cobre` e `nota`, e as regras de comparação.
- O relógio do cenário: tem seção própria, com início em 0, +1 por leitura, `avancar n`, e o relógio lido uma vez por escrita aceita e uma vez por `processar_prazos`.
- A divisão em partições: tem seção própria, com a chave de agrupamento depois do último `@`, CRC-32 IEEE dos bytes UTF-8 módulo o número de partições, exemplos e o caminho dos arquivos.
