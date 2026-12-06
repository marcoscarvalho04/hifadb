"""Domínio declarado em JSON: relações e tipos de acontecimento (conformidade/LEIAME.md).

O mesmo arquivo serve a qualquer implementação do núcleo. A validação é a do próprio ecossistema:
um domínio inválido falha ao carregar, antes de qualquer escrita.
"""

from __future__ import annotations

import json
from pathlib import Path

from .ecossistema import Ecossistema
from .modelo import (
    BOOLEANO,
    INSTANTE,
    TEXTO,
    Efeito,
    Invariante,
    Permissao,
    Relacao,
    TipoDeAcontecimento,
    TipoDeValor,
    TipoQuantia,
    TipoReferencia,
    TipoRegistro,
    valor_de_json,
)

_SIMPLES = {"texto": TEXTO, "instante": INSTANTE, "booleano": BOOLEANO}


def tipo_de_valor(declarado: str | dict) -> TipoDeValor:
    """`"texto"`, `{"quantia": "BRL"}`, `{"referencia": "endereco"}`, `{"registro": {campo: tipo}}`."""
    if isinstance(declarado, str):
        return _SIMPLES[declarado]
    ((forma, argumento),) = declarado.items()
    if forma == "quantia":
        return TipoQuantia(argumento)
    if forma == "referencia":
        return TipoReferencia(argumento)
    if forma == "registro":
        return TipoRegistro.de({campo: tipo_de_valor(tipo) for campo, tipo in argumento.items()})
    raise ValueError(f"tipo de valor desconhecido: {declarado!r}")


def _relacao(dado: dict) -> Relacao:
    invariantes = tuple(
        Invariante(i["nome"], i["texto"], i["comparacao"], valor_de_json(i["limite"]), i.get("versao", 1))
        for i in dado.get("invariantes", [])
    )
    return Relacao(dado["nome"], dado["significado"], tipo_de_valor(dado["tipo"]), dado["dona"], invariantes)


def _tipo(dado: dict) -> TipoDeAcontecimento:
    permissao = dado["permissao"]
    return TipoDeAcontecimento(
        nome=dado["nome"],
        fonte=dado["fonte"],
        papeis=tuple(dado["papeis"]),
        ancora=dado["ancora"],
        permissao=Permissao(permissao["texto"], frozenset(permissao["autores"]), permissao["proposito"]),
        efeitos=tuple(Efeito(e["papel"], e["relacao"], e["operacao"], e["campo"]) for e in dado.get("efeitos", [])),
        versao=dado.get("versao", 1),
        prazo_campo=dado.get("prazo_campo"),
        ao_vencer=dado.get("ao_vencer"),
        sensibilidade=dado.get("sensibilidade", "comum"),
    )


def carregar_dominio(eco: Ecossistema, caminho: Path) -> None:
    dominio = json.loads(Path(caminho).read_text(encoding="utf-8"))
    for relacao in dominio.get("relacoes", []):
        eco.registrar_relacao(_relacao(relacao))
    for tipo in dominio.get("tipos", []):
        eco.registrar_tipo(_tipo(tipo))
