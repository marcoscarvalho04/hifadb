"""Uma partição: decisor único, estado com histórico, registro JSONL (ARQUITETURA.md, seções 3 e 4)."""

from __future__ import annotations

import json
import os
from collections.abc import Callable, Mapping
from dataclasses import replace
from pathlib import Path

from .modelo import (
    Acontecimento,
    Decisao,
    Relacao,
    TipoDeAcontecimento,
    Valor,
    referencias,
    valor_de_json,
    valor_para_json,
)
from .regras import Pertence, decidir

Relogio = Callable[[], int]


def ligacoes_da_entrada(entrada: dict) -> dict[str, str]:
    """Papel -> entidade: os papéis do acontecimento e as referências nos seus dados (P7)."""
    dados = {nome: valor_de_json(v) for nome, v in entrada["dados"].items()}
    return {**entrada["papeis"], **referencias(dados)}


class Particao:
    def __init__(
        self,
        fonte: str,
        indice: int,
        caminho_registro: Path,
        relacoes: Mapping[str, Relacao],
        tipos: Mapping[str, TipoDeAcontecimento],
        relogio: Relogio,
        pertence: Pertence,
    ) -> None:
        self.fonte = fonte
        self.indice = indice
        self.caminho_registro = Path(caminho_registro)
        self._relacoes = relacoes
        self._tipos = tipos
        self._relogio = relogio
        self._pertence = pertence
        # (entidade, relação) -> [(instante, valor, acontecimento_id)], em ordem de instante
        self._estado: dict[tuple[str, str], list[tuple[int, Valor, str]]] = {}
        self._ligacoes: dict[str, dict[str, str]] = {}
        self._idempotencia: dict[str, Decisao] = {}
        self._registro: list[dict] = []
        # (vence_em, sequência, acontecimento a gerar): os relógios de prazo da partição
        self._prazos: list[tuple[int, int, Acontecimento]] = []
        self._proximo_prazo = 0  # desempate estável entre prazos que vencem no mesmo instante
        self._replay()

    # ---------- leitura (superfície) ----------

    def ler(self, entidade: str, relacao: str) -> Valor | None:
        historico = self._estado.get((entidade, relacao))
        return historico[-1][1] if historico else None

    def ler_em(self, entidade: str, relacao: str, instante: int) -> Valor | None:
        vigente = None
        for momento, valor, _ in self._estado.get((entidade, relacao), []):
            if momento > instante:
                break
            vigente = valor
        return vigente

    def origem_de(self, entidade: str, relacao: str) -> str | None:
        """O acontecimento que produziu o valor vigente (P3)."""
        historico = self._estado.get((entidade, relacao))
        return historico[-1][2] if historico else None

    def ligacoes_de(self, acontecimento_id: str) -> dict[str, str]:
        return dict(self._ligacoes.get(acontecimento_id, {}))

    def registro(self) -> list[dict]:
        return list(self._registro)

    # ---------- escrita ----------

    def simular(self, acontecimento: Acontecimento) -> Decisao:
        if acontecimento.chave and acontecimento.chave in self._idempotencia:
            return self._idempotencia[acontecimento.chave]
        return self._decidir(acontecimento)

    def escrever(self, acontecimento: Acontecimento) -> Decisao:
        if acontecimento.chave and acontecimento.chave in self._idempotencia:
            return self._idempotencia[acontecimento.chave]

        decisao = self._decidir(acontecimento)
        if decisao.aceita:
            instante = self._relogio()
            acontecimento_id = f"{self.fonte}/p{self.indice}/{len(self._registro) + 1}"
            entrada = {
                "id": acontecimento_id,
                "tipo": acontecimento.tipo,
                "versao_tipo": self._tipos[acontecimento.tipo].versao,
                "fonte": self.fonte,
                "papeis": acontecimento.papeis,
                "dados": {k: valor_para_json(v) for k, v in acontecimento.dados.items()},
                "autor": acontecimento.autor,
                "proposito": acontecimento.proposito,
                "chave": acontecimento.chave,
                "instante": instante,
                "sensibilidade": self._tipos[acontecimento.tipo].sensibilidade,
                "efeitos": [[e, r, valor_para_json(v)] for e, r, v in decisao.efeitos],
            }
            self._acrescentar_ao_disco(entrada)
            self._aplicar(entrada)
            decisao = replace(decisao, acontecimento_id=acontecimento_id)

        if acontecimento.chave:
            self._idempotencia[acontecimento.chave] = decisao
        return decisao

    def processar_prazos(self, agora: int) -> list[Decisao]:
        """Gera, como acontecimentos da própria fonte, os prazos vencidos até `agora`."""
        vencidos = sorted((p for p in self._prazos if p[0] <= agora), key=lambda p: (p[0], p[1]))
        self._prazos = [p for p in self._prazos if p[0] > agora]
        return [self.escrever(acontecimento) for _, _, acontecimento in vencidos]

    # ---------- interno ----------

    def _agendar_prazo(self, entrada: dict) -> None:
        tipo = self._tipos[entrada["tipo"]]
        if not (tipo.ao_vencer and tipo.prazo_campo):
            return
        duracao = valor_de_json(entrada["dados"][tipo.prazo_campo]).quantia
        acontecimento = Acontecimento(
            tipo=tipo.ao_vencer,
            papeis=dict(entrada["papeis"]),
            dados={k: valor_de_json(v) for k, v in entrada["dados"].items()},
            autor=f"fonte:{self.fonte}",
            proposito="vencimento_de_prazo",
        )
        self._prazos.append((entrada["instante"] + duracao, self._proximo_prazo, acontecimento))
        self._proximo_prazo += 1

    def _decidir(self, acontecimento: Acontecimento) -> Decisao:
        tipo = self._tipos[acontecimento.tipo]
        return decidir(tipo, acontecimento, self._relacoes, self.ler, self._pertence)

    def _acrescentar_ao_disco(self, entrada: dict) -> None:
        self.caminho_registro.parent.mkdir(parents=True, exist_ok=True)
        # LF em qualquer sistema: o formato do registro é o mesmo para todas as implementações.
        with self.caminho_registro.open("a", encoding="utf-8", newline="\n") as arquivo:
            arquivo.write(json.dumps(entrada, ensure_ascii=False) + "\n")
            arquivo.flush()
            os.fsync(arquivo.fileno())

    def _aplicar(self, entrada: dict) -> None:
        """Aplica os efeitos registrados. A recuperação usa o mesmo caminho, sem re-decidir."""
        for entidade, relacao, valor in entrada["efeitos"]:
            self._estado.setdefault((entidade, relacao), []).append(
                (entrada["instante"], valor_de_json(valor), entrada["id"])
            )
        self._ligacoes[entrada["id"]] = ligacoes_da_entrada(entrada)
        if entrada["chave"]:
            efeitos = tuple((e, r, valor_de_json(v)) for e, r, v in entrada["efeitos"])
            self._idempotencia[entrada["chave"]] = Decisao(
                aceita=True, acontecimento_id=entrada["id"], efeitos=efeitos
            )
        self._registro.append(entrada)
        self._agendar_prazo(entrada)

    def _replay(self) -> None:
        """Segmentos fechados (`p<i>/<posição>.jsonl`, gravados pelo núcleo em Rust), depois o aberto."""
        fechados = sorted(self.caminho_registro.with_suffix("").glob("*.jsonl"))
        for caminho in [*fechados, self.caminho_registro]:
            if not caminho.exists():
                continue
            with caminho.open(encoding="utf-8") as arquivo:
                for linha in arquivo:
                    if linha.strip():
                        self._aplicar(json.loads(linha))
