---
titulo: Fuso horário nas pesagens noturnas
tipo: armadilha
---
O servidor roda em UTC e a balança marca a hora local. As cargas pesadas depois das 21h apareciam com a data do dia seguinte. A correção, em `ingestao/relogio.py`, converte a hora da balança para UTC na entrada, antes de gravar.
