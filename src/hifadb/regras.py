"""Decisão pura de uma escrita (MODELO-DE-REPRESENTACAO.md, seção 9.4).

Ordem: permissão → dados → efeitos (em cópia provisória) → invariantes das entidades tocadas.
Nenhuma leitura fora das entidades nos papéis do acontecimento, nenhuma escrita.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping

from .modelo import Acontecimento, Decisao, Quantia, Recusa, Relacao, TipoDeAcontecimento, Valor

LerEstado = Callable[[str, str], Valor | None]
Pertence = Callable[[str], bool]

MOTIVOS = {
    "unidade": "unidade incompatível com a relação",
    "tipo": "valor incompatível com o tipo da relação",
}


def _recusa(regra: str, versao: int, motivo: str, **detalhes) -> Decisao:
    return Decisao(aceita=False, recusa=Recusa(regra, versao, motivo, detalhes))


def decidir(
    tipo: TipoDeAcontecimento,
    acontecimento: Acontecimento,
    relacoes: Mapping[str, Relacao],
    ler_estado: LerEstado,
    pertence: Pertence,
) -> Decisao:
    permissao = tipo.permissao
    if acontecimento.autor not in permissao.autores:
        return _recusa("permissao", tipo.versao, permissao.texto, autor=acontecimento.autor)
    if acontecimento.proposito != permissao.proposito:
        return _recusa(
            "permissao", tipo.versao, permissao.texto, proposito=acontecimento.proposito
        )

    faltando = [p for p in tipo.papeis if p not in acontecimento.papeis]
    if faltando:
        return _recusa("dados", tipo.versao, "papéis obrigatórios ausentes", papeis=faltando)

    provisorio: dict[tuple[str, str], Valor] = {}
    for efeito in tipo.efeitos:
        relacao = relacoes[efeito.relacao]
        if relacao.dona != tipo.fonte:
            return _recusa(
                "dono_unico",
                tipo.versao,
                "um acontecimento só altera estado da própria fonte",
                relacao=relacao.nome,
                dona=relacao.dona,
                fonte=tipo.fonte,
            )
        entidade = acontecimento.papeis[efeito.papel]
        if not pertence(entidade):
            return _recusa(
                "particao_unica",
                tipo.versao,
                "efeito em entidade de outra partição",
                entidade=entidade,
            )
        if efeito.campo not in acontecimento.dados:
            return _recusa("dados", tipo.versao, "campo ausente", campo=efeito.campo)
        valor = acontecimento.dados[efeito.campo]
        problema = relacao.tipo.problema(valor)
        if problema:
            regra, detalhes = problema
            return _recusa(regra, tipo.versao, MOTIVOS[regra], relacao=relacao.nome, **detalhes)

        chave = (entidade, relacao.nome)
        if efeito.operacao == "=":
            provisorio[chave] = valor
            continue
        # += e -= só existem para quantia: o registro do tipo garante (Ecossistema.registrar_tipo).
        atual = provisorio.get(chave) or ler_estado(entidade, relacao.nome)
        atual = atual or Quantia(0, valor.unidade)
        sinal = 1 if efeito.operacao == "+=" else -1
        provisorio[chave] = Quantia(atual.quantia + sinal * valor.quantia, valor.unidade)

    for (entidade, nome_relacao), novo in provisorio.items():
        for invariante in relacoes[nome_relacao].invariantes:
            if not invariante.satisfeita_por(novo):
                return _recusa(
                    invariante.nome,
                    invariante.versao,
                    invariante.texto,
                    entidade=entidade,
                    relacao=nome_relacao,
                    valor_resultante=novo.quantia,
                    unidade=novo.unidade,  # invariantes só existem em relações de quantia
                )

    efeitos = tuple((e, r, v) for (e, r), v in provisorio.items())
    return Decisao(aceita=True, efeitos=efeitos)
