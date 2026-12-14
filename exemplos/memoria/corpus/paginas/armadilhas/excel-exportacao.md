---
titulo: Exportação para Excel corrompe acentos
tipo: armadilha
---
O CSV exportado aparecia com acentos trocados ao ser aberto no Excel. A exportação agora grava em `utf-8-sig`, com a marca de ordem de bytes no começo.
