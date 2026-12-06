//! Núcleo de partição do ecossistema de informação.
//!
//! O comportamento é o da implementação de referência em Python, provado pela suíte em `conformidade/`.
//! O formato do registro está em `docs/formato-do-registro.md`.

pub mod acontecimento;
pub mod dominio;
pub mod ecossistema;
pub mod particao;
pub mod regras;
pub mod valor;

pub use acontecimento::{Acontecimento, Decisao, Entrada, Recusa};
pub use dominio::Dominio;
pub use ecossistema::{Ecossistema, Relogio, indice_da_particao};
pub use particao::Particao;
pub use valor::{TipoDeValor, Valor};
