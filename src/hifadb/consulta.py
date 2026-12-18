"""Profundidade: por que um estado está assim, e travessia com orçamento e propósito
(ARQUITETURA.md, seção 7; MANIFESTO P16, P18)."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field

from .ecossistema import Ecossistema
from .vizinhanca import Vizinhanca


def por_que(eco: Ecossistema, entidade: str, relacao: str) -> dict | None:
    """O acontecimento que produziu o valor vigente."""
    particao = eco.particao_de(eco.relacoes[relacao].dona, entidade)
    origem = particao.origem_de(entidade, relacao)
    return next((e for e in particao.registro() if e["id"] == origem), None)


@dataclass(frozen=True)
class Orcamento:
    saltos: int = 2
    entidades: int = 1000


@dataclass
class Resultado:
    entidades: dict[str, int] = field(default_factory=dict)  # entidade -> salto
    interrompida: bool = False
    motivo: str | None = None
    ultimo_salto_completo: int = 0


def atravessar(
    vizinhanca: Vizinhanca,
    origem: str,
    proposito: str,
    sensibilidades_por_proposito: Mapping[str, set[str]],
    orcamento: Orcamento = Orcamento(),
) -> Resultado:
    """Busca em largura por hiperarcos. Um salto = de uma entidade a outra através de um acontecimento.

    O propósito é aplicado em cada salto: uma ligação fora dele nunca é atravessada, então o que só
    é alcançável por ela também não aparece.
    """
    permitidas = sensibilidades_por_proposito.get(proposito, set())
    resultado = Resultado(entidades={origem: 0})
    fronteira = [origem]

    for salto in range(1, orcamento.saltos + 1):
        proxima: list[str] = []
        for entidade in fronteira:
            for ligacao in vizinhanca.ligacoes_de(entidade):
                if ligacao.sensibilidade not in permitidas:
                    continue
                for vizinha in vizinhanca.participantes(ligacao.acontecimento).values():
                    if vizinha in resultado.entidades:
                        continue
                    if len(resultado.entidades) >= orcamento.entidades:
                        resultado.interrompida = True
                        resultado.motivo = "orcamento_de_entidades"
                        return resultado
                    resultado.entidades[vizinha] = salto
                    proxima.append(vizinha)
        resultado.ultimo_salto_completo = salto
        if not proxima:
            break
        fronteira = proxima
    return resultado
