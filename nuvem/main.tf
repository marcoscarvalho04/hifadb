# Os três nós da porta em VMs spot, uma por nó, a réplica do nó B em outra, e a testadora, na mesma VPC (specs 31 e
# 33). O arrendamento de B e da réplica fica num balde do GCS. Com `arranjo` de 1 a 3 (spec 37), sobem só os nós do
# arranjo, sem réplica, e a testadora mede a vazão. Sobe e desce com nuvem/rodar.py; nada aqui fica no ar depois da
# rodada. Com `zona_da_replica` em outra região (spec 41), a réplica de B fica lá, numa sub-rede da mesma VPC, o
# balde é multirregional, e as configurações chamam os nós pelo nome interno completo.

terraform {
  required_version = ">= 1.6"
  required_providers {
    google = {
      source  = "hashicorp/google"
      version = "~> 6.0"
    }
  }
}

provider "google" {
  project = var.projeto
  region  = var.regiao
  zone    = var.zona
  default_labels = {
    novo-db = "testes"
  }
}

locals {
  registro = "${var.regiao}-docker.pkg.dev"
  imagens  = "${local.registro}/${var.projeto}/${google_artifact_registry_repository.imagens.repository_id}"
  porta    = "${local.imagens}/porta:${var.etiqueta}"
  testador = "${local.imagens}/testador:${var.etiqueta}"
  config   = "${path.module}/../implantacao/config"
  # A réplica de B em outra zona, talvez em outra região (spec 41).
  zona_da_replica   = var.zona_da_replica == "" ? var.zona : var.zona_da_replica
  regiao_da_replica = regex("^(.*)-[a-z]$", local.zona_da_replica)[0]
  outra_regiao      = local.regiao_da_replica != var.regiao
  outra_zona        = local.zona_da_replica != var.zona
  zona_de           = { "no-a" = var.zona, "no-b" = var.zona, "no-c" = var.zona, "no-b-replica" = local.zona_da_replica }
  # O DNS interno por zona só resolve o nome curto na própria zona: com a réplica em outra zona, os nós se chamam pelo
  # nome completo.
  endereco_de = { for no, zona in local.zona_de : no => local.outra_zona ? "${no}.${zona}.c.${var.projeto}.internal:7000" : "${no}:7000" }
  # B e a réplica disputam o arrendamento no balde, e não num volume (spec 33).
  arrendamento = {
    gcs = { balde = google_storage_bucket.arrendamento.name, prefixo = "no-b" }
    # O GCS aceita uma gravação por segundo no mesmo objeto: com 6 s, a renovação regrava a cada 1,5 s, e duas
    # renovações perdidas ainda cabem na validade.
    duracao_ms = 6000
  }
  # As três partições do banco em um, dois e três nós (spec 37). O 3 é o mapa de implantacao/config, sem a réplica.
  mapas = {
    1 = { a = ["banco/p0", "banco/p1", "banco/p2", "marketplace/p0", "cartorio/p0"] }
    2 = { a = ["banco/p0", "banco/p1", "cartorio/p0"], b = ["banco/p2", "marketplace/p0"] }
    3 = { a = ["banco/p0", "cartorio/p0"], b = ["banco/p1"], c = ["banco/p2", "marketplace/p0"] }
  }
  base = jsondecode(local.configuracao["no-a"])
  # As configurações de implantacao/config com os endereços desta rodada, e a região de cada nó.
  configuracao = {
    for arquivo in ["no-a", "no-b-com-replica", "no-b-replica", "no-c"] : arquivo => replace(replace(replace(replace(
      file("${local.config}/${arquivo}.json"),
      "\"no-b-replica:7000\"", "\"${local.endereco_de["no-b-replica"]}\""),
      "\"no-a:7000\"", "\"${local.endereco_de["no-a"]}\""),
      "\"no-b:7000\"", "\"${local.endereco_de["no-b"]}\""),
    "\"no-c:7000\"", "\"${local.endereco_de["no-c"]}\"")
  }
  # A configuração de cada nó do arranjo: a de no-a.json com o nome do nó e o mapa trocados.
  nos_do_arranjo = var.arranjo == 0 ? {} : {
    for no, _ in local.mapas[var.arranjo] : "no-${no}" => jsonencode(merge(local.base, {
      nos = merge(local.base.nos, {
        este = no
        mapa = { for m, particoes in local.mapas[var.arranjo] : m => { endereco = "no-${m}:7000", particoes = particoes } }
      })
    }))
  }
  # O que a testadora mede: a rodada das specs 31 e 33, ou só a vazão do arranjo.
  contra = var.arranjo == 0 ? "a=${local.endereco_de["no-a"]},b=${local.endereco_de["no-b"]},c=${local.endereco_de["no-c"]}" : join(",", [
    for no in sort(keys(local.mapas[var.arranjo])) : "${no}=no-${no}:7000"
  ])
  medicao           = var.arranjo == 0 ? "--leitura-remota ${local.endereco_de["no-b-replica"]} --troca b" : "--vazao 3"
  mapa_da_testadora = var.arranjo == 0 ? local.configuracao["no-a"] : local.nos_do_arranjo["no-a"]
  nos = var.arranjo != 0 ? local.nos_do_arranjo : {
    "no-a" = jsonencode(merge(jsondecode(local.configuracao["no-a"]), { regiao = var.regiao }))
    "no-b" = jsonencode(merge(jsondecode(local.configuracao["no-b-com-replica"]), {
      arrendamento = merge(local.arrendamento, { dono = "no-b" })
      regiao       = var.regiao
    }))
    "no-b-replica" = jsonencode(merge(jsondecode(local.configuracao["no-b-replica"]), {
      arrendamento = merge(local.arrendamento, { dono = "no-b-replica" })
      regiao       = local.regiao_da_replica
    }))
    "no-c" = jsonencode(merge(jsondecode(local.configuracao["no-c"]), { regiao = var.regiao }))
  }
}

# As APIs ficam ligadas no destroy: desligar uma API que o projeto já usava quebraria outra coisa.
resource "google_project_service" "api" {
  for_each = toset([
    "compute.googleapis.com", "artifactregistry.googleapis.com", "iam.googleapis.com", "storage.googleapis.com",
  ])
  service            = each.value
  disable_on_destroy = false
}

resource "google_artifact_registry_repository" "imagens" {
  repository_id = "novo-db-testes"
  format        = "DOCKER"
  location      = var.regiao
  depends_on    = [google_project_service.api]
}

# A conta das VMs: só lê as imagens do repositório.
resource "google_service_account" "vms" {
  account_id   = "novo-db-testes"
  display_name = "VMs de teste do novo-db (spec 31)"
  depends_on   = [google_project_service.api]
}

resource "google_artifact_registry_repository_iam_member" "leitura" {
  repository = google_artifact_registry_repository.imagens.name
  location   = var.regiao
  role       = "roles/artifactregistry.reader"
  member     = "serviceAccount:${google_service_account.vms.email}"
}

# O arrendamento do nó B e da réplica dele (spec 33). O destroy apaga o balde com o que estiver nele.
resource "google_storage_bucket" "arrendamento" {
  name                        = "${var.projeto}-novo-db-arrendamento"
  location                    = var.local_do_balde == "" ? var.regiao : var.local_do_balde
  force_destroy               = true
  uniform_bucket_level_access = true
  public_access_prevention    = "enforced"
  depends_on                  = [google_project_service.api]
}

# A conta das VMs lê e grava objetos só neste balde: o papel é dado no balde, não no projeto.
resource "google_storage_bucket_iam_member" "arrendamento" {
  bucket = google_storage_bucket.arrendamento.name
  role   = "roles/storage.objectAdmin"
  member = "serviceAccount:${google_service_account.vms.email}"
}

resource "google_compute_network" "rede" {
  name                    = "novo-db-testes"
  auto_create_subnetworks = false
  depends_on              = [google_project_service.api]
}

# Sem IP externo, as VMs chegam ao Artifact Registry pelo acesso privado às APIs do Google.
resource "google_compute_subnetwork" "nos" {
  name                     = "novo-db-testes"
  network                  = google_compute_network.rede.id
  ip_cidr_range            = "10.10.0.0/24"
  private_ip_google_access = true
}

# A sub-rede da réplica, quando ela está em outra região (spec 41): uma VPC é global, a sub-rede é por região.
resource "google_compute_subnetwork" "replica" {
  count                    = local.outra_regiao ? 1 : 0
  name                     = "novo-db-testes-replica"
  network                  = google_compute_network.rede.id
  region                   = local.regiao_da_replica
  ip_cidr_range            = "10.10.1.0/24"
  private_ip_google_access = true
}

# A única entrada aberta: a porta 7000, de dentro da sub-rede. Não há SSH; a testadora fala pela porta serial.
resource "google_compute_firewall" "porta" {
  name          = "novo-db-testes-porta"
  network       = google_compute_network.rede.id
  direction     = "INGRESS"
  source_ranges = concat([google_compute_subnetwork.nos.ip_cidr_range], google_compute_subnetwork.replica[*].ip_cidr_range)
  target_tags   = ["novo-db"]
  allow {
    protocol = "tcp"
    ports    = ["7000"]
  }
}

resource "google_compute_instance" "no" {
  for_each     = local.nos
  name         = each.key
  machine_type = var.tipo_de_maquina
  zone         = lookup(local.zona_de, each.key, var.zona)
  tags         = ["novo-db"]

  boot_disk {
    initialize_params {
      image = "cos-cloud/cos-stable"
      size  = 20
      type  = "pd-balanced"
    }
  }

  network_interface {
    # A sub-rede é da região: só a réplica em outra região fica na dela.
    subnetwork = local.outra_regiao && each.key == "no-b-replica" ? google_compute_subnetwork.replica[0].id : google_compute_subnetwork.nos.id
  }

  scheduling {
    provisioning_model          = "SPOT"
    preemptible                 = true
    automatic_restart           = false
    instance_termination_action = "STOP"
  }

  service_account {
    email  = google_service_account.vms.email
    scopes = ["cloud-platform"]
  }

  metadata = {
    user-data = templatefile("${path.module}/no.yaml.tftpl", {
      registro = local.registro
      imagem   = local.porta
      no       = base64encode(each.value)
      dominio  = filebase64("${local.config}/dominio.json")
    })
  }

  depends_on = [
    google_artifact_registry_repository_iam_member.leitura,
    google_storage_bucket_iam_member.arrendamento,
    google_compute_firewall.porta,
  ]
}

resource "google_compute_instance" "testadora" {
  name         = "testadora"
  machine_type = coalesce(var.tipo_da_testadora, var.tipo_de_maquina)
  tags         = ["novo-db"]

  boot_disk {
    initialize_params {
      image = "cos-cloud/cos-stable"
      size  = 20
    }
  }

  network_interface {
    subnetwork = google_compute_subnetwork.nos.id
  }

  scheduling {
    provisioning_model          = "SPOT"
    preemptible                 = true
    automatic_restart           = false
    instance_termination_action = "STOP"
  }

  service_account {
    email  = google_service_account.vms.email
    scopes = ["cloud-platform"]
  }

  metadata = {
    user-data = templatefile("${path.module}/testadora.yaml.tftpl", {
      registro = local.registro
      imagem   = local.testador
      contra   = local.contra
      medicao  = local.medicao
      mapa     = base64encode(local.mapa_da_testadora)
      rotulo   = var.arranjo == 0 ? "${var.tipo_de_maquina} em ${var.zona}, VMs spot com Container-Optimized OS e disco pd-balanced; o nó B exige a cópia na réplica, em outra VM${local.outra_regiao ? " na zona ${local.zona_da_replica}" : ""}, e o arrendamento dos dois fica num balde do GCS em ${var.local_do_balde == "" ? var.regiao : var.local_do_balde}" : "${var.arranjo} nó(s) ${var.tipo_de_maquina}, testadora ${coalesce(var.tipo_da_testadora, var.tipo_de_maquina)}, em ${var.zona}"
    })
  }

  depends_on = [google_compute_instance.no]
}
