"""Monta `dados/camara/camara.sqlite` com os mesmos dados que a carga escreve no ecossistema (spec 42).

Uso: python exemplos/camara/sqlite.py [--ano 2024] [--endereco 127.0.0.1:7400]

As tabelas saem dos acontecimentos de `fontes.montar`, então junções e exclusões são as mesmas da carga. É a base
comum contra a qual o agente é comparado (spec 43): um esquema relacional como qualquer equipe faria.

O fornecedor pessoa física tem o mesmo identificador opaco do ecossistema, pedido à porta (spec 55), e fica sem nome:
nenhum arquivo intermediário liga CPF a identificador. A porta precisa estar no ar.
"""

import argparse
import sqlite3
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import carregar  # noqa: E402
import fontes  # noqa: E402

ESQUEMA = """
CREATE TABLE deputados (id TEXT PRIMARY KEY, nome TEXT, uf TEXT, partido_atual TEXT);
CREATE TABLE filiacoes (deputado_id TEXT, partido TEXT, data TEXT);
CREATE TABLE proposicoes (id TEXT PRIMARY KEY, sigla TEXT, ementa TEXT);
CREATE TABLE autorias (proposicao_id TEXT, deputado_id TEXT);
CREATE TABLE votacoes (id TEXT PRIMARY KEY, data TEXT, orgao TEXT, descricao TEXT);
CREATE TABLE objetos_votados (votacao_id TEXT, proposicao_id TEXT);
CREATE TABLE votos (votacao_id TEXT, deputado_id TEXT, partido TEXT, voto TEXT, data TEXT);
CREATE TABLE orientacoes (votacao_id TEXT, bancada TEXT, orientacao TEXT);
CREATE TABLE fornecedores (id TEXT PRIMARY KEY, nome TEXT);
CREATE TABLE despesas (deputado_id TEXT, fornecedor_id TEXT, tipo TEXT, valor_centavos INTEGER, data TEXT);
CREATE INDEX votos_por_deputado ON votos (deputado_id);
CREATE INDEX votos_por_votacao ON votos (votacao_id);
CREATE INDEX despesas_por_deputado ON despesas (deputado_id);
CREATE INDEX despesas_por_fornecedor ON despesas (fornecedor_id);
"""


def sem_prefixo(entidade: str) -> str:
    return entidade.split(":", 1)[1]


def iso(ms: int) -> str:
    """O instante da carga (UTC) de volta à hora de Brasília, em texto ISO."""
    from datetime import datetime, timedelta, timezone

    return (datetime.fromtimestamp(ms / 1000, timezone.utc) - timedelta(hours=3)).strftime("%Y-%m-%dT%H:%M:%S")


def montar(acontecimentos: list[dict], destino: Path) -> sqlite3.Connection:
    """As tabelas, de acontecimentos já resolvidos (`carregar.resolver`): um marcador de titular é recusado."""
    destino.unlink(missing_ok=True)
    banco = sqlite3.connect(destino)
    banco.executescript(ESQUEMA)
    inserir = banco.execute
    for a in acontecimentos:
        p, d = a["papeis"], a["dados"]
        if any(fontes.de_marcador(v) for v in p.values()):
            raise ValueError("resolva os titulares pela porta antes (carregar.resolver)")
        match a["tipo"]:
            case "deputado_registrado":
                inserir("INSERT INTO deputados VALUES (?, ?, ?, NULL)", (sem_prefixo(p["deputado"]), d["nome"]["v"], d["uf"]["v"]))
            case "filiacao":
                sigla = sem_prefixo(p["partido"])
                inserir("INSERT INTO filiacoes VALUES (?, ?, ?)", (sem_prefixo(p["deputado"]), sigla, iso(d["data"]["v"])))
                inserir("UPDATE deputados SET partido_atual = ? WHERE id = ?", (sigla, sem_prefixo(p["deputado"])))
            case "proposicao_apresentada":
                inserir("INSERT INTO proposicoes VALUES (?, ?, ?)", (sem_prefixo(p["proposicao"]), d["sigla"]["v"], d["ementa"]["v"]))
            case "autoria":
                inserir("INSERT INTO autorias VALUES (?, ?)", (sem_prefixo(p["proposicao"]), sem_prefixo(p["autor"])))
            case "votacao_realizada":
                inserir("INSERT INTO votacoes VALUES (?, ?, ?, ?)",
                        (sem_prefixo(p["votacao"]), iso(d["data"]["v"]), d["orgao"]["v"], d["descricao"]["v"]))
            case "objeto_votado":
                inserir("INSERT INTO objetos_votados VALUES (?, ?)", (sem_prefixo(p["votacao"]), sem_prefixo(p["proposicao"])))
            case "voto_registrado":
                inserir("INSERT INTO votos VALUES (?, ?, ?, ?, ?)",
                        (sem_prefixo(p["votacao"]), sem_prefixo(p["deputado"]), sem_prefixo(p["partido"]),
                         d["voto"]["v"], iso(d["data"]["v"])))
            case "orientacao_registrada":
                inserir("INSERT INTO orientacoes VALUES (?, ?, ?)",
                        (sem_prefixo(p["votacao"]), sem_prefixo(p["bancada"]), d["orientacao"]["v"]))
            case "fornecedor_registrado":
                inserir("INSERT INTO fornecedores VALUES (?, ?)", (sem_prefixo(p["fornecedor"]), d["nome"]["v"]))
            case "pessoa_fornecedora_registrada":
                inserir("INSERT INTO fornecedores VALUES (?, NULL)", (sem_prefixo(p["fornecedor"]),))
            case "despesa_declarada":
                inserir("INSERT INTO despesas VALUES (?, ?, ?, ?, ?)",
                        (sem_prefixo(p["deputado"]), sem_prefixo(p["fornecedor"]), d["tipo"]["v"], d["valor"]["q"],
                         iso(d["data"]["v"])))
            case outro:
                raise ValueError(f"tipo sem tabela: {outro}")
    banco.commit()
    return banco


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--ano", type=int, default=2024)
    args.add_argument("--endereco", default="127.0.0.1:7400")
    a = args.parse_args()
    raiz = Path(__file__).resolve().parents[2] / "dados" / "camara"
    carga = fontes.montar(raiz / str(a.ano), a.ano)
    acontecimentos = carregar.resolver(carregar.Porta(a.endereco, carregar.TOKEN), carga, guardar=False)
    banco = montar(acontecimentos, raiz / "camara.sqlite")
    for tabela in ("deputados", "votos", "despesas"):
        print(tabela, banco.execute(f"SELECT COUNT(*) FROM {tabela}").fetchone()[0])


if __name__ == "__main__":
    main()
