//! Matemática de color de graycard. Sin entrada ni salida: recibe medidas y devuelve modelos.

pub mod camera;
pub mod correction;
pub mod curve;
pub mod delta_e;
pub mod display;
pub mod matrix;
pub mod space;

pub use camera::{CameraMatrix, CameraSample};
pub use correction::{Correction, Target, common_white, correct};
pub use curve::ToneCurve;
pub use delta_e::{ciede2000, delta_e, noise_in_delta_e};
pub use display::{ControlReport, DisplayModel, Drift, Measurement, Verdict, remove_drift};
pub use matrix::Mat3;
pub use space::{Chromaticity, D50, D65, Lab, Xyz, srgb_to_xyz};

/// Por qué no se puede ajustar o corregir algo con las medidas dadas.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ColorError {
    #[error("the matrix cannot be inverted: the measured colors are not independent")]
    Singular,
    #[error("not enough measurements: {0}")]
    MissingData(&'static str),
    #[error("a measurement is not a finite number")]
    NotFinite,
    #[error("the display cannot reach the requested white")]
    WhiteOutOfReach,
}
