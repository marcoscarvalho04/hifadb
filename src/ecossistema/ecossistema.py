"""Fontes, catálogo de relações e tipos, roteamento por entidade (ARQUITETURA.md, seção 3.1)."""

from __future__ import annotations

import zlib
from pathlib import Path

from .modelo import (
    OPERACOES_ARITMETICAS,
    Acontecimento,
    Decisao,
    Relacao,
    TipoDeAcontecimento,
    TipoQuantia,
    Valor,
)
from .particao import Particao, Relogio


def chave_de_agrupamento(entidade: str) -> str:
    """`reserva:R1@cartao:4411` fica junto de `cartao:4411` (ARQUITETURA 3.5, âncora e agrupamento)."""
    return entidade.rsplit("@", 1)[-1]


def indice_da_particao(entidade: str, total: int) -> int:
    """Hash estável da chave de agrupamento: a mesma entidade cai sempre na mesma partição."""
    return zlib.crc32(chave_de_agrupamento(entidade).encode("utf-8")) % total


class Ecossistema:
    def __init__(self, diretorio: Path, relogio: Relogio, particoes_por_fonte: dict[str, int]):
        self._diretorio = Path(diretorio)
        self._relogio = relogio
        self._total = dict(particoes_por_fonte)
        self.relacoes: dict[str, Relacao] = {}
        self.tipos: dict[str, TipoDeAcontecimento] = {}
        self._particoes: dict[tuple[str, int], Particao] = {}

    def registrar_relacao(self, relacao: Relacao) -> None:
        self.relacoes[relacao.nome] = relacao

    def registrar_tipo(self, tipo: TipoDeAcontecimento) -> None:
        """Falha cedo: um efeito precisa de relação conhecida, e `+=`/`-=` só existem para quantia."""
        for efeito in tipo.efeitos:
            relacao = self.relacoes.get(efeito.relacao)
            if relacao is None:
                raise ValueError(f"{tipo.nome}: relação desconhecida {efeito.relacao}")
            if efeito.operacao in OPERACOES_ARITMETICAS and not isinstance(relacao.tipo, TipoQuantia):
                raise ValueError(
                    f"{tipo.nome}: {efeito.operacao} não vale para {relacao.nome}, do tipo {relacao.tipo.nome}"
                )
        self.tipos[tipo.nome] = tipo

    def particao(self, fonte: str, indice: int) -> Particao:
        chave = (fonte, indice)
        if chave not in self._particoes:
            total = self._total[fonte]
            self._particoes[chave] = Particao(
                fonte=fonte,
                indice=indice,
                caminho_registro=self._diretorio / fonte / f"p{indice}.jsonl",
                relacoes=self.relacoes,
                tipos=self.tipos,
                relogio=self._relogio,
                pertence=lambda entidade: indice_da_particao(entidade, total) == indice,
            )
        return self._particoes[chave]

    def particao_de(self, fonte: str, entidade: str) -> Particao:
        return self.particao(fonte, indice_da_particao(entidade, self._total[fonte]))

    def _particao_do_acontecimento(self, acontecimento: Acontecimento) -> Particao:
        tipo = self.tipos[acontecimento.tipo]
        ancora = acontecimento.papeis[tipo.ancora]
        return self.particao_de(tipo.fonte, ancora)

    def escrever(self, acontecimento: Acontecimento) -> Decisao:
        return self._particao_do_acontecimento(acontecimento).escrever(acontecimento)

    def simular(self, acontecimento: Acontecimento) -> Decisao:
        return self._particao_do_acontecimento(acontecimento).simular(acontecimento)

    def particoes(self) -> list[Particao]:
        return [self._particoes[chave] for chave in sorted(self._particoes)]

    def processar_prazos(self) -> list[Decisao]:
        """Dispara os prazos vencidos de todas as partições, inclusive as ainda não abertas.

        O relógio é lido uma vez por chamada: o mesmo "agora" vale para todas as partições.
        """
        for fonte, total in self._total.items():
            for indice in range(total):
                self.particao(fonte, indice)
        agora = self._relogio()
        decisoes: list[Decisao] = []
        for particao in self.particoes():
            decisoes.extend(particao.processar_prazos(agora))
        return decisoes

    def registro_de(self, fonte: str, entidade: str) -> list[dict]:
        return self.particao_de(fonte, entidade).registro()

    def ler(self, entidade: str, relacao: str) -> Valor | None:
        dona = self.relacoes[relacao].dona
        return self.particao_de(dona, entidade).ler(entidade, relacao)

    def ler_em(self, entidade: str, relacao: str, instante: int) -> Valor | None:
        dona = self.relacoes[relacao].dona
        return self.particao_de(dona, entidade).ler_em(entidade, relacao, instante)
