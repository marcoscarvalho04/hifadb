---
titulo: Banco de dados do Vindima
tipo: decisao
---
Escolhemos PostgreSQL 16 para o Vindima, no servidor da cantina. O banco escuta na porta 6543, e não na 5432, porque a 5432 já é usada pelo sistema contábil antigo da cooperativa, que roda na mesma máquina.

O esquema principal se chama `vindima` e cada safra ganha uma partição da tabela `entregas`.
