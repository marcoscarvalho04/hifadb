"""Peças do modelo de representação (MODELO-DE-REPRESENTACAO.md, seções 2 a 5)."""

from __future__ import annotations

from dataclasses import dataclass, field

OPERACOES_DE_EFEITO = ("+=", "-=", "=")
COMPARACOES = (">=", "<=", ">", "<", "==")


@dataclass(frozen=True)
class Valor:
    """Uma quantia com unidade. Dinheiro é sempre em centavos inteiros."""

    quantia: int
    unidade: str

    def __post_init__(self) -> None:
        if not isinstance(self.quantia, int) or isinstance(self.quantia, bool):
            raise TypeError("quantia precisa ser inteira (dinheiro em centavos)")

    def para_json(self) -> dict:
        return {"q": self.quantia, "u": self.unidade}

    @staticmethod
    def de_json(dado: dict) -> Valor:
        return Valor(dado["q"], dado["u"])


@dataclass(frozen=True)
class Invariante:
    """O que nunca pode ser verdade numa relação, venha a mudança de onde vier."""

    nome: str
    texto: str
    comparacao: str
    limite: Valor
    versao: int = 1

    def __post_init__(self) -> None:
        if self.comparacao not in COMPARACOES:
            raise ValueError(f"comparação desconhecida: {self.comparacao}")

    def satisfeita_por(self, valor: Valor) -> bool:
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
    """Um tipo de afirmação de estado, com unidade, dona e invariantes."""

    nome: str
    significado: str
    unidade: str
    dona: str
    invariantes: tuple[Invariante, ...] = ()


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
    efeitos: tuple[tuple[str, str, Valor], ...] = ()
    recusa: Recusa | None = None
