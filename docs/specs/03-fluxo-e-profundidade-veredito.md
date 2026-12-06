# Veredito — 03-fluxo-e-profundidade

Base: spec `docs/specs/03-fluxo-e-profundidade.md`, código em `src/ecossistema/` (`fluxo.py`, `vizinhanca.py`, `avisos.py`, `consulta.py`) e testes `tests/test_fluxo.py`, `tests/test_consulta.py`. Execução: `pytest tests/test_fluxo.py tests/test_consulta.py`: 11 passed.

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

## Por quê

- **C1**: `Leitor.processar_pendentes` percorre `particao.registro()` em ordem, a partir da posição guardada. `test_c1_leitor_recebe_na_ordem_do_registro` compara os ids recebidos da partição do cartão com `registro_do_banco()`, na mesma ordem. Passa.
- **C2**: `Leitor.posicoes` guarda a posição por partição, e o construtor aceita `posicoes` para retomar. `test_c2_leitor_retoma_da_posicao_guardada` confirma que um leitor criado com as posições guardadas recebe exatamente os acontecimentos que ainda não tinham sido lidos, e que o conjunto não é vazio. Passa.
- **C3**: `Vizinhanca._tratar` indexa cada papel do acontecimento por entidade. A compra (`Marketplace.comprar`) escreve `pedido_criado` com `comprador: pessoa:Maria`. `test_c3_sentido_de_volta_depois_de_processar` confirma que `ligacoes_de(MARIA)` contém uma ligação do tipo `pedido_criado` depois de `processar_pendentes`. Passa.
- **C4**: a vizinhança só é atualizada em `processar_pendentes` explícito. `test_c4_escrita_legivel_antes_de_a_vizinhanca_processar` faz a compra sem processar. A vizinhança fica vazia para Maria, e `ler("limite_disponivel")` já devolve 3200. Passa.
- **C5**: `Leitor.frescor()` devolve `{"posicao", "instante"}` por partição, com o instante tirado da última entrada processada. `test_c5_marca_de_frescor` compara a marca com o tamanho do registro do banco e com o instante da última entrada. Passa.
- **C6**: `Avisos` lê os `efeitos` de cada entrada e chama os inscritos na relação com `Aviso(entidade, relacao, valor, acontecimento)`. `test_c6_inscrito_recebe_aviso_com_novo_valor` recebe exatamente `(cartao:4411, 3200 BRL)` depois da compra. Passa.
- **C7**: `por_que` usa `particao.origem_de(entidade, relacao)` e devolve a entrada do registro com esse id. `test_c7_...` obtém um acontecimento do tipo `reserva` em que o papel `cartao` é `cartao:4411`, ou seja, o acontecimento que produziu o `limite_disponivel` vigente. Passa.
- **C8**: `atravessar` faz uma busca em largura limitada a `orcamento.saltos`. `test_c8_...` mostra que, com 1 salto, `loja:Lumen` aparece e `cartao:4411` não. Com 2 saltos, o cartão aparece no salto 2. Passa.
- **C9**: quando `len(entidades) >= orcamento.entidades`, o `Resultado` sai com `interrompida=True` e `motivo="orcamento_de_entidades"`. O ponto de parada fica registrado nas `entidades` alcançadas, cada uma com o seu salto, e em `ultimo_salto_completo`. `test_c9_...` confirma `interrompida`, o `motivo` e 2 entidades. Passa.
- **C10**: a travessia descarta as ligações cuja `sensibilidade` não está entre as permitidas pelo propósito. A sensibilidade vem do tipo e fica gravada na entrada (`particao.py`). `test_c10_...` mostra que `comunidade:igreja-X`, ligada por `afiliacao_religiosa` com sensibilidade `religiao`, não aparece no propósito `atendimento` e aparece no propósito `pastoral`. Passa.
- **C11**: como a ligação filtrada nunca é atravessada, o que só se alcança por ela também fica de fora. `test_c11_...` mostra que `pessoa:Joao`, alcançável só pela igreja, não aparece no propósito `atendimento` (com 3 saltos) e aparece no propósito `pastoral`. Passa.
