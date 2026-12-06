variable "projeto" {
  description = "O projeto GCP onde a rodada acontece; o rodar.py usa o do gcloud."
  type        = string
}

variable "regiao" {
  type    = string
  default = "us-central1"
}

variable "zona" {
  type    = string
  default = "us-central1-a"
}

variable "tipo_de_maquina" {
  type    = string
  default = "e2-standard-2"
}

variable "etiqueta" {
  description = "A etiqueta das imagens desta rodada (o commit)."
  type        = string
}

output "repositorio" {
  value = "${local.registro}/${var.projeto}/${google_artifact_registry_repository.imagens.repository_id}"
}

output "registro" {
  value = local.registro
}
