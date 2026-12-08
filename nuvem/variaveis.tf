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

variable "zona_da_replica" {
  description = "A zona da VM da réplica do nó B (spec 41); vazia, a mesma dos nós."
  type        = string
  default     = ""
}

variable "local_do_balde" {
  description = "O local do balde do arrendamento (spec 41): multirregional, como US, quando a réplica está em outra região; vazio, a região dos nós."
  type        = string
  default     = ""
}

variable "tipo_de_maquina" {
  type    = string
  default = "e2-standard-2"
}

variable "tipo_da_testadora" {
  description = "A máquina da testadora; vazia, a mesma dos nós."
  type        = string
  default     = ""
}

variable "arranjo" {
  description = "0: a rodada das specs 31 e 33. 1 a 3: só os nós do arranjo, e a testadora mede a vazão (spec 37)."
  type        = number
  default     = 0
  validation {
    condition     = contains([0, 1, 2, 3], var.arranjo)
    error_message = "arranjo é 0, 1, 2 ou 3."
  }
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
