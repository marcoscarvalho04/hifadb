# 22-camadas — veredito

Base: `docs/specs/22-camadas.md` e `git diff 71578a0..bc19850 -- nucleo/`. Os testes não foram executados: o veredito vem da leitura do diff.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido (com ressalva)
- **C8** — atendido (com ressalva)
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — atendido
- **C14** — atendido
- **C15** — atendido

## Porquê

- **C1**: `Opcoes` ganhou `pub frio: Option<PathBuf>`, com `None` por padrão. `Segmentos::descer` começa com `let Some(frio) = self.frio.clone() else { return Ok(0) }`. O teste `c1_sem_frio_nada_desce` confere o retorno 0 e que os 4 segmentos continuam no morno.
- **C2**: `ate = fechados.len().saturating_sub(manter)`. Só os fechados `0..ate`, os mais antigos, são copiados para o frio e apagados do morno. O teste `c2` confere que sobra só `00…16.jsonl` no morno e que há 3 no frio.
- **C3**: `descer` percorre apenas `self.fechados`. O aberto (`p0.jsonl`, que fica em `aberto`) não está nessa lista. O teste `c3` usa `manter = 0` e confere que `p0.jsonl` continua no lugar e que `total()` vale 23.
- **C4**: o frio recebe os `bytes` lidos do morno por `gravar_atomicamente`. Depois o código relê o destino e compara o crc32. O teste `c4` compara os bytes byte a byte.
- **C5**: `caminho_do_fechado` escolhe a pasta pelo campo `Fechado::frio`. `ler_indice` e `entrada` usam esse caminho, e o índice desce junto com o segmento. O teste `c5` compara a entrada 3 antes e depois de descer.
- **C6**: `trecho` resolve cada fechado por `caminho_do_fechado`, seja ele frio ou morno. O teste `c6` usa `manter = 2` e compara a sequência inteira de 23 entradas.
- **C7**: o teste chama `ler_em`, não `valor_em`, e o diff não mostra se `ler_em` passa pelo registro. Todas as leituras de fechados em `segmentos.rs` passam por `caminho_do_fechado`. O teste confere `limite(3)` no instante da terceira entrada, antes e depois de descer com `manter = 0`.
- **C8**: o código do `Leitor` não está no diff. As leituras do registro que aparecem no diff (`trecho` e a leitura desde uma posição) passam pelo caminho com camada. O teste `c8` confere que os ids do banco saem na mesma ordem de `trecho`.
- **C9**: `contar_frio` só incrementa quando `fechado.frio` é verdadeiro, e é chamado antes de cada abertura de segmento ou de índice fechado. O teste `c9` lê as posições 17 e 22, que estão no morno, sem o contador mudar, e depois lê a posição 2, no frio, e o contador sobe.
- **C10**: a escrita só usa o aberto e `self.base`, e nenhum caminho de escrita do diff toca `self.frio`. O teste `c10` renomeia o diretório frio e confirma que a escrita é aceita.
- **C11**: o diff não liga `ler` ao frio. O teste `c11` lê o estado vigente com o frio fora do ar e recebe `limite(23)`.
- **C12**: `fechado_com` acha o fechado marcado como frio. Esteja o índice no cache ou não, `File::open` (ou `indice_ou_reconstruir`) no caminho frio ausente falha, e o `?` propaga o `Err`. Não sai `None`. O teste `c12` confere `is_err()`.
- **C13**: `Segmentos::abrir` lista morno e frio e marca a camada de cada um. A quantidade de cada fechado frio sai do índice que desceu junto. O teste `c13` reabre e confere `total() == 23`, a sequência inteira e a entrada 1.
- **C14**: ao abrir, todo nome presente nos dois lugares tem o morno e o índice morno apagados, e só a versão fria entra em `nomes`. O teste `c14` recria o morno de `00…06`, reabre e confere a sequência e o morno apagado.
- **C15**: a segunda chamada pula os fechados com `frio == true` (`continue`) e devolve 0. O teste `c15` confere 3 e depois 0.

## Observações fora dos critérios

- Contrato, "se a conferência falha, nada é apagado": nessa chamada de fato nada é apagado. Mas o índice e o segmento frios que não conferiram ficam no frio. Na abertura seguinte, a regra do C14 trata o segmento como se estivesse nos dois lugares e apaga o morno conferido, ficando com a cópia que não conferiu.
- Se o ecossistema for aberto com o diretório frio indisponível, `nomes_de_segmentos` devolve uma lista vazia sem erro. Os segmentos frios somem de `fechados` sem aviso. Nenhum critério cobre reabrir com o frio fora do ar.

## Execução como prova (ROTEIRO, decisão 5)

Depois deste veredito, os dois problemas que ele apontou fora dos critérios foram fechados:

1. Uma cópia fria que não confere é apagada do frio antes do erro. Assim, ao reabrir, ela não se passa por descida interrompida. Esse caminho não tem teste, porque provocar a falha de conferência exigiria injetar defeito no disco.
2. Abrir com o frio inacessível falha, em vez de perder entradas. Isso vale quando o primeiro fechado não começa em 1 e quando o segmento aberto não continua os fechados (teste `reabrir_com_o_frio_fora_do_ar_falha_em_vez_de_perder_entradas`).

Quanto às ressalvas: `ler_em` chama `Segmentos::valor_em` quando o valor vigente é posterior ao instante (C7), e o `Leitor` lê por `trecho` (C8).

`cargo test -p nucleo --test camadas`: `test result: ok. 16 passed; 0 failed`. Workspace inteiro: nenhuma falha. `cargo clippy --workspace --all-targets -- -D warnings`: limpo. `uv run pytest -q`: 72 passed.
