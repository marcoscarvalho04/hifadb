"""Uma rodada na nuvem (specs 31, 33 e 37).

Sem --arranjos: sobe os três nós, a réplica do nó B e a testadora em VMs spot no GCP, espera a medição, desliga a VM
do nó B quando a testadora pede, espera a troca de decisor, grava o resultado e derruba tudo.

Com --zona-da-replica (spec 41), a réplica do nó B fica nessa zona, que pode ser de outra região; o balde do
arrendamento é então multirregional (US, quando as duas regiões são dos EUA).

Com --arranjos 1,2,3 (spec 37): para cada arranjo, sobe só os nós dele e a testadora, mede a vazão, e derruba tudo
antes do arranjo seguinte. Um arranjo pode trazer a máquina da testadora: `3:e2-standard-8`. Grava um arquivo só.

    python nuvem/rodar.py [--sim] [--manter] [--projeto P] [--zona Z] [--zona-da-replica Z] [--maquina T]
                          [--arranjos 1,2,3[:T]]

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
NOS_DA_TROCA = ("no-a", "no-b", "no-b-replica", "no-c")
PRAZO_DOS_TESTES = 30 * 60
# A testadora dos arranjos tem mais núcleos que os nós: os 64 chamadores não podem ser o gargalo (spec 37).
TESTADORA_DOS_ARRANJOS = "e2-standard-4"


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


def regiao(zona: str) -> str:
    return zona.rsplit("-", 1)[0]


def local_do_balde(zona: str, zona_da_replica: str) -> str:
    """Com a réplica em outra região, um balde que sobrevive à região dos nós (spec 41). Só os EUA têm aqui um local
    multirregional que cobre as duas."""
    if not zona_da_replica or regiao(zona_da_replica) == regiao(zona):
        return ""
    if regiao(zona).startswith("us-") and regiao(zona_da_replica).startswith("us-"):
        return "US"
    raise SystemExit("--zona-da-replica: só há balde multirregional aqui para duas regiões dos EUA")


def destino_livre(nome: str) -> Path:
    """Uma rodada não apaga a anterior do mesmo dia: ela é a referência de alguma comparação (spec 32)."""
    hoje = datetime.date.today().isoformat()
    destino = RAIZ / "docs" / "medicoes" / f"{hoje}-{nome}.md"
    rodada = 2
    while destino.exists():
        destino = destino.with_name(f"{hoje}-{nome}-{rodada}.md")
        rodada += 1
    return destino


class Rodada:
    def __init__(self, projeto: str, zona: str, maquina: str, etiqueta: str, zona_da_replica: str = ""):
        self.projeto, self.zona, self.maquina, self.etiqueta = projeto, zona, maquina, etiqueta
        self.zona_da_replica = zona_da_replica

    def variaveis(self, arranjo: int, testadora: str) -> list[str]:
        return ["-var", f"projeto={self.projeto}", "-var", f"regiao={regiao(self.zona)}",
                "-var", f"zona_da_replica={self.zona_da_replica}",
                "-var", f"local_do_balde={local_do_balde(self.zona, self.zona_da_replica)}",
                "-var", f"zona={self.zona}", "-var", f"tipo_de_maquina={self.maquina}",
                "-var", f"etiqueta={self.etiqueta}", "-var", f"arranjo={arranjo}",
                "-var", f"tipo_da_testadora={testadora}"]

    def serial(self, vm: str) -> str:
        zona = self.zona_da_replica if vm == "no-b-replica" and self.zona_da_replica else self.zona
        return rodar("gcloud", "compute", "instances", "get-serial-port-output", vm, f"--zone={zona}",
                     f"--project={self.projeto}", capturar=True).replace("\r", "")

    def ciclo(self, arranjo: int, testadora: str, nos: tuple[str, ...]) -> str | None:
        """Sobe, mede e derruba. Devolve a medição, ou None se ela falhou. O destroy roda sempre."""
        variaveis = self.variaveis(arranjo, testadora)
        try:
            rodar("terraform", "apply", "-input=false", "-auto-approve", *variaveis, cwd=AQUI)
            repositorio = rodar("terraform", "output", "-raw", "repositorio", capturar=True, cwd=AQUI).strip()
            registro = rodar("terraform", "output", "-raw", "registro", capturar=True, cwd=AQUI).strip()

            # As VMs já estão de pé e tentam baixar as imagens até elas chegarem.
            rodar("gcloud", "auth", "configure-docker", registro, "--quiet")
            rodar("docker", "build", "-q", "-t", f"{repositorio}/porta:{self.etiqueta}", ".")
            rodar("docker", "build", "-q", "--target", "testador", "-t", f"{repositorio}/testador:{self.etiqueta}",
                  ".")
            rodar("docker", "push", "-q", f"{repositorio}/porta:{self.etiqueta}")
            rodar("docker", "push", "-q", f"{repositorio}/testador:{self.etiqueta}")

            inicio = time.monotonic()
            serial = ""
            desligado = False
            while FIM not in serial:
                if time.monotonic() - inicio > PRAZO_DOS_TESTES:
                    print("a testadora não terminou no prazo")
                    return None
                if DESLIGUE in serial and not desligado:
                    # Pelo plano de controle: nenhuma entrada nas VMs é aberta para isso (spec 33).
                    rodar("gcloud", "compute", "instances", "stop", "no-b", "--async", f"--zone={self.zona}",
                          f"--project={self.projeto}")
                    desligado = True
                time.sleep(10)
                serial = self.serial("testadora")
                print(f"  esperando a testadora ({time.monotonic() - inicio:.0f} s)", flush=True)

            codificada, saida = trecho(serial, "=== novo-db: medicao ===\n", "=== novo-db: medicao saiu com ")
            medicao = base64.b64decode("".join(codificada.split())).decode("utf-8").strip()
            print(medicao)
            if saida != "0":
                # Sem medição, o arquivo não é gravado; o que ajuda a entender a falha vem antes do destroy.
                erros, _ = trecho(serial, "=== novo-db: erros ===\n", FIM)
                print(f"a medição saiu com {saida}:\n{erros}")
                for no in nos:
                    print(f"--- fim da porta serial de {no} ---")
                    print("\n".join(self.serial(no).splitlines()[-30:]))
                return None
            return medicao
        finally:
            if "--manter" in sys.argv:
                print("--manter: a infraestrutura continua no ar; derrube com terraform destroy em nuvem/")
            else:
                # Uma segunda tentativa: um recurso que ainda está sendo criado pode recusar a primeira.
                try:
                    rodar("terraform", "destroy", "-input=false", "-auto-approve", *variaveis, cwd=AQUI)
                except subprocess.CalledProcessError:
                    time.sleep(30)
                    rodar("terraform", "destroy", "-input=false", "-auto-approve", *variaveis, cwd=AQUI)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    projeto = argumento("--projeto") or rodar("gcloud", "config", "get-value", "project", capturar=True).strip()
    zona = argumento("--zona", "us-central1-a")
    zona_da_replica = argumento("--zona-da-replica", "") or ""
    local_do_balde(zona, zona_da_replica)
    maquina = argumento("--maquina", "e2-standard-2")
    etiqueta = rodar("git", "rev-parse", "--short", "HEAD", capturar=True).strip()
    arranjos = []
    for item in (argumento("--arranjos") or "").split(","):
        if item:
            numero, _, testadora = item.partition(":")
            arranjos.append((int(numero), testadora or TESTADORA_DOS_ARRANJOS))
    if arranjos:
        descricao = ", ".join(f"{n} nó(s) com testadora {t}" for n, t in arranjos)
        print(f"Projeto {projeto}, zona {zona}: um ciclo por arranjo ({descricao}), nós {maquina}, VMs spot; cada "
              "ciclo cria e derruba uma VPC, um repositório de imagens e um balde.")
    else:
        onde = f", a réplica de B em {zona_da_replica}" if zona_da_replica else ""
        print(f"Projeto {projeto}, zona {zona}{onde}: 5 VMs spot {maquina}, uma VPC, um repositório de imagens e um "
              "balde.")
    if "--sim" not in sys.argv and input("Criar? [s/N] ").strip().lower() != "s":
        return 1

    rodar("terraform", "init", "-input=false", "-upgrade", cwd=AQUI)
    rodada = Rodada(projeto, zona, maquina, etiqueta, zona_da_replica)
    codigo = 1
    try:
        if not arranjos:
            medicao = rodada.ciclo(0, "", NOS_DA_TROCA)
            if medicao is None:
                return 1
            destino = destino_livre("nuvem")
            destino.write_text(
                f"{medicao}\n\nGerado por `python nuvem/rodar.py` (specs 31, 33 e 41), commit {etiqueta}, com 5 VMs "
                f"spot `{maquina}` em `{zona}`"
                + (f", a réplica de B em `{zona_da_replica}`" if zona_da_replica else "")
                + ", criadas para a rodada e derrubadas no fim.\n",
                encoding="utf-8", newline="\n")
        else:
            partes = [f"# Vazão em máquinas separadas — {datetime.date.today().isoformat()}\n",
                      f"Gerado por `python nuvem/rodar.py --arranjos` (spec 37), commit {etiqueta}, em `{zona}`. Cada "
                      f"arranjo sobe os seus nós (VMs spot `{maquina}`, disco pd-balanced, uma por nó) e a testadora, "
                      "mede, e é derrubado antes do seguinte. As três partições do banco são as mesmas em todos os "
                      "arranjos, e não há réplica.\n"]
            falhas = 0
            for numero, testadora in arranjos:
                medicao = rodada.ciclo(numero, testadora, tuple(f"no-{n}" for n in "abc"[:numero]))
                if medicao is None:
                    falhas += 1
                    partes.append(f"## {numero} nó(s), testadora {testadora}\n\nA medição falhou nesta rodada.\n")
                else:
                    partes.append(medicao + "\n")
            destino = destino_livre("nuvem-vazao")
            destino.write_text("\n".join(partes), encoding="utf-8", newline="\n")
            if falhas:
                print(f"{falhas} arranjo(s) falharam")
                print(f"gravado em {destino}")
                return 1
        print(f"gravado em {destino}")
        codigo = 0
    finally:
        if "--manter" not in sys.argv:
            restante = rodar("terraform", "state", "list", capturar=True, cwd=AQUI).strip()
            print("estado vazio: nada ficou no ar" if not restante else f"AINDA NO ESTADO:\n{restante}")
            if restante:
                codigo = 1
    return codigo


if __name__ == "__main__":
    sys.exit(main())
