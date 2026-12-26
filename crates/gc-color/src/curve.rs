//! Curva de un canal: qué fracción de su luz máxima da para cada nivel.

use crate::ColorError;

/// Exponente con el que se guardan los puntos. No supone que la pantalla sea gamma 2,2: solo
/// endereza la curva para que interpolar entre pocos puntos no invente luz en las sombras.
const STRAIGHTEN: f64 = 2.2;

/// Curva creciente de 0 a 1.
#[derive(Debug, Clone, PartialEq)]
pub struct ToneCurve {
    /// Pares (nivel, luz enderezada), por nivel creciente; el primero es (0, 0) y el último (1, 1).
    knots: Vec<(f64, f64)>,
}

impl ToneCurve {
    /// Ajusta la curva a pares (nivel, luz). Lo que el ruido haga bajar se aplana, porque una
    /// curva que baja no se puede invertir.
    ///
    /// # Errors
    /// [`ColorError::MissingData`] sin el nivel máximo o con menos de tres niveles, y
    /// [`ColorError::NotFinite`] si algún valor no es un número.
    pub fn fit(points: &[(f64, f64)]) -> Result<Self, ColorError> {
        if points.iter().any(|(d, l)| !d.is_finite() || !l.is_finite()) {
            return Err(ColorError::NotFinite);
        }
        let mut sorted: Vec<(f64, f64)> = points
            .iter()
            .copied()
            .filter(|(d, _)| *d > 0.0 && *d <= 1.0)
            .collect();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut levels: Vec<(f64, f64, f64)> = Vec::new();
        for (drive, light) in sorted {
            match levels.last_mut() {
                Some((last, sum, count)) if (*last - drive).abs() < 1e-9 => {
                    *sum += light;
                    *count += 1.0;
                }
                _ => levels.push((drive, light, 1.0)),
            }
        }
        if levels.len() < 3 {
            return Err(ColorError::MissingData(
                "each channel needs at least three levels",
            ));
        }
        let lights = rising(
            &levels
                .iter()
                .map(|(_, s, n)| (s / n, *n))
                .collect::<Vec<_>>(),
        );
        let top = match (levels.last(), lights.last()) {
            (Some((drive, ..)), Some(top)) if (*drive - 1.0).abs() < 1e-9 && *top > 0.0 => *top,
            _ => {
                return Err(ColorError::MissingData(
                    "each channel needs its full level, and it must give light",
                ));
            }
        };
        let mut knots = vec![(0.0, 0.0)];
        knots.extend(
            levels.iter().zip(&lights).map(|((drive, ..), light)| {
                (*drive, (light / top).max(0.0).powf(1.0 / STRAIGHTEN))
            }),
        );
        Ok(Self { knots })
    }

    /// Luz, de 0 a 1, para un nivel de 0 a 1.
    #[must_use]
    pub fn light(&self, drive: f64) -> f64 {
        let drive = drive.clamp(0.0, 1.0);
        let next = self
            .knots
            .partition_point(|(d, _)| *d < drive)
            .clamp(1, self.knots.len() - 1);
        let ((d0, l0), (d1, l1)) = (self.knots[next - 1], self.knots[next]);
        (l0 + (l1 - l0) * (drive - d0) / (d1 - d0)).powf(STRAIGHTEN)
    }

    /// Nivel más bajo que da esa luz.
    #[must_use]
    pub fn drive(&self, light: f64) -> f64 {
        let straight = light.clamp(0.0, 1.0).powf(1.0 / STRAIGHTEN);
        let next = self
            .knots
            .partition_point(|(_, l)| *l < straight)
            .clamp(1, self.knots.len() - 1);
        let ((d0, l0), (d1, l1)) = (self.knots[next - 1], self.knots[next]);
        if l1 <= l0 {
            return d0;
        }
        (d0 + (d1 - d0) * (straight - l0) / (l1 - l0)).clamp(0.0, 1.0)
    }
}

/// Serie que no baja más cercana a la dada (regresión isotónica por bloques).
fn rising(values: &[(f64, f64)]) -> Vec<f64> {
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (value, weight) in values {
        let mut block = (*value, *weight, 1);
        while let Some(last) = blocks.pop() {
            if last.0 <= block.0 {
                blocks.push(last);
                break;
            }
            let weight = last.1 + block.1;
            block = (
                (last.0 * last.1 + block.0 * block.1) / weight,
                weight,
                last.2 + block.2,
            );
        }
        blocks.push(block);
    }
    blocks
        .iter()
        .flat_map(|(value, _, count)| std::iter::repeat_n(*value, *count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sampled(gamma: f64) -> ToneCurve {
        let points: Vec<_> = (1..=8)
            .map(|i| f64::from(i) / 8.0)
            .map(|d| (d, 40.0 * d.powf(gamma)))
            .collect();
        ToneCurve::fit(&points).unwrap()
    }

    #[test]
    fn follows_curves_that_are_not_gamma_2_2() {
        for gamma in [1.8, 2.2, 2.6] {
            let curve = sampled(gamma);
            for i in 0..=50 {
                let drive = f64::from(i) / 50.0;
                let error = (curve.light(drive) - drive.powf(gamma)).abs();
                assert!(error < 0.004, "gamma {gamma}, level {drive}: {error}");
            }
        }
    }

    #[test]
    fn drive_undoes_light() {
        let curve = sampled(2.4);
        for i in 0..=100 {
            let drive = f64::from(i) / 100.0;
            assert!((curve.drive(curve.light(drive)) - drive).abs() < 1e-9);
        }
    }

    #[test]
    fn noise_that_goes_down_is_flattened() {
        let curve = ToneCurve::fit(&[(0.25, 0.10), (0.5, 0.08), (0.75, 0.5), (1.0, 1.0)]).unwrap();
        assert!((curve.light(0.25) - 0.09).abs() < 1e-9);
        assert!((curve.light(0.5) - 0.09).abs() < 1e-9);
        assert!(curve.drive(0.09).is_finite());
    }

    #[test]
    fn asks_for_the_full_level() {
        assert!(matches!(
            ToneCurve::fit(&[(0.2, 0.1), (0.4, 0.2), (0.6, 0.4)]),
            Err(ColorError::MissingData(_))
        ));
        assert_eq!(
            ToneCurve::fit(&[(0.2, f64::NAN), (0.4, 0.2), (1.0, 0.4)]),
            Err(ColorError::NotFinite)
        );
    }
}
