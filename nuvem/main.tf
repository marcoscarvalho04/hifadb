# Os três nós da porta em VMs spot, uma por nó, e a testadora, na mesma VPC (spec 31). Sobe e desce com
# nuvem/rodar.py; nada aqui fica no ar depois da rodada.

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
  nos      = toset(["a", "b", "c"])
}

# As APIs ficam ligadas no destroy: desligar uma API que o projeto já usava quebraria outra coisa.
resource "google_project_service" "api" {
  for_each           = toset(["compute.googleapis.com", "artifactregistry.googleapis.com", "iam.googleapis.com"])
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

# A única entrada aberta: a porta 7000, de dentro da sub-rede. Não há SSH; a testadora fala pela porta serial.
resource "google_compute_firewall" "porta" {
  name          = "novo-db-testes-porta"
  network       = google_compute_network.rede.id
  direction     = "INGRESS"
  source_ranges = [google_compute_subnetwork.nos.ip_cidr_range]
  target_tags   = ["novo-db"]
  allow {
    protocol = "tcp"
    ports    = ["7000"]
  }
}

resource "google_compute_instance" "no" {
  for_each     = local.nos
  name         = "no-${each.key}"
  machine_type = var.tipo_de_maquina
  tags         = ["novo-db"]

  boot_disk {
    initialize_params {
      image = "cos-cloud/cos-stable"
      size  = 20
      type  = "pd-balanced"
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
    user-data = templatefile("${path.module}/no.yaml.tftpl", {
      registro = local.registro
      imagem   = local.porta
      no       = filebase64("${local.config}/no-${each.key}.json")
      dominio  = filebase64("${local.config}/dominio.json")
    })
  }

  depends_on = [google_artifact_registry_repository_iam_member.leitura, google_compute_firewall.porta]
}

resource "google_compute_instance" "testadora" {
  name         = "testadora"
  machine_type = var.tipo_de_maquina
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
      rotulo   = "${var.tipo_de_maquina} em ${var.zona}, VMs spot com Container-Optimized OS e disco pd-balanced"
    })
  }

  depends_on = [google_compute_instance.no]
}
