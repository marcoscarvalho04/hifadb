---
titulo: API versionada no caminho
tipo: decisao
---
A API do aplicativo do produtor responde em `/api/v2/`. A versão vai no caminho, e não num cabeçalho, porque o proxy da cantina descartava cabeçalhos desconhecidos.
