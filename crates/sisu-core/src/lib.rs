//! Núcleo do SISU: domínio, regra de alocação, banco SQLite, importação CSV,
//! PDFs e exportação. Não depende da interface gráfica, então é testável
//! sem tela.

pub mod allocation;
pub mod csv_import;
pub mod db;
pub mod error;
pub mod export;
pub mod model;
pub mod pdf;
pub mod reports;
pub mod service;

pub use error::{Error, Result};
pub use model::*;
pub use service::Sisu;
