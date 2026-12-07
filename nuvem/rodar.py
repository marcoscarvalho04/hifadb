"""Uma rodada na nuvem (specs 31 e 33): sobe os três nós, a réplica do nó B e a testadora em VMs spot no GCP, espera
a medição, desliga a VM do nó B quando a testadora pede, espera a troca de decisor, grava o resultado e derruba tudo.

    python nuvem/rodar.py [--sim] [--manter] [--projeto P] [--zona Z] [--maquina T]

Usa o projeto do gcloud se --projeto não vier, e pergunta antes de criar qualquer coisa (--sim pula a pergunta).
O destroy roda mesmo quando algo falha; --manter deixa tudo no ar. Precisa de gcloud autenticado, Terraform e Docker.
"""

from __future__ import annotations

import base64
import datetime
import shutil
import subprocess
import sys
import time
from pathlib import Path

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent
FIM = "=== novo-db: fim ==="
DESLIGUE = "=== novo-db: desligue o no-b ==="
NOS = ("no-a", "no-b", "no-b-replica", "no-c")
PRAZO_DOS_TESTES = 30 * 60


def argumento(nome: str, padrao: str | None = None) -> str | None:
    return sys.argv[sys.argv.index(nome) + 1] if nome in sys.argv else padrao


def rodar(*comando: str, capturar: bool = False, cwd: Path = RAIZ) -> str:
    """Roda o comando (achando gcloud.cmd no Windows) e para se ele falhar."""
    executavel = shutil.which(comando[0]) or comando[0]
    print(f"$ {' '.join(comando)}", flush=True)
    resultado = subprocess.run([executavel, *comando[1:]], cwd=cwd, check=True, text=True, encoding="utf-8",
                               capture_output=capturar)
    return resultado.stdout if capturar else ""


def trecho(texto: str, inicio: str, fim_prefixo: str) -> tuple[str, str]:
    """O que está entre a marca `inicio` e a linha que começa com `fim_prefixo`, e o resto dessa linha."""
    depois = texto.split(inicio, 1)[1]
    corpo, linha_final = depois.split(fim_prefixo, 1)
    return corpo.strip("\n"), linha_final.split("===", 1)[0].strip()


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    projeto = argumento("--projeto") or rodar("gcloud", "config", "get-value", "project", capturar=True).strip()
    zona = argumento("--zona", "us-central1-a")
    regiao = zona.rsplit("-", 1)[0]
    maquina = argumento("--maquina", "e2-standard-2")
    etiqueta = rodar("git", "rev-parse", "--short", "HEAD", capturar=True).strip()
    print(f"Projeto {projeto}, zona {zona}: 5 VMs spot {maquina}, uma VPC, um repositório de imagens e um balde.")
    if "--sim" not in sys.argv and input("Criar? [s/N] ").strip().lower() != "s":
        return 1

    variaveis = ["-var", f"projeto={projeto}", "-var", f"regiao={regiao}", "-var", f"zona={zona}",
                 "-var", f"tipo_de_maquina={maquina}", "-var", f"etiqueta={etiqueta}"]
    rodar("terraform", "init", "-input=false", "-upgrade", cwd=AQUI)
    codigo = 1
    try:
        rodar("terraform", "apply", "-input=false", "-auto-approve", *variaveis, cwd=AQUI)
        repositorio = rodar("terraform", "output", "-raw", "repositorio", capturar=True, cwd=AQUI).strip()
        registro = rodar("terraform", "output", "-raw", "registro", capturar=True, cwd=AQUI).strip()

        # As VMs já estão de pé e tentam baixar as imagens até elas chegarem.
        rodar("gcloud", "auth", "configure-docker", registro, "--quiet")
        rodar("docker", "build", "-q", "-t", f"{repositorio}/porta:{etiqueta}", ".")
        rodar("docker", "build", "-q", "--target", "testador", "-t", f"{repositorio}/testador:{etiqueta}", ".")
        rodar("docker", "push", "-q", f"{repositorio}/porta:{etiqueta}")
        rodar("docker", "push", "-q", f"{repositorio}/testador:{etiqueta}")

        inicio = time.monotonic()
        serial = ""
        desligado = False
        while FIM not in serial:
            if time.monotonic() - inicio > PRAZO_DOS_TESTES:
                print("a testadora não terminou no prazo")
                return 1
            if DESLIGUE in serial and not desligado:
                # Pelo plano de controle: nenhuma entrada nas VMs é aberta para isso (spec 33).
                rodar("gcloud", "compute", "instances", "stop", "no-b", "--async", f"--zone={zona}",
                      f"--project={projeto}")
                desligado = True
            time.sleep(10)
            serial = rodar("gcloud", "compute", "instances", "get-serial-port-output", "testadora",
                           f"--zone={zona}", f"--project={projeto}", capturar=True).replace("\r", "")
            print(f"  esperando a testadora ({time.monotonic() - inicio:.0f} s)", flush=True)

        codificada, saida_da_medicao = trecho(serial, "=== novo-db: medicao ===\n", "=== novo-db: medicao saiu com ")
        medicao = base64.b64decode("".join(codificada.split())).decode("utf-8").strip()
        print(medicao)
        if saida_da_medicao != "0":
            # Sem medição, o arquivo não é gravado; o que ajuda a entender a falha vem antes do destroy.
            erros, _ = trecho(serial, "=== novo-db: erros ===\n", FIM)
            print(f"a medição saiu com {saida_da_medicao}:\n{erros}")
            for no in NOS:
                serial_do_no = rodar("gcloud", "compute", "instances", "get-serial-port-output", no,
                                     f"--zone={zona}", f"--project={projeto}", capturar=True)
                print(f"--- fim da porta serial de {no} ---")
                print("\n".join(serial_do_no.replace("\r", "").splitlines()[-30:]))
            return 1
        hoje = datetime.date.today().isoformat()
        destino = RAIZ / "docs" / "medicoes" / f"{hoje}-nuvem.md"
        # Uma rodada não apaga a anterior do mesmo dia: ela é a referência de alguma comparação (spec 32).
        rodada = 2
        while destino.exists():
            destino = destino.with_name(f"{hoje}-nuvem-{rodada}.md")
            rodada += 1
        destino.write_text(
            f"{medicao}\n\nGerado por `python nuvem/rodar.py` (specs 31 e 33), commit {etiqueta}, com 5 VMs spot "
            f"`{maquina}` em `{zona}`, criadas para a rodada e derrubadas no fim.\n",
            encoding="utf-8", newline="\n")
        print(f"gravado em {destino}")
        codigo = 0 if saida_da_medicao == "0" else 1
    finally:
        if "--manter" in sys.argv:
            print("--manter: a infraestrutura continua no ar; derrube com terraform destroy em nuvem/")
        else:
            rodar("terraform", "destroy", "-input=false", "-auto-approve", *variaveis, cwd=AQUI)
            restante = rodar("terraform", "state", "list", capturar=True, cwd=AQUI).strip()
            print("estado vazio: nada ficou no ar" if not restante else f"AINDA NO ESTADO:\n{restante}")
            if restante:
                codigo = 1
    return codigo


if __name__ == "__main__":
    sys.exit(main())
