# Veredito — 02-compromisso-e-acordo

Base: `src/ecossistema/compromisso.py`, `src/ecossistema/cartorio.py`, `tests/test_compromisso.py`, `tests/test_acordo.py`, `tests/conftest.py`. `pytest tests/test_compromisso.py tests/test_acordo.py` com 14 testes, todos passando.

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

## Porquê

- **C1**: o tipo `reserva` tem o efeito `limite_comprometido += valor` no cartão. `test_c1_reserva_compromete_o_valor` compra 1800 BRL e lê `limite_comprometido == brl(1800)`. Passa.
- **C2**: o tipo `captura` tem os efeitos `limite_comprometido -= valor` e `limite_utilizado += valor`. `test_c2_captura_move_comprometido_para_utilizado` confere 0 e 1800 BRL. Passa.
- **C3**: entre os efeitos de `captura` não há nenhum sobre `limite_disponivel`. `test_c3_captura_nao_altera_disponivel` compara o valor antes e depois da captura. Passa.
- **C4**: `reserva` declara `prazo_campo="prazo"` e `ao_vencer="expiracao"`, e `expiracao` aplica `limite_disponivel += valor`. `test_c4_...` vê 3200 BRL depois da reserva e 5000 BRL (o valor de emissão, anterior à reserva) depois de avançar o relógio para além de sete dias e chamar `processar_prazos()`. Passa.
- **C5**: `Particao._agendar_prazo` cria o acontecimento vencido com `autor=f"fonte:{self.fonte}"`, e a permissão de `expiracao` só aceita `fonte:banco`. `test_c5_expiracao_e_acontecimento_da_propria_fonte` acha exatamente uma entrada `expiracao` no registro do banco, com autor `fonte:banco`. Também há um teste que mostra que, antes do prazo, nada expira. Passam.
- **C6**: depois da expiração, `reserva_aberta` da reserva vale 0. Uma captura deixaria esse valor negativo, o que viola o invariante `reserva_aberta_nunca_negativo`. `test_c6_...` confirma que a captura é recusada por essa regra. Passa.
- **C7**: `Cartorio.situacao` devolve `confirmado` quando os passos `reserva`, `pedido` e `captura` foram testemunhados e todos foram aceitos. `test_c7_...` obtém `CONFIRMADO` depois da captura. Passa.
- **C8**: quando a reserva é recusada, `Marketplace.comprar` para antes de criar o pedido, e um passo recusado leva a `desfeito`. `test_c8_...` usa 9000 BRL, acima do limite, e confere `DESFEITO` e `pedido_vigente` igual a `None`. Passa.
- **C9**: com reserva e pedido aceitos e sem captura, nenhuma das condições de `desfeito` ou `confirmado` vale, e a situação fica `em_andamento`. `test_c9_...` confirma. Passa.
- **C10**: `Banco.reservar` usa `chave=f"{acordo}/reserva"`, e `Particao.escrever` devolve a decisão já registrada quando recebe uma chave repetida. `test_c10_...` reserva duas vezes e acha uma única entrada `reserva` e `limite_comprometido` de 100 BRL. Passa.
- **C11**: os autores possíveis no banco são `sistema:emissor`, `sistema:autorizador` e `fonte:banco`. O marketplace escreve como `sistema:checkout`, e só em tipos da fonte `marketplace`. O cartório não escreve em nenhuma partição. `test_c11_...` percorre todas as partições do banco depois de uma captura, uma reserva e uma expiração, e verifica que os autores pertencem a `{EMISSOR, AUTORIZADOR, BANCO}`. Passa.
- **C12**: `Cartorio._reserva_expirou` lê a `expiracao` no registro do banco e devolve `desfeito`. `Marketplace.reagir` então grava um `cancelamento`, que faz `pedido_vigente = 0`. `test_c12_...` confirma a situação `DESFEITO`, um cancelamento aceito, `pedido_vigente` igual a 0 e a entrada `cancelamento` no registro do marketplace. Passa.
