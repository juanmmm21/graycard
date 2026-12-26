//! Espacios de color: XYZ, Lab y sRGB.

use crate::matrix::Mat3;

/// Luz en el espacio XYZ de la CIE. La escala la pone quien mide: aquí solo importan los cocientes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xyz(pub [f64; 3]);

impl Xyz {
    #[must_use]
    pub fn y(&self) -> f64 {
        self.0[1]
    }

    #[must_use]
    pub fn scaled(&self, factor: f64) -> Self {
        Self(self.0.map(|v| v * factor))
    }

    #[must_use]
    pub fn plus(&self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + other.0[i]))
    }

    #[must_use]
    pub fn minus(&self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] - other.0[i]))
    }

    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.0.iter().all(|v| v.is_finite())
    }

    /// `None` si no hay luz, porque entonces no hay tono que dar.
    #[must_use]
    pub fn chromaticity(&self) -> Option<Chromaticity> {
        let sum: f64 = self.0.iter().sum();
        (sum > 0.0).then(|| Chromaticity {
            x: self.0[0] / sum,
            y: self.0[1] / sum,
        })
    }
}

/// Tono de una luz sin su intensidad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chromaticity {
    pub x: f64,
    pub y: f64,
}

/// Blanco de sRGB y objetivo por defecto.
pub const D65: Chromaticity = Chromaticity {
    x: 0.3127,
    y: 0.3290,
};

/// Blanco de referencia de los perfiles ICC, con los valores exactos de su especificación.
pub const D50: Xyz = Xyz([0.9642, 1.0, 0.8249]);

impl Chromaticity {
    #[must_use]
    pub fn with_luminance(&self, y: f64) -> Xyz {
        Xyz([y * self.x / self.y, y, y * (1.0 - self.x - self.y) / self.y])
    }
}

/// Color CIELAB, relativo a un blanco.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

impl Lab {
    #[must_use]
    pub fn from_xyz(color: Xyz, white: Xyz) -> Self {
        let [fx, fy, fz] = std::array::from_fn(|i| lab_curve(color.0[i] / white.0[i]));
        Self {
            l: 116.0 * fy - 16.0,
            a: 500.0 * (fx - fy),
            b: 200.0 * (fy - fz),
        }
    }
}

fn lab_curve(t: f64) -> f64 {
    const EPSILON: f64 = 216.0 / 24389.0;
    const KAPPA: f64 = 24389.0 / 27.0;
    if t > EPSILON {
        t.cbrt()
    } else {
        (KAPPA * t + 16.0) / 116.0
    }
}

const SRGB_TO_XYZ: Mat3 = Mat3([
    [0.412_390_8, 0.357_584_3, 0.180_480_8],
    [0.212_639_0, 0.715_168_7, 0.072_192_3],
    [0.019_330_8, 0.119_194_8, 0.950_532_2],
]);

/// XYZ de un color sRGB (de 0 a 1), con blanco D65 de luminancia 1.
#[must_use]
pub fn srgb_to_xyz(rgb: [f64; 3]) -> Xyz {
    Xyz(SRGB_TO_XYZ.apply(rgb.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_white_is_d65() {
        let white = srgb_to_xyz([1.0; 3]);
        let tone = white.chromaticity().unwrap();
        assert!((white.y() - 1.0).abs() < 1e-6);
        assert!((tone.x - D65.x).abs() < 1e-4 && (tone.y - D65.y).abs() < 1e-4);
    }

    #[test]
    fn known_srgb_red_in_lab() {
        // Rojo puro de sRGB respecto a D65: valor de referencia habitual, 53,24 / 80,09 / 67,20.
        let lab = Lab::from_xyz(srgb_to_xyz([1.0, 0.0, 0.0]), srgb_to_xyz([1.0; 3]));
        assert!((lab.l - 53.24).abs() < 0.01, "{lab:?}");
        assert!((lab.a - 80.09).abs() < 0.02, "{lab:?}");
        assert!((lab.b - 67.20).abs() < 0.02, "{lab:?}");
    }

    #[test]
    fn darkness_has_no_tone() {
        assert_eq!(Xyz([0.0; 3]).chromaticity(), None);
    }

    #[test]
    fn a_chromaticity_survives_the_round_trip() {
        let tone = D65.with_luminance(120.0).chromaticity().unwrap();
        assert!((tone.x - D65.x).abs() < 1e-12 && (tone.y - D65.y).abs() < 1e-12);
    }
}
