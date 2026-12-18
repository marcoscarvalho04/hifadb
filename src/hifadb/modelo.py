"""Peças do modelo de representação (MODELO-DE-REPRESENTACAO.md, seções 2 a 5)."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field

OPERACOES_DE_EFEITO = ("+=", "-=", "=")
OPERACOES_ARITMETICAS = ("+=", "-=")
COMPARACOES = (">=", "<=", ">", "<", "==")


# ---------- valores (docs/formato-do-registro.md) ----------


def _exigir_inteiro(numero: object, o_que: str) -> None:
    if not isinstance(numero, int) or isinstance(numero, bool):
        raise TypeError(f"{o_que} precisa ser inteiro")


@dataclass(frozen=True)
class Quantia:
    """Uma quantia com unidade. Dinheiro é sempre em centavos inteiros."""

    quantia: int
    unidade: str

    def __post_init__(self) -> None:
        _exigir_inteiro(self.quantia, "a quantia (dinheiro em centavos)")


@dataclass(frozen=True)
class Texto:
    texto: str


@dataclass(frozen=True)
class Instante:
    """Um momento, em milissegundos."""

    ms: int

    def __post_init__(self) -> None:
        _exigir_inteiro(self.ms, "o instante (em ms)")


@dataclass(frozen=True)
class Booleano:
    valor: bool


@dataclass(frozen=True)
class Referencia:
    """Aponta para outra entidade: é uma ligação, não um literal."""

    entidade: str

    @property
    def especie(self) -> str:
        return especie_de(self.entidade)


@dataclass(frozen=True)
class Registro:
    """Valor com campos que não é compartilhado nem ligado (MODELO 15.4). Campos em ordem de nome."""

    campos: tuple[tuple[str, Valor], ...]

    @staticmethod
    def de(campos: Mapping[str, Valor]) -> Registro:
        return Registro(tuple(sorted(campos.items())))

    def como_dict(self) -> dict[str, Valor]:
        return dict(self.campos)


Valor = Quantia | Texto | Instante | Booleano | Referencia | Registro


def especie_de(entidade: str) -> str:
    """`pessoa:Maria` é da espécie `pessoa`."""
    return entidade.split(":", 1)[0]


def nome_do_tipo(valor: Valor) -> str:
    match valor:
        case Quantia(unidade=unidade):
            return f"quantia({unidade})"
        case Referencia():
            return f"referencia({valor.especie})"
        case Texto():
            return "texto"
        case Instante():
            return "instante"
        case Booleano():
            return "booleano"
        case Registro():
            return "registro"
    raise TypeError(f"não é um valor: {valor!r}")


def valor_para_json(valor: Valor) -> dict:
    match valor:
        case Quantia(quantia=q, unidade=u):
            return {"t": "quantia", "q": q, "u": u}
        case Texto(texto=v):
            return {"t": "texto", "v": v}
        case Instante(ms=v):
            return {"t": "instante", "v": v}
        case Booleano(valor=v):
            return {"t": "booleano", "v": v}
        case Referencia(entidade=v):
            return {"t": "referencia", "v": v}
        case Registro(campos=campos):
            return {"t": "registro", "v": {nome: valor_para_json(v) for nome, v in campos}}
    raise TypeError(f"não é um valor: {valor!r}")


def valor_de_json(dado: dict) -> Valor:
    match dado["t"]:
        case "quantia":
            return Quantia(dado["q"], dado["u"])
        case "texto":
            return Texto(dado["v"])
        case "instante":
            return Instante(dado["v"])
        case "booleano":
            return Booleano(dado["v"])
        case "referencia":
            return Referencia(dado["v"])
        case "registro":
            return Registro.de({nome: valor_de_json(v) for nome, v in dado["v"].items()})
    raise ValueError(f"tipo de valor desconhecido: {dado['t']}")


def referencias(dados: Mapping[str, Valor], prefixo: str = "") -> dict[str, str]:
    """As entidades referidas nos dados, inclusive dentro de registros, por caminho do campo."""
    encontradas: dict[str, str] = {}
    for nome, valor in dados.items():
        caminho = f"{prefixo}{nome}"
        if isinstance(valor, Referencia):
            encontradas[caminho] = valor.entidade
        elif isinstance(valor, Registro):
            encontradas.update(referencias(valor.como_dict(), f"{caminho}."))
    return encontradas


# ---------- tipos de valor ----------

# Um problema de tipo: (regra, detalhes). `None` quando o valor serve.
Problema = tuple[str, dict] | None


@dataclass(frozen=True)
class TipoQuantia:
    unidade: str

    @property
    def nome(self) -> str:
        return f"quantia({self.unidade})"

    def problema(self, valor: Valor) -> Problema:
        if not isinstance(valor, Quantia):
            return "tipo", {"esperado": self.nome, "recebido": nome_do_tipo(valor)}
        if valor.unidade != self.unidade:
            return "unidade", {"esperada": self.unidade, "recebida": valor.unidade}
        return None


@dataclass(frozen=True)
class _TipoSimples:
    nome: str
    classe: type

    def problema(self, valor: Valor) -> Problema:
        if not isinstance(valor, self.classe):
            return "tipo", {"esperado": self.nome, "recebido": nome_do_tipo(valor)}
        return None


TEXTO = _TipoSimples("texto", Texto)
INSTANTE = _TipoSimples("instante", Instante)
BOOLEANO = _TipoSimples("booleano", Booleano)


@dataclass(frozen=True)
class TipoReferencia:
    especie: str

    @property
    def nome(self) -> str:
        return f"referencia({self.especie})"

    def problema(self, valor: Valor) -> Problema:
        if not isinstance(valor, Referencia) or valor.especie != self.especie:
            return "tipo", {"esperado": self.nome, "recebido": nome_do_tipo(valor)}
        return None


@dataclass(frozen=True)
class TipoRegistro:
    campos: tuple[tuple[str, TipoDeValor], ...]

    @staticmethod
    def de(campos: Mapping[str, TipoDeValor]) -> TipoRegistro:
        return TipoRegistro(tuple(sorted(campos.items())))

    @property
    def nome(self) -> str:
        return "registro"

    def problema(self, valor: Valor) -> Problema:
        if not isinstance(valor, Registro):
            return "tipo", {"esperado": self.nome, "recebido": nome_do_tipo(valor)}
        recebidos = valor.como_dict()
        for nome, tipo in self.campos:
            if nome not in recebidos:
                return "tipo", {"campo": nome, "problema": "campo ausente"}
            interno = tipo.problema(recebidos[nome])
            if interno:
                return "tipo", {"campo": nome, **interno[1]}
        declarados = {nome for nome, _ in self.campos}
        for nome in recebidos:
            if nome not in declarados:
                return "tipo", {"campo": nome, "problema": "campo não declarado"}
        return None


TipoDeValor = TipoQuantia | _TipoSimples | TipoReferencia | TipoRegistro


@dataclass(frozen=True)
class Invariante:
    """O que nunca pode ser verdade numa relação, venha a mudança de onde vier."""

    nome: str
    texto: str
    comparacao: str
    limite: Quantia
    versao: int = 1

    def __post_init__(self) -> None:
        if self.comparacao not in COMPARACOES:
            raise ValueError(f"comparação desconhecida: {self.comparacao}")

    def satisfeita_por(self, valor: Quantia) -> bool:
        a, b = valor.quantia, self.limite.quantia
        return {
            ">=": a >= b,
            "<=": a <= b,
            ">": a > b,
            "<": a < b,
            "==": a == b,
        }[self.comparacao]


@dataclass(frozen=True)
class Relacao:
    """Um tipo de afirmação de estado, com tipo de valor, dona e invariantes."""

    nome: str
    significado: str
    tipo: TipoDeValor
    dona: str
    invariantes: tuple[Invariante, ...] = ()

    def __post_init__(self) -> None:
        if self.invariantes and not isinstance(self.tipo, TipoQuantia):
            raise ValueError(
                f"{self.nome}: invariantes de comparação só valem para quantia, não para {self.tipo.nome}"
            )


@dataclass(frozen=True)
class Efeito:
    """`papel.relacao op dados[campo]`: o que um acontecimento muda no estado."""

    papel: str
    relacao: str
    operacao: str
    campo: str

    def __post_init__(self) -> None:
        if self.operacao not in OPERACOES_DE_EFEITO:
            raise ValueError(f"operação desconhecida: {self.operacao}")


@dataclass(frozen=True)
class Permissao:
    texto: str
    autores: frozenset[str]
    proposito: str


@dataclass(frozen=True)
class TipoDeAcontecimento:
    """Permissão, efeitos e prazo de um tipo de acontecimento (MODELO 9.4).

    `prazo_campo` e `ao_vencer` formam a regra de tempo: quando o acontecimento é aceito,
    a partição agenda um acontecimento `ao_vencer`, com os mesmos papéis e dados, para
    `instante + dados[prazo_campo]`. Se nesse momento as regras o recusarem (porque o
    compromisso já teve desfecho), nada é gravado.

    `sensibilidade` classifica as ligações que o acontecimento cria (P18).
    """

    nome: str
    fonte: str
    papeis: tuple[str, ...]
    ancora: str
    permissao: Permissao
    efeitos: tuple[Efeito, ...] = ()
    versao: int = 1
    prazo_campo: str | None = None
    ao_vencer: str | None = None
    sensibilidade: str = "comum"


@dataclass(frozen=True)
class Acontecimento:
    """O que um participante pede para registrar. A partição completa id, fonte e instante."""

    tipo: str
    papeis: dict[str, str]
    dados: dict[str, Valor]
    autor: str
    proposito: str
    chave: str | None = None


@dataclass(frozen=True)
class Recusa:
    regra: str
    versao: int
    motivo: str
    detalhes: dict = field(default_factory=dict)


@dataclass(frozen=True)
class Decisao:
    aceita: bool
    acontecimento_id: str | None = None
    efeitos: tuple[tuple[str, str, Valor], ...] = ()  # (entidade, relação, valor novo)
    recusa: Recusa | None = None
