//! Perfiles ICC de pantalla: matriz, gamma y curvas para la tarjeta gráfica (`vcgt`).
//!
//! Se escribe ICC v4 y se lee v2 o v4. Solo se tratan los perfiles de matriz, que son los que
//! describen un monitor; los de tablas (`A2B0`) se rechazan.

mod reader;
mod writer;

pub use reader::{Curve, Profile, read};
pub use writer::{DisplayProfile, write};

/// Curvas de la tarjeta gráfica: de nivel pedido a nivel enviado, en 16 bits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoCurves {
    channels: [Vec<u16>; 3],
}

impl VideoCurves {
    /// # Errors
    /// [`IccError::BadCurves`] si los canales no miden lo mismo o no caben en la etiqueta.
    pub fn new(channels: [Vec<u16>; 3]) -> Result<Self, IccError> {
        let entries = channels[0].len();
        if channels.iter().any(|c| c.len() != entries) || !(2..=65_535).contains(&entries) {
            return Err(IccError::BadCurves);
        }
        Ok(Self { channels })
    }

    /// # Errors
    /// Los de [`VideoCurves::new`], y también si algún nivel no está entre 0 y 1.
    pub fn from_levels(channels: &[Vec<f64>; 3]) -> Result<Self, IccError> {
        if channels.iter().flatten().any(|v| !(0.0..=1.0).contains(v)) {
            return Err(IccError::BadCurves);
        }
        Self::new(
            channels
                .each_ref()
                .map(|c| c.iter().map(|v| (v * 65_535.0).round() as u16).collect()),
        )
    }

    #[must_use]
    pub fn channels(&self) -> &[Vec<u16>; 3] {
        &self.channels
    }

    #[must_use]
    pub fn entries(&self) -> usize {
        self.channels[0].len()
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum IccError {
    #[error("the video card curves must have the same length, from 2 to 65535 levels in range")]
    BadCurves,
    #[error("the display matrix cannot be stored in a profile")]
    BadMatrix,
    #[error("the gamma cannot be stored in a profile")]
    BadGamma,
    #[error("the file is not a valid ICC profile: {0}")]
    Malformed(&'static str),
    #[error("this kind of profile is not supported: {0}")]
    Unsupported(&'static str),
}

/// Posición y tamaño de las piezas fijas del formato.
mod layout {
    pub const HEADER: usize = 128;
    pub const TAG_ENTRY: usize = 12;
}
