---
titulo: Fila de mensagens entre balança e servidor
tipo: decisao
---
As leituras da balança chegam ao servidor pelo NATS JetStream, e não pelo RabbitMQ, que pedia memória demais para a máquina da cantina. O assunto em que o coletor publica cada pesagem é `balanca.pesagem.v2`; o `v1` foi abandonado quando passamos a mandar a tara junto.
