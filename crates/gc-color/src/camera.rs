//! De lo que ve la cámara a XYZ, usando una pantalla de colores conocidos.

use crate::ColorError;
use crate::delta_e::delta_e;
use crate::matrix::{Mat3, least_squares, norm};
use crate::space::Xyz;

/// Un color del patrón: lo que midió la cámara y lo que se supone que había.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraSample {
    pub rgb: [f64; 3],
    pub xyz: Xyz,
}

/// Traducción de una cámara concreta, con lo que falla en colores que no vio al ajustarse.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraMatrix {
    pub matrix: Mat3,
    /// ΔE2000 de cada muestra, calculado con la matriz ajustada sin ella.
    pub left_out_errors: Vec<f64>,
}

impl CameraMatrix {
    /// # Errors
    /// Si faltan colores, no son independientes o alguno no es un número.
    pub fn fit(samples: &[CameraSample], white: Xyz) -> Result<Self, ColorError> {
        if samples
            .iter()
            .any(|s| !s.xyz.is_finite() || s.rgb.iter().any(|v| !v.is_finite()))
        {
            return Err(ColorError::NotFinite);
        }
        if samples.len() < 4 {
            return Err(ColorError::MissingData(
                "the camera matrix needs at least four colors",
            ));
        }
        // Pesa el error relativo: sin esto mandarían los colores claros. El 5 % del blanco evita
        // que un parche casi negro, que es todo ruido, cuente como el que más.
        let floor = 0.05 * norm(white.0);
        let rows: Vec<_> = samples
            .iter()
            .map(|s| (s.rgb, s.xyz.0, 1.0 / (norm(s.xyz.0) + floor)))
            .collect();
        let matrix = least_squares(&rows)?;
        let mut left_out_errors = Vec::with_capacity(samples.len());
        for (index, sample) in samples.iter().enumerate() {
            let mut others = rows.clone();
            others.remove(index);
            let predicted = Xyz(least_squares(&others)?.apply(sample.rgb));
            left_out_errors.push(delta_e(predicted, sample.xyz, white));
        }
        Ok(Self {
            matrix,
            left_out_errors,
        })
    }

    #[must_use]
    pub fn to_xyz(&self, rgb: [f64; 3]) -> Xyz {
        Xyz(self.matrix.apply(rgb))
    }

    /// Desviación de cada componente de XYZ si los tres canales tienen ruido independiente.
    #[must_use]
    pub fn sigma_to_xyz(&self, sigma: [f64; 3]) -> [f64; 3] {
        self.matrix
            .0
            .map(|row| norm(std::array::from_fn(|i| row[i] * sigma[i])))
    }

    #[must_use]
    pub fn mean_error(&self) -> f64 {
        self.left_out_errors.iter().sum::<f64>() / self.left_out_errors.len() as f64
    }

    #[must_use]
    pub fn max_error(&self) -> f64 {
        self.left_out_errors.iter().copied().fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::srgb_to_xyz;

    /// Una cámara inventada: mezcla canales y ve el verde más fuerte, como las de verdad.
    const SENSOR: Mat3 = Mat3([[0.60, 0.25, 0.03], [0.22, 1.05, 0.12], [0.02, 0.28, 0.70]]);

    fn samples() -> Vec<CameraSample> {
        [
            [1.0, 1.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.5, 0.5, 0.5],
            [0.8, 0.4, 0.2],
        ]
        .iter()
        .map(|srgb| {
            let xyz = srgb_to_xyz(*srgb);
            CameraSample {
                rgb: SENSOR.apply(xyz.0),
                xyz,
            }
        })
        .collect()
    }

    #[test]
    fn a_linear_camera_is_undone_exactly() {
        let white = srgb_to_xyz([1.0; 3]);
        let camera = CameraMatrix::fit(&samples(), white).unwrap();
        assert!(camera.max_error() < 1e-6);
        let unseen = srgb_to_xyz([0.2, 0.6, 0.9]);
        assert!(delta_e(camera.to_xyz(SENSOR.apply(unseen.0)), unseen, white) < 1e-6);
    }

    #[test]
    fn a_wrong_sample_shows_in_the_error() {
        let mut wrong = samples();
        wrong[5].rgb[0] *= 1.3;
        let camera = CameraMatrix::fit(&wrong, srgb_to_xyz([1.0; 3])).unwrap();
        assert!(camera.max_error() > 3.0, "{:?}", camera.left_out_errors);
    }

    #[test]
    fn noise_goes_through_the_matrix() {
        let camera = CameraMatrix {
            matrix: Mat3([[3.0, 4.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 2.0]]),
            left_out_errors: vec![0.0],
        };
        let sigma = camera.sigma_to_xyz([1.0; 3]);
        assert!((sigma[0] - 5.0).abs() < 1e-12 && (sigma[2] - 2.0).abs() < 1e-12);
    }
}
