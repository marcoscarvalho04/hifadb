"""O servidor de vetores (spec 58): transforma textos em vetores, e mais nada.

Uso: uv run --group vetores python vetores/servir.py [--endereco 127.0.0.1:7410] [--modelo BAAI/bge-m3]

Lê o modelo só do cache local (sem rede). Não guarda os textos, não vê propósito nem token: quem decide o que pode ser
vetorizado é a porta, que nunca manda conteúdo pessoal. `POST /vetores` com `{"textos": [...]}` responde
`{"modelo", "dimensao", "vetores": [[...]]}`, um vetor de norma 1 por texto: o do token [CLS], como o bge-m3 define
para a busca densa.
"""

import argparse
import json
import os
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# Antes de importar o transformers: o modelo vem do disco, e nada sai para a rede.
os.environ.setdefault("HF_HUB_OFFLINE", "1")
os.environ.setdefault("TRANSFORMERS_OFFLINE", "1")

import torch  # noqa: E402
from transformers import AutoModel, AutoTokenizer  # noqa: E402

MODELO_PADRAO = "BAAI/bge-m3"
TEXTOS_POR_LOTE = 32
MAXIMO_DE_TOKENS = 512
# Um pedido grande demais é recusado, e não lido: quem chama manda em pedaços.
TEXTOS_POR_PEDIDO = 1024
CORPO_MAXIMO = 8 * 1024 * 1024


class Modelo:
    def __init__(self, nome: str):
        self.nome = nome
        self.tokenizador = AutoTokenizer.from_pretrained(nome)
        self.rede = AutoModel.from_pretrained(nome).eval()
        self.dimensao = self.rede.config.hidden_size
        # Uma inferência por vez: o modelo usa todos os núcleos, e duas ao mesmo tempo só disputam a CPU.
        self.trava = threading.Lock()

    def vetores(self, textos: list[str]) -> list[list[float]]:
        saida: list[list[float]] = []
        with self.trava, torch.inference_mode():
            for i in range(0, len(textos), TEXTOS_POR_LOTE):
                lote = self.tokenizador(textos[i:i + TEXTOS_POR_LOTE], padding=True, truncation=True,
                                        max_length=MAXIMO_DE_TOKENS, return_tensors="pt")
                cls = self.rede(**lote).last_hidden_state[:, 0]
                saida.extend(torch.nn.functional.normalize(cls, dim=-1).tolist())
        return saida


def atendente(modelo: Modelo):
    class Atendente(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def responder(self, status: int, corpo: dict) -> None:
            dados = json.dumps(corpo).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(dados)))
            self.end_headers()
            self.wfile.write(dados)

        def do_GET(self):
            if self.path == "/saude":
                self.responder(200, {"modelo": modelo.nome, "dimensao": modelo.dimensao})
            else:
                self.responder(404, {"erro": "rota desconhecida"})

        def do_POST(self):
            if self.path != "/vetores":
                self.responder(404, {"erro": "rota desconhecida"})
                return
            tamanho = int(self.headers.get("Content-Length") or 0)
            if tamanho > CORPO_MAXIMO:
                self.close_connection = True
                self.responder(413, {"erro": "corpo grande demais"})
                return
            try:
                textos = json.loads(self.rfile.read(tamanho))["textos"]
                if not isinstance(textos, list) or not all(isinstance(t, str) for t in textos):
                    raise ValueError
            except (ValueError, KeyError, TypeError):
                self.responder(400, {"erro": "o corpo precisa ser {\"textos\": [texto, ...]}"})
                return
            if len(textos) > TEXTOS_POR_PEDIDO:
                self.responder(413, {"erro": f"no máximo {TEXTOS_POR_PEDIDO} textos por pedido"})
                return
            self.responder(200, {"modelo": modelo.nome, "dimensao": modelo.dimensao,
                                 "vetores": modelo.vetores(textos)})

        def log_message(self, formato, *args):
            pass

    return Atendente


def main():
    argumentos = argparse.ArgumentParser()
    argumentos.add_argument("--endereco", default="127.0.0.1:7410")
    argumentos.add_argument("--modelo", default=MODELO_PADRAO)
    a = argumentos.parse_args()
    host, porta = a.endereco.rsplit(":", 1)
    modelo = Modelo(a.modelo)
    servidor = ThreadingHTTPServer((host, int(porta)), atendente(modelo))
    print(f"vetores: {modelo.nome} ({modelo.dimensao} dimensões) em {a.endereco}", flush=True)
    try:
        servidor.serve_forever()
    except KeyboardInterrupt:
        pass
    sys.exit(0)


if __name__ == "__main__":
    main()
