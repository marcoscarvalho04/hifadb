# Veredito — 42-carga-da-camara

Base: spec `docs/specs/42-carga-da-camara.md` e o diff `8a57ceb..c23a496`. Nada foi executado: o veredito sai da leitura
do diff, incluindo os testes (`tests/test_camara.py`, `nucleo/tests/exemplo_camara.rs`) e a medição registrada.

- **C1** — atendido
- **C2** — atendido
- **C3** — atendido
- **C4** — atendido
- **C5** — atendido
- **C6** — atendido
- **C7** — atendido
- **C8** — não atendido
- **C9** — atendido
- **C10** — atendido
- **C11** — atendido
- **C12** — atendido
- **C13** — atendido

## Por quê

**C1.** `exemplos/camara/dominio.json` declara `cadastro`, `legislativo` e `despesas` em `fontes`.
`nucleo/tests/exemplo_camara.rs` abre o arquivo com `Dominio::carregar` e verifica as três chaves. A medição registra
420579 aceitas e 0 recusadas num nó configurado com esse domínio, o que só acontece se ele abriu.

**C2.** `baixar.enderecos(ano)` lista sete arquivos: votações, objetos, votos, orientações, autorias, `deputados.json` e
`Ano-<ano>.json.zip`, este último extraído para `Ano-<ano>.json`. O destino é `dados/camara/<ano>/`, com 2024 por
padrão. O `.gitignore` ganhou a linha `dados/`, e `test_c2` verifica as duas coisas.

**C3.** Todo deputado que aparece em `votacoesVotos` gera `deputado_registrado` com papel `deputado:<id>`. Os efeitos
gravam `nome` e `uf`. O `partido` vem do efeito de `filiacao`, como `{"t":"referencia","v":"partido:<sigla>"}`.
`test_c3` lê os três valores por `/ler`.

**C4.** `voto_registrado` tem os papéis `votacao` e `deputado`, além de `partido`. `test_c4` faz `/atravessar` a partir
de `votacao:2432975-44` com `saltos: 1` e verifica que todos os deputados que votaram nela estão entre as entidades
alcançadas.

**C5.** Os votos são ordenados por `dataHoraVoto`. Sai uma `filiacao` (fonte `cadastro`) toda vez que a sigla muda em
relação ao voto anterior do mesmo deputado, com a data do voto na sigla nova. O efeito `=` sobre `partido`, escrito
nessa ordem e ancorado no deputado, deixa como vigente a sigla do último voto. `test_c5` cobre PL → NOVO, a data do
primeiro voto no NOVO e o `partido` lido igual a `partido:NOVO`. O primeiro voto de cada deputado também gera uma
`filiacao`, a sigla inicial; isso vai além do que o critério pede, mas não o contradiz.

**C6.** `despesa_declarada` tem os papéis `deputado` e `fornecedor` e o efeito `total_de_despesas += valor`. O
`valor` é `brl(centavos(valorLiquido))`. `test_c6` compara o valor lido por `/ler` com a soma do `valorLiquido` do
recorte, em centavos. Um ponto que o recorte não verifica: a chave de idempotência é o SHA-1 da linha inteira. Se o
arquivo completo tiver duas linhas idênticas, elas viram uma só despesa, e o total fica abaixo da soma.

**C7.** Uma linha cujo `nomeParlamentar` normalizado não casa com a legislatura 57 de `deputados.json` é pulada e
contada em `despesas_sem_deputado`, por nome. `carregar.main` imprime o total e os nomes. `test_c7` verifica a contagem
e que nada com "LIDERAN" entra. A medição lista as lideranças, "Marcelo Ramos" e "Yury do Paredão".

**C8.** A parte central se cumpre: nenhum CPF em claro entra no ecossistema nem no SQLite. O fornecedor com 11 dígitos
vira `fornecedor:pf:<nome>`, e `test_c8` procura os CPFs crus e formatados no texto dos acontecimentos e no dump do
SQLite sem achar nenhum. Duas cláusulas, porém, não se cumprem como estão escritas:
- "o CPF do deputado não é lido": em `fontes.montar`, a chave da despesa é
  `hashlib.sha1(json.dumps(r, sort_keys=True, ...))` sobre a linha inteira `r`. A linha inclui os campos `cpf` (do
  deputado) e `cnpjCPF` (do fornecedor pessoa física). O CPF é lido e entra no cálculo da chave gravada no
  ecossistema, mesmo que só como hash.
- `fornecedor:pf:<nome normalizado>`: o contrato técnico define a normalização como "sem acento, maiúsculo". O
  identificador usa `normalizar(nome).lower().replace(' ', '_')`, ou seja, minúsculo e com sublinhados.

**C9.** Toda proposição em `votacoesObjetos` de uma votação nominal vira `proposicao:<id>`. O `proposicao_apresentada`
dela grava `sigla` (do campo `titulo`) e `ementa`. O `objeto_votado` a liga à votação, e o `autoria` a liga aos
deputados autores que estão em `proposicoesAutores-2024.json`, ou seja, as proposições apresentadas em 2024.
`test_c9` lê `sigla` e `ementa` e atravessa até uma votação e até o autor. O formato `PL 2597/2024` depende do
conteúdo de `titulo`; o teste só confirma que o campo não está vazio.

**C10.** O voto, a votação, a despesa e a filiação gravam `data` como `{"t":"instante","v":<ms>}`. O valor é calculado
pela hora de Brasília convertida para UTC. Uma despesa sem `dataEmissao` recebe o primeiro dia do mês dela. `test_c10`
verifica o tipo nos quatro e o ano 2024 no voto.

**C11.** `carregar.carregar` envia `POST /lote` em lotes de até 700 kB. Cada acontecimento leva uma `chave` derivada
da origem: id da API, par votação/deputado, hash da linha da despesa. `test_c11` carrega de novo sobre o mesmo nó e
verifica três coisas: nenhuma recusa, o `total_de_despesas` inalterado e todas as chaves únicas.

**C12.** `sqlite.py` gera `dados/camara/camara.sqlite` a partir dos acontecimentos de `fontes.montar`, os mesmos que o
carregador escreve. Por isso as junções e exclusões são as mesmas. `test_c12` confere as contagens de votos, despesas
e deputados contra `carga.contagem()` e confere o partido atual.

**C13.** `docs/medicoes/2026-12-08-camara.md` traz:
- acontecimentos por tipo, com total de 420579;
- tempo de escrita de 14.7 s;
- vazão de 28543 escritas/s;
- alcance dos leitores 0.6 s depois do último lote.

O tempo registrado é o da escrita pela porta; não inclui a leitura e a montagem dos arquivos.

## Execução como prova (ROTEIRO, decisão 5)

- `uv run pytest tests/test_camara.py`: 14 passaram, contra um nó real da porta carregado com o recorte de
  `tests/dados/camara/` (inclusive `c8_cpf_do_deputado_nao_entra_nem_na_chave` e `c6_linhas_iguais_sao_duas_despesas`,
  acrescentados depois deste veredito).
- Depois do veredito, a chave da despesa passou a ser o resumo da linha **sem** `cpf`, `cnpjCPF` e `passageiro`, mais a
  ordem da linha entre as iguais; o fornecedor pessoa física passou a `fornecedor:pf:<normalizar(nome)>`, sem acento e
  maiúsculo, como o contrato técnico diz. O `cnpjCPF` ainda é lido para separar pessoa jurídica de física, e só o
  CNPJ é gravado.
- Carga completa num ecossistema vazio: 420.579 aceitas, 0 recusadas, 15,8 s de escrita, leitores em dia 0,5 s depois
  ([2026-12-08-camara.md](../medicoes/2026-12-08-camara.md)). O SQLite tem 581 deputados, 116.400 votos e 231.856
  despesas, as mesmas contagens da carga. O total de despesas de `deputado:204379` é igual nos dois (R$ 573.533,86).
