"""Baixa os arquivos de dados abertos da Câmara dos Deputados de um ano para `dados/camara/<ano>/` (spec 42).

Uso: python exemplos/camara/baixar.py [ano]

Os arquivos são os de carga em massa do portal de dados abertos; o de cotas vem compactado e é extraído aqui.
Um arquivo que já está na pasta não é baixado de novo.
"""

import sys
import urllib.request
import zipfile
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
ARQUIVOS = "http://dadosabertos.camara.leg.br/arquivos"


def enderecos(ano: int) -> dict[str, str]:
    return {
        f"votacoes-{ano}.json": f"{ARQUIVOS}/votacoes/json/votacoes-{ano}.json",
        f"votacoesObjetos-{ano}.json": f"{ARQUIVOS}/votacoesObjetos/json/votacoesObjetos-{ano}.json",
        f"votacoesVotos-{ano}.json": f"{ARQUIVOS}/votacoesVotos/json/votacoesVotos-{ano}.json",
        f"votacoesOrientacoes-{ano}.json": f"{ARQUIVOS}/votacoesOrientacoes/json/votacoesOrientacoes-{ano}.json",
        f"proposicoesAutores-{ano}.json": f"{ARQUIVOS}/proposicoesAutores/json/proposicoesAutores-{ano}.json",
        "deputados.json": f"{ARQUIVOS}/deputados/json/deputados.json",
        f"Ano-{ano}.json.zip": f"https://www.camara.leg.br/cotas/Ano-{ano}.json.zip",
    }


def pasta_do_ano(ano: int) -> Path:
    return RAIZ / "dados" / "camara" / str(ano)


def baixar(ano: int) -> Path:
    pasta = pasta_do_ano(ano)
    pasta.mkdir(parents=True, exist_ok=True)
    for nome, url in enderecos(ano).items():
        destino = pasta / nome
        if destino.exists():
            continue
        print(f"baixando {url}", flush=True)
        parcial = destino.with_suffix(destino.suffix + ".parcial")
        with urllib.request.urlopen(url, timeout=600) as resposta, open(parcial, "wb") as saida:
            while bloco := resposta.read(1 << 20):
                saida.write(bloco)
        parcial.replace(destino)
    cotas = pasta / f"Ano-{ano}.json"
    if not cotas.exists():
        with zipfile.ZipFile(pasta / f"Ano-{ano}.json.zip") as z:
            z.extract(f"Ano-{ano}.json", pasta)
    return pasta


if __name__ == "__main__":
    print(baixar(int(sys.argv[1]) if len(sys.argv) > 1 else 2024))
