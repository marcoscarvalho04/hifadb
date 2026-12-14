//! Núcleo de partição do ecossistema de informação.
//!
//! O comportamento é o da implementação de referência em Python, provado pela suíte em `conformidade/`.
//! O formato do registro está em `docs/formato-do-registro.md`.

pub mod acontecimento;
mod arquivos;
pub mod avisos;
pub mod busca;
pub mod cartorio;
pub mod colunar;
pub mod consulta;
pub mod cotas;
pub mod dominio;
pub mod ecossistema;
pub mod encaminhador;
pub mod fluxo;
pub mod fotografia;
pub mod inferencia;
pub mod particao;
pub mod regras;
pub mod segmentos;
pub mod valor;
pub mod vetores;
pub mod vista;
pub mod vizinhanca;

pub use acontecimento::{Acontecimento, Decisao, Entrada, Recusa};
pub use avisos::{Aviso, Avisos, Inscricao};
pub use busca::{Achado, Busca};
pub use cartorio::{Acordo, Cartorio};
pub use colunar::{Agregado, Colunar, Linha, Ordem, PorEntidade, Ranking, Totais, Vigente};
pub use consulta::{
    Agrupamento, Chave, Grupo, Interrupcao, Orcamento, Resultado, Travessia, atravessar,
};
pub use dominio::Dominio;
pub use ecossistema::{
    Ecossistema, Opcoes, Relogio, indice_da_particao, particao_do_acontecimento,
    particoes_dos_pedidos,
};
pub use encaminhador::Encaminhador;
pub use fluxo::{Leitor, Marca};
pub use inferencia::{Entendimento, Inferidor};
pub use particao::{Memoria, Particao};
pub use segmentos::gravar_atomicamente;
pub use valor::{TipoDeValor, Valor};
pub use vetores::{Indexacao, Lote, Semelhante, Vetores};
pub use vista::Vista;
pub use vizinhanca::{Filtro, Ligacao, Vizinhanca};
