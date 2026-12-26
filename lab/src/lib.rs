//! Análisis del experimento de la Fase 0 sobre los CSV que saca la app del iPhone.

pub mod analysis;
pub mod run;

pub use run::{Role, Run, Shot};

#[derive(Debug, thiserror::Error)]
pub enum LabError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("line {line}: {problem}")]
    Csv { line: usize, problem: String },
    #[error("{0}")]
    Unusable(String),
    #[error(transparent)]
    Color(#[from] gc_color::ColorError),
    #[error(transparent)]
    Icc(#[from] gc_icc::IccError),
}
