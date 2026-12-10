"""Lê os arquivos de dados abertos da Câmara e devolve os acontecimentos do domínio de `dominio.json` (spec 42).

Um lugar só para as junções e exclusões: o carregador escreve estes acontecimentos pela porta, e `sqlite.py` monta as
tabelas a partir deles, então os dois destinos têm os mesmos dados.

Fica de fora todo dado pessoal que não é do mandato: o CPF do deputado e o nome do passageiro das passagens.

O fornecedor pessoa física, ou sem documento, é uma pessoa (spec 55): o identificador dele só o cofre emite. Aqui ele
sai como um marcador com a chave natural (o CPF, ou o nome sem documento); `carregar.resolver` troca o marcador pelo
identificador opaco e o nome pela referência ao cofre, e só ele toca a chave natural.
"""

import hashlib
import json
import re
import unicodedata
from dataclasses import dataclass, field
from datetime import datetime, timezone
from decimal import Decimal
from pathlib import Path

AUTOR = "sistema:camara"
# Campos pessoais da planilha de despesas, fora da origem e de todo acontecimento. O documento do fornecedor só é lido
# para o CNPJ, ou para o CPF como chave entregue ao cofre (spec 55).
PESSOAIS = ("cpf", "cnpjCPF", "passageiro")
PROPOSITO = "carregar_dados_abertos"


def normalizar(nome: str) -> str:
    """Sem acento, maiúsculo, espaços simples: a forma de casar nomes entre arquivos."""
    sem_acento = unicodedata.normalize("NFKD", nome).encode("ascii", "ignore").decode()
    return " ".join(sem_acento.upper().split())


def instante(texto: str) -> int:
    """Data (`2024-02-06`) ou data e hora (`2024-02-06T18:35:59`), em ms desde a época, como hora de Brasília."""
    formato = "%Y-%m-%dT%H:%M:%S" if "T" in texto else "%Y-%m-%d"
    local = datetime.strptime(texto[:19] if "T" in texto else texto[:10], formato)
    return int(local.replace(tzinfo=timezone.utc).timestamp() * 1000) + 3 * 3600 * 1000


def centavos(texto: str) -> int:
    return int((Decimal(texto) * 100).to_integral_value())


def texto(v: str) -> dict:
    return {"t": "texto", "v": v}


def quando(ms: int) -> dict:
    return {"t": "instante", "v": ms}


def brl(c: int) -> dict:
    return {"t": "quantia", "q": c, "u": "BRL"}


def acontecimento(tipo: str, papeis: dict, dados: dict, chave: str) -> dict:
    return {"tipo": tipo, "papeis": papeis, "dados": dados, "autor": AUTOR, "proposito": PROPOSITO, "chave": chave}


def id_da_uri(uri: str) -> str:
    return uri.rstrip("/").rsplit("/", 1)[-1]


# O começo de um marcador de titular: nenhum identificador do domínio começa assim.
MARCADOR = "?titular?"


def marcador(tipo: str, chave: str) -> str:
    return f"{MARCADOR}{tipo}?{chave}"


def de_marcador(texto: str) -> tuple[str, str] | None:
    """(tipo, chave natural) de um marcador; `None` se não é um."""
    if not texto.startswith(MARCADOR):
        return None
    tipo, chave = texto[len(MARCADOR):].split("?", 1)
    return tipo, chave


def fornecedor_de(documento: str, nome: str) -> str:
    """Pessoa jurídica pelo CNPJ. Pessoa física pelo CPF, e sem documento pelo nome: um marcador, porque é uma pessoa."""
    digitos = re.sub(r"\D", "", documento or "")
    if len(digitos) == 14:
        return f"fornecedor:pj:{digitos}"
    if len(digitos) == 11:
        return marcador("fornecedor:pf", digitos)
    return marcador("fornecedor:sem_documento", normalizar(nome))


@dataclass
class Carga:
    """Os acontecimentos, em ordem de escrita, e o que ficou de fora."""

    acontecimentos: list[dict] = field(default_factory=list)
    despesas_sem_deputado: dict[str, int] = field(default_factory=dict)

    def contagem(self) -> dict[str, int]:
        por_tipo: dict[str, int] = {}
        for a in self.acontecimentos:
            por_tipo[a["tipo"]] = por_tipo.get(a["tipo"], 0) + 1
        return dict(sorted(por_tipo.items()))


def ler(pasta: Path, nome: str) -> list[dict]:
    return json.loads((pasta / nome).read_text(encoding="utf-8"))["dados"]


def montar(pasta: Path, ano: int = 2024) -> Carga:
    carga = Carga()
    escrever = carga.acontecimentos.append
    votos = sorted(ler(pasta, f"votacoesVotos-{ano}.json"), key=lambda v: (v["dataHoraVoto"], v["idVotacao"]))
    votadas = {v["idVotacao"] for v in votos}

    # Deputados: os que votaram, com nome e UF do voto; e os da legislatura que só têm despesas.
    deputados: dict[str, dict] = {}
    for v in votos:
        d = v["deputado_"]
        deputados[str(d["id"])] = {"nome": d["nome"], "uf": d["siglaUf"]}
    legislatura = {
        normalizar(d["nome"]): id_da_uri(d["uri"])
        for d in ler(pasta, "deputados.json")
        if d["idLegislaturaInicial"] <= 57 <= d["idLegislaturaFinal"]
    }
    despesas = ler(pasta, f"Ano-{ano}.json")
    for r in despesas:
        id_ = legislatura.get(normalizar(r["nomeParlamentar"]))
        if id_ is not None and id_ not in deputados:
            deputados[id_] = {"nome": r["nomeParlamentar"], "uf": r["siglaUF"]}
    for id_, d in sorted(deputados.items()):
        escrever(acontecimento("deputado_registrado", {"deputado": f"deputado:{id_}"},
                               {"nome": texto(d["nome"]), "uf": texto(d["uf"])}, f"deputado/{id_}"))

    # Filiações: a sigla do primeiro voto, e cada troca vista de um voto para o seguinte.
    ultima: dict[str, str] = {}
    for v in votos:
        id_, sigla = str(v["deputado_"]["id"]), v["deputado_"]["siglaPartido"]
        if sigla and ultima.get(id_) != sigla:
            ultima[id_] = sigla
            data = instante(v["dataHoraVoto"])
            escrever(acontecimento("filiacao", {"deputado": f"deputado:{id_}", "partido": f"partido:{sigla}"},
                                   {"partido": {"t": "referencia", "v": f"partido:{sigla}"}, "data": quando(data)},
                                   f"filiacao/{id_}/{sigla}/{data}"))

    # Votações nominais, os seus objetos e as proposições votadas.
    for v in ler(pasta, f"votacoes-{ano}.json"):
        if v["id"] in votadas:
            escrever(acontecimento("votacao_realizada", {"votacao": f"votacao:{v['id']}"},
                                   {"descricao": texto(v["descricao"]), "data": quando(instante(v["dataHoraRegistro"] or v["data"])),
                                    "orgao": texto(v["siglaOrgao"])}, f"votacao/{v['id']}"))
    propostas: dict[str, dict] = {}
    for o in ler(pasta, f"votacoesObjetos-{ano}.json"):
        if o["idVotacao"] not in votadas:
            continue
        p = o["proposicao_"]
        propostas.setdefault(str(p["id"]), p)
        escrever(acontecimento("objeto_votado", {"votacao": f"votacao:{o['idVotacao']}", "proposicao": f"proposicao:{p['id']}"},
                               {}, f"objeto/{o['idVotacao']}/{p['id']}"))
    for id_, p in sorted(propostas.items()):
        escrever(acontecimento("proposicao_apresentada", {"proposicao": f"proposicao:{id_}"},
                               {"sigla": texto(p["titulo"]), "ementa": texto(p["ementa"] or "")},
                               f"proposicao/{id_}"))
    for a in ler(pasta, f"proposicoesAutores-{ano}.json"):
        id_ = str(a["idProposicao"])
        if id_ in propostas and "/deputados/" in a["uriAutor"]:
            autor = id_da_uri(a["uriAutor"])
            escrever(acontecimento("autoria", {"proposicao": f"proposicao:{id_}", "autor": f"deputado:{autor}"},
                                   {}, f"autoria/{id_}/{autor}"))

    # Votos e orientações.
    for v in votos:
        d = v["deputado_"]
        escrever(acontecimento("voto_registrado",
                               {"votacao": f"votacao:{v['idVotacao']}", "deputado": f"deputado:{d['id']}",
                                "partido": f"partido:{d['siglaPartido']}"},
                               {"voto": texto(v["voto"]), "data": quando(instante(v["dataHoraVoto"]))},
                               f"voto/{v['idVotacao']}/{d['id']}"))
    for o in ler(pasta, f"votacoesOrientacoes-{ano}.json"):
        if o["idVotacao"] in votadas:
            escrever(acontecimento("orientacao_registrada",
                                   {"votacao": f"votacao:{o['idVotacao']}", "bancada": f"bancada:{o['siglaBancada']}"},
                                   {"orientacao": texto(o["orientacao"])}, f"orientacao/{o['idVotacao']}/{o['siglaBancada']}"))

    # Despesas: só as de um deputado; o resto é contado e nomeado.
    fornecedores: dict[str, str] = {}
    linhas = []
    for r in despesas:
        id_ = legislatura.get(normalizar(r["nomeParlamentar"]))
        if id_ is None:
            carga.despesas_sem_deputado[r["nomeParlamentar"]] = carga.despesas_sem_deputado.get(r["nomeParlamentar"], 0) + 1
            continue
        fornecedor = fornecedor_de(r["cnpjCPF"], r["fornecedor"])
        fornecedores.setdefault(fornecedor, r["fornecedor"])
        linhas.append((id_, fornecedor, r))
    for f, nome in sorted(fornecedores.items()):
        tipo = "pessoa_fornecedora_registrada" if de_marcador(f) else "fornecedor_registrado"
        escrever(acontecimento(tipo, {"fornecedor": f}, {"nome": texto(nome)}, f"fornecedor/{f}"))
    vistas: dict[str, int] = {}
    for id_, fornecedor, r in linhas:
        data = r["dataEmissao"] or f"{r['ano']}-{int(r['mes']):02d}-01"
        # A origem é a linha sem os campos pessoais; duas linhas iguais continuam duas despesas, pela ordem no arquivo.
        publica = {k: v for k, v in r.items() if k not in PESSOAIS}
        resumo = hashlib.sha1(json.dumps(publica, sort_keys=True, ensure_ascii=False).encode()).hexdigest()
        vistas[resumo] = vistas.get(resumo, 0) + 1
        origem = f"{resumo}/{vistas[resumo]}"
        escrever(acontecimento("despesa_declarada", {"deputado": f"deputado:{id_}", "fornecedor": fornecedor},
                               {"valor": brl(centavos(r["valorLiquido"])), "tipo": texto(r["descricao"]),
                                "data": quando(instante(data))}, f"despesa/{origem}"))
    return carga
