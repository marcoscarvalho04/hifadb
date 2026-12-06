# 20-cofre-e-esquecimento

## Intenção
O conteúdo pessoal sai do grafo e vai para o cofre do titular, cifrado com uma chave por finalidade. No grafo fica só a referência. Esquecer um titular é destruir chaves: o conteúdo fica ilegível em todos os lugares ao mesmo tempo, e o registro continua estruturalmente intacto. O que foi derivado é achado pela linhagem: entendimentos sobre o titular são descartados, e quem foi avisado sobre ele recebe aviso de esquecimento (MANIFESTO P1, P23; MODELO 11; ARQUITETURA 9.2; ROTEIRO, decisão 2).

## Depende de
19-inferencia-barata

## Critérios
- [ ] **C1** `[arquitetura]` — O cofre é o crate `cofre/` do workspace, e o `nucleo/Cargo.toml` continua com as mesmas três dependências.
- [ ] **C2** `[seguranca]` — `guardar(titular, finalidade, texto)` devolve a referência opaca `cofre:<titular>/<n>`, e nenhum arquivo do cofre contém o texto em claro.
- [ ] **C3** `[dominio]` — Enquanto a chave da finalidade existe, `ler(referencia)` devolve o texto guardado.
- [ ] **C4** `[seguranca]` — Uma relação declarada `"pessoal": true` recusa valor que não seja referência do cofre (regra `conteudo_pessoal_fora_do_cofre`) e aceita uma referência.
- [ ] **C5** `[dominio]` — Depois de esquecer a finalidade `marketing` de um titular, o conteúdo dele dessa finalidade fica ilegível, e o de `obrigacao_fiscal` continua legível.
- [ ] **C6** `[persistencia]` — Esquecer não apaga nada do registro: as entradas continuam lá, com as referências.
- [ ] **C7** `[persistencia]` — Depois de reabrir o cofre, a chave destruída continua destruída, e o arquivo de chaves não guarda mais os bytes dela.
- [ ] **C8** `[seguranca]` — Um conteúdo cifrado adulterado no disco falha a autenticação: `ler` devolve erro, e não texto errado.
- [ ] **C9** `[dominio]` — O tipo `titular_esquecido` tem só o papel `titular` e os dados `finalidades` e `base`, e uma escrita dele com qualquer outro dado é recusada.
- [ ] **C10** `[dominio]` — Escrito um `titular_esquecido`, o leitor `esquecimento` destrói as chaves das finalidades listadas.
- [ ] **C11** `[dominio]` — `Esquecedor::vencer` destrói as chaves com validade vencida e escreve um `titular_esquecido` com base `retencao_vencida`.
- [ ] **C12** `[dominio]` — Depois de o inferidor processar um `titular_esquecido`, os entendimentos que têm o titular como `a` ou `b` ficam `descartado`, e `mesma_que` não o agrupa mais.
- [ ] **C13** `[dominio]` — Depois de os avisos processarem um `titular_esquecido`, cada inscrito que já recebeu aviso sobre o titular recebe um aviso com relação `esquecimento`.
- [ ] **C14** `[seguranca]` — Um titular fora de `[a-z0-9:_-]` é recusado pelo cofre.
- [ ] **C15** `[persistencia]` — Reprocessar o fluxo não duplica o aviso de esquecimento, nem escreve um segundo `titular_esquecido` pelo mesmo vencimento.

## Contrato técnico
- Cifra: XChaCha20-Poly1305 (crate `chacha20poly1305` 0.10, RustCrypto), com chave de 256 bits gerada pelo sistema operacional e nonce aleatório de 192 bits. Os dados associados são `<titular>|<referencia>|<finalidade>`, de modo que um conteúdo não pode ser trocado de lugar.
- Disco: `<diretório>/cofre/<titular codificado>/chaves.json` é o guardião, com finalidade, chave e validade, gravado por troca atômica. `conteudo.jsonl` guarda referência, finalidade, nonce e cifrado. O titular codificado troca `:` por `_3a` e é validado antes.
- Domínio: `pessoal` na relação. Quando alguma relação é pessoal, o domínio ganha o tipo `titular_esquecido`, da fonte `cofre`, autores `sistema:cofre`, sem efeitos, e com `dados_permitidos` `finalidades` e `base`. Um tipo com `dados_permitidos` recusa dado fora da lista (regra `dado_nao_permitido`).
- `cofre/src/esquecedor.rs`: leitor `esquecimento`; o vencimento escreve com chave `<titular>/vencimento/<finalidade>`.

## Fora de escopo
- Guardião de chaves em hardware dedicado: aqui o guardião é um arquivo por titular. Perder o arquivo é esquecer sem querer (MODELO 11.6).
- Esquecimento estrutural (reduzir precisão, cortar ligações não essenciais) e anonimização de afirmações de terceiros: ficam para depois desta etapa.
- Rotas da porta para o cofre.

## Plano
1. `nucleo/src/dominio.rs` e `nucleo/src/regras.rs`: `pessoal`, `dados_permitidos` e `titular_esquecido` (C4, C9).
2. `nucleo/src/inferencia.rs` e `nucleo/src/avisos.rs`: reação a `titular_esquecido` (C12, C13, C15).
3. `cofre/src/lib.rs`: guardar, ler, esquecer, validade, codificação do titular (C1–C3, C5–C8, C14).
4. `cofre/src/esquecedor.rs`: leitor e vencimento (C10, C11, C15).
5. `cofre/tests/cofre.rs`.

## Perguntas em aberto
