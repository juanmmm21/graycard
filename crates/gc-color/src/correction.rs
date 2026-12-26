//! Curvas que llevan los grises de una pantalla a un blanco y una gamma comunes.

use crate::ColorError;
use crate::display::DisplayModel;
use crate::matrix::Mat3;
use crate::space::{Chromaticity, Xyz};

/// A qué blanco y con qué gamma se corrige.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub white: Xyz,
    pub gamma: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Correction {
    /// Para cada canal, el nivel que hay que mandar al panel para cada nivel pedido, de 0 a 1.
    pub curves: [Vec<f64>; 3],
    /// Luz de cada canal en el blanco corregido, de 0 a 1. El menor dice cuántos niveles se pierden.
    pub white_light: [f64; 3],
    /// Matriz de la pantalla ya corregida: es la que describe su perfil.
    pub corrected_matrix: Mat3,
    pub gamma: f64,
}

/// El blanco más luminoso, con ese tono, que alcanzan todas las pantallas.
///
/// # Errors
/// [`ColorError::MissingData`] sin pantallas y [`ColorError::WhiteOutOfReach`] si alguna no puede
/// dar ese tono.
pub fn common_white(models: &[DisplayModel], tone: Chromaticity) -> Result<Xyz, ColorError> {
    if models.is_empty() {
        return Err(ColorError::MissingData("there are no displays to match"));
    }
    let mut luminance = f64::INFINITY;
    for model in models {
        let inverse = model.matrix.inverse()?;
        let per_unit = inverse.apply(tone.with_luminance(1.0).0);
        let from_black = inverse.apply(model.black.0);
        for channel in 0..3 {
            if per_unit[channel] <= 0.0 {
                return Err(ColorError::WhiteOutOfReach);
            }
            luminance = luminance.min((1.0 + from_black[channel]) / per_unit[channel]);
        }
    }
    if luminance.is_finite() && luminance > 0.0 {
        Ok(tone.with_luminance(luminance))
    } else {
        Err(ColorError::WhiteOutOfReach)
    }
}

/// Curvas de `entries` puntos para que los grises de la pantalla sigan el objetivo.
///
/// El negro se queda como está: una pantalla no puede apagar más, y forzar su tono solo levantaría
/// las sombras.
///
/// # Errors
/// [`ColorError::WhiteOutOfReach`] si el blanco pide a algún canal más de lo que da.
pub fn correct(
    model: &DisplayModel,
    target: Target,
    entries: usize,
) -> Result<Correction, ColorError> {
    if entries < 2 {
        return Err(ColorError::MissingData("a curve needs two points or more"));
    }
    if !(target.gamma.is_finite() && target.gamma > 0.0 && target.white.is_finite()) {
        return Err(ColorError::NotFinite);
    }
    let needed = model
        .matrix
        .inverse()?
        .apply(target.white.minus(model.black).0);
    // La millonésima es el redondeo de `common_white`, que deja un canal justo a tope.
    if needed.iter().any(|v| !(0.0..=1.0 + 1e-6).contains(v)) {
        return Err(ColorError::WhiteOutOfReach);
    }
    let white_light = needed.map(|v| v.min(1.0));
    let curves = std::array::from_fn(|channel| {
        (0..entries)
            .map(|i| {
                let level = i as f64 / (entries - 1) as f64;
                model.curves[channel].drive(white_light[channel] * level.powf(target.gamma))
            })
            .collect()
    });
    Ok(Correction {
        curves,
        white_light,
        corrected_matrix: model.matrix.times(&Mat3::diagonal(white_light)),
        gamma: target.gamma,
    })
}

impl Correction {
    /// Nivel que sale hacia el panel cuando una aplicación pide `drive`.
    #[must_use]
    pub fn apply(&self, drive: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|channel| {
            let curve = &self.curves[channel];
            let position = drive[channel].clamp(0.0, 1.0) * (curve.len() - 1) as f64;
            let low = (position.floor() as usize).min(curve.len() - 2);
            curve[low] + (curve[low + 1] - curve[low]) * (position - low as f64)
        })
    }
}
