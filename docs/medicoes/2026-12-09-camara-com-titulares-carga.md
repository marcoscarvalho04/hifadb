# Carga dos dados abertos da Câmara (2024) — 2026-12-09

Gerado por `python exemplos/camara/carregar.py --medir` (spec 42), contra um nó local (`exemplos/camara/no.json`, release), com o ecossistema vazio no início.

| Tipo | Acontecimentos |
|---|---|
| `autoria` | 10479 |
| `deputado_registrado` | 581 |
| `despesa_declarada` | 231856 |
| `filiacao` | 584 |
| `fornecedor_registrado` | 22162 |
| `objeto_votado` | 26830 |
| `orientacao_registrada` | 4354 |
| `pessoa_fornecedora_registrada` | 211 |
| `proposicao_apresentada` | 6672 |
| `votacao_realizada` | 448 |
| `voto_registrado` | 116400 |
| **Total** | **420577** |

Aceitas: 420577; recusadas: 0. Tempo de escrita: 29.1 s, **14472 escritas/s**, em lotes de até 700 kB por uma conexão. Os leitores do fluxo (vizinhança, avisos, encaminhador) alcançaram a escrita 1.0 s depois do último lote.

Despesas de parlamentares sem deputado correspondente, fora da carga:

- LIDERANÇA DO GOVERNO NA CÂMARA: 309
- LIDERANÇA DO PDT: 65
- LIDERANÇA DO PODEMOS: 41
- LIDERANÇA DO PRD: 2
- LIDERANÇA DO PROGRESSISTAS: 11
- LIDERANÇA DO PSD: 66
- LIDERANÇA DO PSDB: 48
- LIDERANÇA DO PSOL: 30
- LIDERANÇA DO PT: 215
- LIDERANÇA DO REPUBLICANOS: 35
- LIDERANÇA DO SOLIDARIEDADE: 45
- LIDERANÇA DO UNIÃO BRASIL: 36
- Marcelo Ramos: 1
- Yury do Paredão: 166
