# Sentido no binário: tempo de vetorização (spec 65, C13)

O critério: vetorizar 100 textos de 200 caracteres leva menos de 10 s na máquina de desenvolvimento.

Teste: `sentido::testes::c13_cem_textos_em_menos_de_dez_segundos`, com
`MEMORIA_MODELO=<pasta do modelo> cargo test -p memoria --features sentido --offline -- --nocapture`. Modelo
`intfloat/multilingual-e5-small` já carregado e aquecido. Os 100 textos vão em pedidos de 8, como a thread dos
vetores os manda. Threads padrão (metade dos núcleos), com prioridade reduzida. Perfil de teste, com o candle, o gemm e
o tokenizers otimizados (`opt-level = 3` no `Cargo.toml` do workspace). Os testes com o modelo rodam um de cada vez.

## Máquina de desenvolvimento

AMD Ryzen 7 5700G (8 núcleos, 16 threads), 47 GB de RAM, Windows 11 Pro. 8 threads.

| Execução | Tempo |
|---|---|
| 1 | 3,31 s |
| 2 | 3,19 s |
| 3 | 2,99 s |
| 4 | 3,17 s |

Com `CANDLE_NUM_THREADS` em 1, o conjunto próprio do candle para as operações elemento a elemento fica sem threads.
Assim, o mesmo teste levou 8,7 s a 9,1 s. Por isso esse conjunto continua ligado, e as threads dele têm a prioridade
reduzida.

## Mac

Tempo no Mac: _a medir_ (só o humano mede lá).
