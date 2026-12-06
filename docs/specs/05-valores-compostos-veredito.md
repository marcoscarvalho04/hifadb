# Veredito — 05-valores-compostos

Base: spec `docs/specs/05-valores-compostos.md` e o diff `2b80233..2930234`. Avaliação por leitura do diff; a suíte não foi executada.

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
- **C13** — atendido
- **C14** — atendido

## Por quê

- **C1** — `Relacao.tipo = TEXTO` (`_TipoSimples("texto", Texto)`) aceita `Texto`; em `regras.decidir` o efeito `=` grava o próprio valor em `provisorio`, e a partição aplica via `valor_de_json`, que devolve `Texto(v)`. `test_c1_texto_aceito_e_lido` cobre aceitação e leitura.
- **C2** — `_TipoSimples.problema` devolve `("tipo", {"esperado": "texto", "recebido": nome_do_tipo(valor)})`, e `decidir` monta a recusa com a regra e esses detalhes (mais `relacao`). O teste confere `esperado == "texto"` e `recebido == "quantia(BRL)"`.
- **C3** — `pedido_vigente` passou a ser `BOOLEANO`; `Marketplace.comprar` escreve `Booleano(True)` e `reagir` escreve `Booleano(False)` no cancelamento, ambos pelo campo `vigente` com `=`. `test_c3_pedido_vigente_e_booleano` e o ajuste em `test_acordo.py::test_c12` verificam sim e depois não.
- **C4** — `INSTANTE` aceita `Instante` (ms inteiro, validado em `__post_init__`); codificação `{"t":"instante","v":ms}` ida e volta. `test_c4_instante_aceito_e_lido` cobre.
- **C5** — `TipoReferencia.problema` recusa com `tipo` quando `valor.especie != self.especie`; `especie_de("pessoa:Joao") == "pessoa"` ≠ `endereco`. Teste correspondente cobre.
- **C6** — `Particao._aplicar` agora guarda `ligacoes_da_entrada(entrada)`, que une `papeis` com `referencias(dados)`, cuja chave é o nome do campo (caminho com `.` dentro de registros). `ligacoes_de` lê esse mapa; `test_c6` confere `ligacoes["destino"] == "endereco:9"`. `Vizinhanca` também passou a usar o mesmo mapa.
- **C7** — `TipoRegistro.problema` aceita um `Registro` com exatamente os campos declarados e tipos corretos; a codificação de `registro` é recursiva e `Registro.de` normaliza a ordem, então a leitura é igual. `test_c7` compara os três campos.
- **C8** — Para campo declarado ausente, `TipoRegistro.problema` devolve `("tipo", {"campo": nome, "problema": "campo ausente"})`. `test_c8` confere `campo == "cidade"`.
- **C9** — Para campo de tipo errado, devolve `("tipo", {"campo": nome, **detalhes_internos})`, com regra externa sempre `tipo`. `test_c9` confere `campo == "numero"`.
- **C10** — `Ecossistema.registrar_tipo` levanta `ValueError` quando um efeito `+=`/`-=` aponta para relação cujo tipo não é `TipoQuantia`, antes de inserir em `self.tipos`; nenhuma escrita ocorre. `test_c10` confere a exceção e a ausência do tipo.
- **C11** — `Relacao.__post_init__` levanta `ValueError` se há invariantes e o tipo não é `TipoQuantia`, ou seja, na própria declaração. `test_c11` cobre com `TEXTO`.
- **C12** — Gravação e recuperação usam `valor_para_json`/`valor_de_json` simétricos para os seis tipos; `test_c12` cria uma `Particao` nova sobre o mesmo `caminho_registro` e compara texto, instante, booleano, referência e registro com os originais.
- **C13** — `valor_para_json` só produz objetos com `t` nas formas da tabela de `docs/formato-do-registro.md` (criado no diff), usado em `dados` e `efeitos`; registros aninhados também. `test_c13` percorre todas as entradas do arquivo, inclusive dentro de registros, e confere `t` e a forma de um booleano.
- **C14** — `Avisos._tratar` decodifica o valor do efeito com `valor_de_json`, entregando `Texto` ao inscrito. `test_c14` confere `[Texto("Mari")]`.
