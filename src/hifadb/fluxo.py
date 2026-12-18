"""O sistema nervoso: leitores com posição sobre o registro de cada partição (ARQUITETURA.md, seção 5).

Um leitor nunca chama a escrita. Se ele atrasa, só fica mais atrás.
"""

from __future__ import annotations

from collections.abc import Callable

from .ecossistema import Ecossistema

ChaveDaParticao = tuple[str, int]


class Leitor:
    def __init__(
        self,
        eco: Ecossistema,
        posicoes: dict[ChaveDaParticao, int] | None = None,
        desde_o_fim: bool = False,
    ) -> None:
        self._eco = eco
        self.posicoes: dict[ChaveDaParticao, int] = dict(posicoes or {})
        self._ultimo_instante: dict[ChaveDaParticao, int] = {}
        if desde_o_fim:
            for particao in eco.particoes():
                self.posicoes[(particao.fonte, particao.indice)] = len(particao.registro())

    def processar_pendentes(self, tratar: Callable[[dict], None]) -> int:
        """Entrega, partição a partição e na ordem do registro, o que ainda não foi lido."""
        processados = 0
        for particao in self._eco.particoes():
            chave = (particao.fonte, particao.indice)
            registro = particao.registro()
            for entrada in registro[self.posicoes.get(chave, 0):]:
                tratar(entrada)
                self.posicoes[chave] = self.posicoes.get(chave, 0) + 1
                self._ultimo_instante[chave] = entrada["instante"]
                processados += 1
        return processados

    def frescor(self) -> dict[ChaveDaParticao, dict]:
        """Até onde o leitor chegou em cada partição: posição e instante do último acontecimento."""
        return {
            chave: {"posicao": posicao, "instante": self._ultimo_instante.get(chave)}
            for chave, posicao in self.posicoes.items()
        }
