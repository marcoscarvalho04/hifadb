"""Executor dos cenários de conformidade contra o núcleo de referência (conformidade/LEIAME.md)."""

from __future__ import annotations

import json
import tempfile
from pathlib import Path

from ecossistema import Acontecimento, Decisao, Ecossistema, valor_de_json, valor_para_json
from ecossistema.dominio import carregar_dominio

RAIZ = Path(__file__).resolve().parents[1] / "conformidade"


class RelogioDeCenario:
    """Começa em 0; cada leitura soma 1; `avancar` soma n."""

    def __init__(self) -> None:
        self.agora = 0

    def __call__(self) -> int:
        self.agora += 1
        return self.agora


class Divergencia(AssertionError):
    pass


def contem(esperado, obtido) -> bool:
    """Objetos são comparados como subconjunto; listas, elemento a elemento e com o mesmo tamanho; o resto, por
    igualdade."""
    if isinstance(esperado, dict):
        return isinstance(obtido, dict) and all(k in obtido and contem(v, obtido[k]) for k, v in esperado.items())
    if isinstance(esperado, list):
        return (
            isinstance(obtido, list)
            and len(esperado) == len(obtido)
            and all(contem(e, o) for e, o in zip(esperado, obtido, strict=True))
        )
    return esperado == obtido


def _acontecimento(dado: dict) -> Acontecimento:
    return Acontecimento(
        tipo=dado["tipo"],
        papeis=dict(dado["papeis"]),
        dados={k: valor_de_json(v) for k, v in dado.get("dados", {}).items()},
        autor=dado["autor"],
        proposito=dado["proposito"],
        chave=dado.get("chave"),
    )


def _valor(valor) -> dict | None:
    return None if valor is None else valor_para_json(valor)


class Executor:
    def __init__(self, caminho: Path, diretorio: Path) -> None:
        self.nome = Path(caminho).name
        self.cenario = json.loads(Path(caminho).read_text(encoding="utf-8"))
        self.diretorio = Path(diretorio)
        self.relogio = RelogioDeCenario()
        self.guardados: dict[str, dict] = {}
        self.eco = self._novo_ecossistema()

    def _novo_ecossistema(self) -> Ecossistema:
        eco = Ecossistema(self.diretorio, self.relogio, self.cenario["particoes"])
        carregar_dominio(eco, RAIZ / "dominios" / self.cenario["dominio"])
        return eco

    def executar(self) -> None:
        for indice, passo in enumerate(self.cenario["passos"]):
            operacoes = [k for k in passo if k not in ("espera", "cobre", "guardar", "nota")]
            if len(operacoes) != 1:
                raise ValueError(f"{self.nome} passo {indice}: um passo tem exatamente uma operação")
            (operacao,) = operacoes
            obtido = getattr(self, f"_{operacao}")(passo[operacao], passo)
            if "espera" in passo and not contem(passo["espera"], obtido):
                raise Divergencia(
                    f"{self.nome} passo {indice} ({operacao}): esperado {passo['espera']!r}, obtido {obtido!r}"
                )

    # ---------- operações ----------

    def _decisao(self, decisao: Decisao) -> dict:
        if decisao.aceita:
            return {"aceita": True, "id": decisao.acontecimento_id}
        recusa = decisao.recusa
        return {"aceita": False, "regra": recusa.regra, "versao": recusa.versao, "detalhes": recusa.detalhes}

    def _escrever(self, dado: dict, passo: dict) -> dict:
        acontecimento = _acontecimento(dado)
        decisao = self.eco.escrever(acontecimento)
        obtido = self._decisao(decisao)
        if decisao.aceita and "guardar" in passo:
            self.guardados[passo["guardar"]] = self._guardado(acontecimento, decisao.acontecimento_id)
        return self._com_mesmo_id(obtido, passo)

    def _escrever_lote(self, dado: list, _passo: dict) -> list:
        """A referência do comportamento: o lote é igual às mesmas escritas feitas uma a uma (spec 09)."""
        return [self._decisao(self.eco.escrever(_acontecimento(a))) for a in dado]

    def _simular(self, dado: dict, passo: dict) -> dict:
        return self._com_mesmo_id(self._decisao(self.eco.simular(_acontecimento(dado))), passo)

    def _com_mesmo_id(self, obtido: dict, passo: dict) -> dict:
        """`mesmo_id_de: r` vira o booleano que diz se o id é o do acontecimento guardado como r."""
        referencia = passo.get("espera", {}).get("mesmo_id_de")
        if referencia is not None:
            obtido["mesmo_id_de"] = referencia if obtido.get("id") == self.guardados[referencia]["id"] else None
        return obtido

    def _guardado(self, acontecimento: Acontecimento, acontecimento_id: str) -> dict:
        tipo = self.eco.tipos[acontecimento.tipo]
        particao = self.eco.particao_de(tipo.fonte, acontecimento.papeis[tipo.ancora])
        entrada = next(e for e in particao.registro() if e["id"] == acontecimento_id)
        return {"id": acontecimento_id, "instante": entrada["instante"], "particao": (particao.fonte, particao.indice)}

    def _ler(self, dado: dict, _passo: dict):
        return _valor(self.eco.ler(dado["entidade"], dado["relacao"]))

    def _ler_em(self, dado: dict, _passo: dict):
        instante = dado.get("instante")
        if "antes_de" in dado:
            instante = self.guardados[dado["antes_de"]]["instante"] - 1
        return _valor(self.eco.ler_em(dado["entidade"], dado["relacao"], instante))

    def _avancar(self, ms: int, _passo: dict) -> None:
        self.relogio.agora += ms

    def _processar_prazos(self, _dado, _passo: dict) -> dict:
        decisoes = self.eco.processar_prazos()
        return {"aceitas": sum(d.aceita for d in decisoes)}

    def _reiniciar(self, _dado, _passo: dict) -> None:
        self.eco = self._novo_ecossistema()

    def _registro(self, dado: dict, _passo: dict) -> dict:
        if "entidade" in dado:
            registro = self.eco.registro_de(dado["fonte"], dado["entidade"])
        else:
            registro = self.eco.particao(dado["fonte"], dado["indice"]).registro()
        return {"total": len(registro), "ultima": registro[-1] if registro else None}

    def _ligacoes(self, dado: dict, _passo: dict) -> dict:
        guardado = self.guardados[dado["de"]]
        return self.eco.particao(*guardado["particao"]).ligacoes_de(guardado["id"])

    def _carregar_dominio(self, arquivo: str, _passo: dict) -> str:
        """Tenta carregar num ecossistema à parte, para não sujar o do cenário."""
        try:
            with tempfile.TemporaryDirectory() as outro:
                carregar_dominio(Ecossistema(Path(outro), RelogioDeCenario(), {}), RAIZ / "dominios" / arquivo)
        except (ValueError, TypeError):
            return "falha"
        return "carregado"


def executar(caminho: Path, diretorio: Path) -> Executor:
    executor = Executor(caminho, diretorio)
    executor.executar()
    return executor
