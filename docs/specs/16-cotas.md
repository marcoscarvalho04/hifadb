# 16-cotas

## Intenção
Uma entidade quente de estado somável pode ter o estado dividido em cotas, cada uma decidida por outra partição sem falar com as demais. O invariante continua valendo para o total, e uma cota esgotada recebe repasse de outra por compromisso interno (ARQUITETURA 3.6).

## Depende de
14-compromisso-interno

## Critérios
- [ ] **C1** `[dominio]` — Uma relação declara `"cotas": N`; com tipo que não é quantia ou com invariante diferente de `>= 0`, o domínio falha ao carregar.
- [ ] **C2** `[dominio]` — Uma relação com cotas ganha, ao carregar, os tipos `repasse_de_<relacao>` e `recebimento_de_<relacao>`, ligados por pedido (spec 14).
- [ ] **C3** `[dominio]` — As N cotas de uma entidade caem em N partições diferentes quando a fonte tem pelo menos N partições, e a primeira cota é a própria entidade.
- [ ] **C4** `[dominio]` — Sem divisão, `cotas::total` de uma entidade é igual a `ler` dela.
- [ ] **C5** `[dominio]` — Depois de `cotas::dividir` e do encaminhador, a soma das cotas é igual ao valor anterior à divisão.
- [ ] **C6** `[dominio]` — Depois de `cotas::dividir` e do encaminhador, nenhuma cota difere de outra em mais que N-1 unidades da quantia.
- [ ] **C7** `[seguranca]` — Entre o repasse aceito e o recebimento, o total lido nunca é maior que o valor de antes.
- [ ] **C8** `[dominio]` — `cotas::escrever` com saldo na primeira cota tentada muda só essa cota.
- [ ] **C9** `[dominio]` — `cotas::escrever` numa cota esgotada é aceito por outra cota com saldo.
- [ ] **C10** `[seguranca]` — `cotas::escrever` sem nenhuma cota com saldo suficiente devolve a recusa do invariante, e nenhuma cota fica negativa.
- [ ] **C11** `[dominio]` — Um repasse maior que o saldo da cota de origem é recusado pela partição dela, e nada é recebido.
- [ ] **C12** `[dominio]` — Depois de `cotas::repor(minimo)` e do encaminhador, uma cota abaixo de `minimo` recebeu repasse da cota mais cheia, e o total não mudou.
- [ ] **C13** `[dominio]` — Depois de `cotas::juntar` e do encaminhador, a entidade tem o total, e as demais cotas estão em zero.
- [ ] **C14** `[performance]` — Com 4 cotas em 4 partições, escrever_lote de 4.000 débitos distribuídos pelas cotas sincroniza uma vez por partição tocada, e não uma vez por escrita.
- [ ] **C15** `[dominio]` — Repetir `cotas::escrever` com a mesma chave depois de aceita devolve a mesma decisão e não debita outra cota.

## Contrato técnico
- Nome das cotas: a cota 0 é a entidade. A cota i, de 1 a N-1, é o primeiro `<entidade>#<j>` com j = 1, 2, … cuja partição ainda não foi usada pelas cotas anteriores; se as partições acabarem, aceita a primeira livre de nome. O nome é determinístico para (entidade, N, partições da fonte).
- `repasse_de_<r>`: papéis `de` e `para`, âncora `de`, efeito `de -= quantidade`. Pede `recebimento_de_<r>`, que tem âncora `para` e efeito `para += quantidade`. Os dois têm autores `sistema:cotas` e `fonte:<dona>`, e o propósito é `repassar_cota`.
- `cotas::escrever(eco, acontecimento, papel, relacao)` troca a entidade do papel pela cota. Tenta a partir de uma cota escolhida pela chave de idempotência, ou pela primeira, e segue a ordem circular até uma aceitar. Recusas que não são de invariante voltam na hora.
- Antes de tentar, `cotas::escrever` procura a chave nas cotas (`Particao::decisao_lembrada`): idempotência entre partições sem estado novo.
- `nucleo/src/cotas.rs`; sem estado próprio: as cotas e o total vêm do estado das partições.

## Fora de escopo
- Ligar a divisão automaticamente por medição de contenção: `dividir` e `juntar` são chamados por quem opera.
- Total como estado mantido num leitor: o total é a soma lida das N cotas, e N é pequeno.

## Plano
1. `nucleo/src/dominio.rs`: `cotas` na relação, validação, tipos de repasse (C1, C2).
2. `nucleo/src/cotas.rs`: nomes, total, dividir, escrever, repor, juntar (C3–C13, C15).
3. `nucleo/tests/cotas.rs`, com um domínio de estoque em 4 partições (C1–C15).

## Perguntas em aberto
