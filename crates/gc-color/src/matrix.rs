//! Matrices de 3×3 y mínimos cuadrados con tres incógnitas.

use crate::ColorError;

/// Matriz de 3×3 por filas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat3(pub [[f64; 3]; 3]);

impl Mat3 {
    pub const IDENTITY: Self = Self([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    #[must_use]
    pub fn diagonal(d: [f64; 3]) -> Self {
        Self([[d[0], 0.0, 0.0], [0.0, d[1], 0.0], [0.0, 0.0, d[2]]])
    }

    #[must_use]
    pub fn from_columns(c: [[f64; 3]; 3]) -> Self {
        Self(c).transposed()
    }

    #[must_use]
    pub fn column(&self, index: usize) -> [f64; 3] {
        self.0.map(|row| row[index])
    }

    #[must_use]
    pub fn transposed(&self) -> Self {
        Self([self.column(0), self.column(1), self.column(2)])
    }

    #[must_use]
    pub fn apply(&self, v: [f64; 3]) -> [f64; 3] {
        self.0.map(|row| dot(row, v))
    }

    #[must_use]
    pub fn times(&self, other: &Self) -> Self {
        let columns = other.transposed();
        Self(self.0.map(|row| columns.0.map(|column| dot(row, column))))
    }

    /// # Errors
    /// [`ColorError::Singular`] si las filas son casi dependientes, medido respecto a su tamaño.
    pub fn inverse(&self) -> Result<Self, ColorError> {
        let [a, b, c] = self.0;
        let cofactors = Self::from_columns([cross(b, c), cross(c, a), cross(a, b)]);
        let determinant = dot(a, cross(b, c));
        let scale = norm(a) * norm(b) * norm(c);
        // `!(x > y)` y no `x <= y`: un NaN también tiene que acabar en error.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(determinant.abs() > scale * 1e-12) {
            return Err(ColorError::Singular);
        }
        Ok(Self(cofactors.0.map(|row| row.map(|v| v / determinant))))
    }
}

/// Matriz `m` que mejor cumple `m · entrada = salida`, con un peso por muestra.
///
/// # Errors
/// [`ColorError::MissingData`] con menos de tres muestras y [`ColorError::Singular`] si las
/// entradas no cubren las tres dimensiones.
pub fn least_squares(samples: &[([f64; 3], [f64; 3], f64)]) -> Result<Mat3, ColorError> {
    if samples.len() < 3 {
        return Err(ColorError::MissingData("at least three colors are needed"));
    }
    let mut normal = [[0.0; 3]; 3];
    let mut mixed = [[0.0; 3]; 3];
    for (input, output, weight) in samples {
        let w = weight * weight;
        for i in 0..3 {
            for j in 0..3 {
                normal[i][j] += w * input[i] * input[j];
                mixed[i][j] += w * output[i] * input[j];
            }
        }
    }
    Ok(Mat3(mixed).times(&Mat3(normal).inverse()?))
}

#[must_use]
pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[must_use]
pub fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Mat3 = Mat3([[2.0, 0.5, 0.1], [0.3, 1.5, 0.2], [0.0, 0.4, 3.0]]);

    #[test]
    fn a_matrix_times_its_inverse_is_the_identity() {
        let product = M.times(&M.inverse().unwrap());
        for (row, expected) in product.0.iter().zip(Mat3::IDENTITY.0) {
            for (value, wanted) in row.iter().zip(expected) {
                assert!((value - wanted).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn dependent_rows_and_nan_are_singular() {
        let flat = Mat3([[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [1.0, 0.0, 1.0]]);
        assert_eq!(flat.inverse(), Err(ColorError::Singular));
        let broken = Mat3([[f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert_eq!(broken.inverse(), Err(ColorError::Singular));
    }

    #[test]
    fn a_tiny_but_healthy_matrix_can_be_inverted() {
        let tiny = Mat3(M.0.map(|row| row.map(|v| v * 1e-7)));
        assert!(tiny.inverse().is_ok());
    }

    #[test]
    fn least_squares_recovers_the_matrix() {
        let inputs = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.5, 0.2, 0.9],
        ];
        let samples: Vec<_> = inputs.iter().map(|i| (*i, M.apply(*i), 1.0)).collect();
        let found = least_squares(&samples).unwrap();
        for (row, expected) in found.0.iter().zip(M.0) {
            for (value, wanted) in row.iter().zip(expected) {
                assert!((value - wanted).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn grays_alone_do_not_define_a_matrix() {
        let samples: Vec<_> = (1..6)
            .map(|i| ([f64::from(i); 3], [f64::from(i); 3], 1.0))
            .collect();
        assert_eq!(least_squares(&samples), Err(ColorError::Singular));
    }
}
