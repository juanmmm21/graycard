//! Modelo de una pantalla: negro, una curva por canal y una matriz.

use crate::ColorError;
use crate::curve::ToneCurve;
use crate::delta_e::{delta_e, noise_in_delta_e};
use crate::matrix::{Mat3, dot, least_squares, norm};
use crate::space::Xyz;

/// Un parche medido, en el orden en que se enseñó.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    /// Nivel pedido a cada canal, de 0 a 1.
    pub drive: [f64; 3],
    pub xyz: Xyz,
    /// Desviación típica de cada componente.
    pub sigma: [f64; 3],
}

impl Measurement {
    #[must_use]
    pub fn is_white(&self) -> bool {
        self.drive.iter().all(|d| *d >= 1.0)
    }

    #[must_use]
    pub fn is_black(&self) -> bool {
        self.drive.iter().all(|d| *d <= 0.0)
    }
}

/// Cuánto cambió el blanco a lo largo de la secuencia.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    /// Mayor separación entre dos blancos, en ΔE2000.
    pub worst: f64,
}

/// Quita la deriva apoyándose en los blancos repetidos: entre dos, se supone que cambia a ritmo
/// constante.
///
/// # Errors
/// [`ColorError::MissingData`] si no hay ningún blanco con luz.
pub fn remove_drift(measurements: &[Measurement]) -> Result<(Vec<Measurement>, Drift), ColorError> {
    let whites: Vec<(usize, Xyz)> = measurements
        .iter()
        .enumerate()
        .filter(|(_, m)| m.is_white())
        .map(|(i, m)| (i, m.xyz))
        .collect();
    let Some((_, reference)) = whites.first().copied() else {
        return Err(ColorError::MissingData("the sequence has no white"));
    };
    if whites
        .iter()
        .any(|(_, w)| !w.is_finite() || w.0.iter().any(|v| *v <= 0.0))
    {
        return Err(ColorError::MissingData("a white patch gives no light"));
    }
    let worst = whites
        .iter()
        .flat_map(|(_, a)| whites.iter().map(|(_, b)| delta_e(*a, *b, reference)))
        .fold(0.0, f64::max);

    let white_at = |index: usize| -> [f64; 3] {
        let next = whites.partition_point(|(i, _)| *i < index);
        let after = whites[next.min(whites.len() - 1)];
        let before = whites[next.saturating_sub(1)];
        if after.0 <= before.0 {
            return before.1.0;
        }
        let t = ((index as f64 - before.0 as f64) / (after.0 - before.0) as f64).clamp(0.0, 1.0);
        std::array::from_fn(|c| before.1.0[c] + t * (after.1.0[c] - before.1.0[c]))
    };
    let steady = measurements
        .iter()
        .enumerate()
        .map(|(index, m)| {
            let now = white_at(index);
            let factor: [f64; 3] = std::array::from_fn(|c| reference.0[c] / now[c]);
            Measurement {
                drive: m.drive,
                xyz: Xyz(std::array::from_fn(|c| m.xyz.0[c] * factor[c])),
                sigma: std::array::from_fn(|c| m.sigma[c] * factor[c]),
            }
        })
        .collect();
    Ok((steady, Drift { worst }))
}

/// Pantalla que suma sus tres canales de forma independiente.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayModel {
    pub black: Xyz,
    pub curves: [ToneCurve; 3],
    /// Luz lineal de cada canal (de 0 a 1) a XYZ, sin el negro.
    pub matrix: Mat3,
}

impl DisplayModel {
    /// Ajusta el modelo. Hacen falta un negro y, de cada canal solo, su nivel máximo y al menos
    /// otros dos; los grises y mezclas que haya afinan la matriz.
    ///
    /// # Errors
    /// Si falta alguna de esas medidas o los colores no permiten despejar la matriz.
    pub fn fit(measurements: &[Measurement]) -> Result<Self, ColorError> {
        if measurements.iter().any(|m| !m.xyz.is_finite()) {
            return Err(ColorError::NotFinite);
        }
        let black = mean(measurements.iter().filter(|m| m.is_black()))
            .ok_or(ColorError::MissingData("the sequence has no black"))?;
        let ramps = [0, 1, 2].map(|channel| fit_channel(measurements, channel, black));
        let [red, green, blue] = ramps;
        let curves = [red?, green?, blue?];

        let brightest = measurements.iter().map(|m| m.xyz.y()).fold(0.0, f64::max);
        let rows: Vec<_> = measurements
            .iter()
            .filter(|m| !m.is_black())
            .map(|m| {
                let light = std::array::from_fn(|c| curves[c].light(m.drive[c]));
                let output = m.xyz.minus(black).0;
                (light, output, 1.0 / (norm(output) + 0.02 * brightest))
            })
            .collect();
        Ok(Self {
            black,
            matrix: least_squares(&rows)?,
            curves,
        })
    }

    #[must_use]
    pub fn predict(&self, drive: [f64; 3]) -> Xyz {
        let light = std::array::from_fn(|c| self.curves[c].light(drive[c]));
        Xyz(self.matrix.apply(light)).plus(self.black)
    }

    #[must_use]
    pub fn white(&self) -> Xyz {
        self.predict([1.0; 3])
    }

    /// Compara lo que predice el modelo con parches que no vio al ajustarse.
    ///
    /// # Errors
    /// [`ColorError::MissingData`] si no hay parches de control.
    pub fn check(&self, control: &[Measurement]) -> Result<ControlReport, ColorError> {
        if control.is_empty() {
            return Err(ColorError::MissingData("there are no control patches"));
        }
        let white = self.white();
        let errors = control
            .iter()
            .map(|m| ControlError {
                drive: m.drive,
                delta_e: delta_e(self.predict(m.drive), m.xyz, white),
                uncertainty: noise_in_delta_e(m.xyz, m.sigma, white),
            })
            .collect();
        Ok(ControlReport { errors })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlError {
    pub drive: [f64; 3],
    pub delta_e: f64,
    /// Lo que puede moverse la medida solo por ruido, en ΔE2000.
    pub uncertainty: f64,
}

/// Si el modelo sirve para corregir esta pantalla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Fits,
    /// La pantalla no suma sus canales como dice el modelo: corregirla la empeoraría.
    DoesNotFit,
    /// Hay demasiado ruido para saberlo.
    TooNoisy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ControlReport {
    pub errors: Vec<ControlError>,
}

impl ControlReport {
    /// Límites de ΔE2000, puestos a ojo antes de medir pantallas de verdad.
    pub const MEAN_LIMIT: f64 = 2.0;
    pub const MAX_LIMIT: f64 = 5.0;

    #[must_use]
    pub fn mean(&self) -> f64 {
        self.errors.iter().map(|e| e.delta_e).sum::<f64>() / self.errors.len() as f64
    }

    #[must_use]
    pub fn max(&self) -> f64 {
        self.errors.iter().map(|e| e.delta_e).fold(0.0, f64::max)
    }

    #[must_use]
    pub fn mean_uncertainty(&self) -> f64 {
        self.errors.iter().map(|e| e.uncertainty).sum::<f64>() / self.errors.len() as f64
    }

    #[must_use]
    pub fn verdict(&self) -> Verdict {
        if self.mean_uncertainty() > Self::MEAN_LIMIT {
            Verdict::TooNoisy
        } else if self.mean() > Self::MEAN_LIMIT || self.max() > Self::MAX_LIMIT {
            Verdict::DoesNotFit
        } else {
            Verdict::Fits
        }
    }
}

fn mean<'a>(measurements: impl Iterator<Item = &'a Measurement>) -> Option<Xyz> {
    let (sum, count) = measurements.fold((Xyz([0.0; 3]), 0.0), |(sum, n), m| {
        (sum.plus(m.xyz), n + 1.0)
    });
    (count > 0.0).then(|| sum.scaled(1.0 / count))
}

fn fit_channel(
    measurements: &[Measurement],
    channel: usize,
    black: Xyz,
) -> Result<ToneCurve, ColorError> {
    let alone = |m: &&Measurement| (0..3).all(|c| (c == channel) == (m.drive[c] > 0.0));
    let full = mean(
        measurements
            .iter()
            .filter(alone)
            .filter(|m| m.drive[channel] >= 1.0),
    )
    .ok_or(ColorError::MissingData(
        "each channel needs its full level alone",
    ))?
    .minus(black);
    // Proyectar sobre el color del canal aprovecha las tres componentes y no solo la mayor.
    let points: Vec<(f64, f64)> = measurements
        .iter()
        .filter(alone)
        .map(|m| {
            let light = dot(m.xyz.minus(black).0, full.0) / dot(full.0, full.0);
            (m.drive[channel], light)
        })
        .collect();
    ToneCurve::fit(&points)
}
