# 17-avisos

## Intenção
Um participante se inscreve num significado, ou seja, numa relação, de qualquer entidade ou de uma só, e recebe as mudanças dela como avisos numerados. Os avisos são entregues por um leitor do fluxo, depois da escrita e sem atrasá-la, filtrados pelo propósito da inscrição. Quem precisa de uma mudança não pergunta de novo se ela aconteceu: lê a partir da última posição que já leu (MANIFESTO P14, P18; MODELO 9.2).

## Depende de
11-fluxo-de-mudancas

## Critérios
- [ ] **C1** `[dominio]` — Depois de `inscrever`, uma escrita aceita que muda a relação inscrita, em qualquer entidade, gera um aviso para o inscrito quando o leitor `avisos` processa.
- [ ] **C2** `[dominio]` — Uma inscrição restrita a uma entidade não recebe aviso de mudança da mesma relação em outra entidade.
- [ ] **C3** `[dominio]` — Uma mudança só em relação não inscrita não gera aviso.
- [ ] **C4** `[dominio]` — O aviso traz o id, o tipo e o instante do acontecimento, a entidade, a relação e o valor novo.
- [ ] **C5** `[dominio]` — A escrita é aceita e legível antes de o leitor processar, e até lá o inscrito não tem aviso.
- [ ] **C6** `[dominio]` — Os avisos de um inscrito são numerados a partir de 0, sem lacuna; `receber(nome, desde, maximo)` devolve até `maximo` avisos com posição ≥ `desde`, em ordem.
- [ ] **C7** `[persistencia]` — Reprocessar o mesmo trecho do fluxo (queda antes de gravar a posição) não duplica avisos.
- [ ] **C8** `[persistencia]` — Depois de reabrir, as inscrições continuam valendo e `receber` devolve os mesmos avisos.
- [ ] **C9** `[seguranca]` — Uma mudança de sensibilidade que o propósito da inscrição não alcança não gera aviso.
- [ ] **C10** `[seguranca]` — Inscrever com propósito não declarado no domínio é recusado.
- [ ] **C11** `[seguranca]` — Um nome de inscrito fora de `[a-z0-9_-]` é recusado.
- [ ] **C12** `[dominio]` — Depois de `desinscrever`, novas mudanças não geram aviso, e os avisos já entregues continuam legíveis.
- [ ] **C13** `[persistencia]` — Uma linha final cortada por queda no arquivo de avisos é descartada ao abrir; o aviso é entregue de novo, com a mesma posição.
- [ ] **C14** `[persistencia]` — A posição do leitor só é gravada depois de os avisos do trecho estarem sincronizados com o disco.
- [ ] **C15** `[dominio]` — Inscrever numa relação que o domínio não declara é recusado.

## Contrato técnico
- `nucleo/src/avisos.rs`, com o leitor do fluxo `avisos`. As inscrições ficam em `<diretório>/avisos/inscricoes.json`, gravadas por troca atômica, e os avisos de cada inscrito em `<diretório>/avisos/<nome>.jsonl`, um por linha.
- `Inscricao { relacao, entidade: Option, proposito }`. O nome identifica o inscrito: inscrever de novo com o mesmo nome troca a inscrição.
- Um aviso vale para as inscrições existentes quando o leitor processa a entrada. Não há avisos retroativos.
- O que entra no aviso vem de `Entrada::efeitos`, um aviso por efeito que casa com a inscrição. A sensibilidade é a do acontecimento, com a mesma regra da consulta (spec 13).
- Sem duplicar: (acontecimento, entidade, relação) já presente no arquivo do inscrito é pulado ao reprocessar, como na vizinhança.
- O corte de linha incompleta passa a ser uma função comum à vizinhança e aos avisos.

## Fora de escopo
- Entrega empurrada pela rede (conexão aberta, chamada de volta): é da porta (spec 18), que lê daqui.
- Inscrição em condição sobre o valor, como "o risco passou de 0,8": o inscrito filtra; o núcleo entrega a mudança.

## Plano
1. `nucleo/src/arquivos.rs`: corte de linha incompleta, tirado de `vizinhanca.rs`.
2. `nucleo/src/avisos.rs`: inscrições, leitor, arquivos por inscrito, `receber` (C1–C15).
3. `nucleo/tests/avisos.rs`.

## Perguntas em aberto
