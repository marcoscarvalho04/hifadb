"""Os vetores de referência da memória (spec 65, C7): 5 textos fixos vetorizados pelo `sentence-transformers`, com o
mesmo modelo, a mesma revisão e os mesmos prefixos que o binário `memoria` usa. Roda uma vez, com rede, e grava
`memoria/tests/referencia.json`:

    uv run --group vetores python vetores/referencia.py
"""

import json
from pathlib import Path

from sentence_transformers import SentenceTransformer

MODELO = "intfloat/multilingual-e5-small"
REVISAO = "614241f622f53c4eeff9890bdc4f31cfecc418b3"
PREFIXOS = {"consulta": "query: ", "passagem": "passage: "}
TEXTOS = [
    ("passagem", "Decidimos usar SQLite como armazenamento local porque o servidor roda numa máquina só."),
    ("passagem", "Armadilha: o hook do Claude Code precisa sair em menos de 2 segundos, senão a sessão espera."),
    ("passagem", "The deploy script must run migrations before restarting the web workers."),
    ("consulta", "como guardar os dados localmente?"),
    ("consulta", "por que a sessão fica travada no início?"),
]
DESTINO = Path(__file__).resolve().parent.parent / "memoria" / "tests" / "referencia.json"


def main() -> None:
    modelo = SentenceTransformer(MODELO, revision=REVISAO, device="cpu")
    textos = []
    for finalidade, texto in TEXTOS:
        vetor = modelo.encode(PREFIXOS[finalidade] + texto, normalize_embeddings=True)
        textos.append({"finalidade": finalidade, "texto": texto, "vetor": [float(x) for x in vetor]})
    DESTINO.write_text(
        json.dumps({"modelo": MODELO, "revisao": REVISAO, "textos": textos}, ensure_ascii=False, indent=1) + "\n",
        encoding="utf-8",
    )
    print(f"{len(textos)} vetores gravados em {DESTINO}")


if __name__ == "__main__":
    main()
