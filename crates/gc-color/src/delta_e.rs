//! Diferencia de color CIEDE2000.

use crate::space::{Lab, Xyz};

const POW7_25: f64 = 6_103_515_625.0;

/// ΔE2000 entre dos colores, según Sharma, Wu y Dalal (2005).
#[must_use]
pub fn ciede2000(first: Lab, second: Lab) -> f64 {
    let mean_chroma = f64::midpoint(first.a.hypot(first.b), second.a.hypot(second.b));
    let g = 0.5 * (1.0 - chroma_weight(mean_chroma));
    let (a1, a2) = (first.a * (1.0 + g), second.a * (1.0 + g));
    let (c1, c2) = (a1.hypot(first.b), a2.hypot(second.b));
    let (h1, h2) = (hue(a1, first.b), hue(a2, second.b));
    let gray = c1 * c2 == 0.0;

    let hue_step = if gray {
        0.0
    } else if (h2 - h1).abs() <= 180.0 {
        h2 - h1
    } else if h2 > h1 {
        h2 - h1 - 360.0
    } else {
        h2 - h1 + 360.0
    };
    let delta_l = second.l - first.l;
    let delta_c = c2 - c1;
    let delta_h = 2.0 * (c1 * c2).sqrt() * (hue_step / 2.0).to_radians().sin();

    let l = f64::midpoint(first.l, second.l);
    let c = f64::midpoint(c1, c2);
    let h = if gray {
        h1 + h2
    } else if (h1 - h2).abs() <= 180.0 {
        f64::midpoint(h1, h2)
    } else if h1 + h2 < 360.0 {
        f64::midpoint(h1 + h2, 360.0)
    } else {
        f64::midpoint(h1 + h2, -360.0)
    };

    let cosine = |degrees: f64| degrees.to_radians().cos();
    let t = 1.0 - 0.17 * cosine(h - 30.0) + 0.24 * cosine(2.0 * h) + 0.32 * cosine(3.0 * h + 6.0)
        - 0.20 * cosine(4.0 * h - 63.0);
    let from_mid = (l - 50.0).powi(2);
    let s_l = 1.0 + 0.015 * from_mid / (20.0 + from_mid).sqrt();
    let s_c = 1.0 + 0.045 * c;
    let s_h = 1.0 + 0.015 * c * t;
    let rotation = 30.0 * (-((h - 275.0) / 25.0).powi(2)).exp();
    let r_t = -(2.0 * rotation).to_radians().sin() * 2.0 * chroma_weight(c);

    let (dl, dc, dh) = (delta_l / s_l, delta_c / s_c, delta_h / s_h);
    (dl * dl + dc * dc + dh * dh + r_t * dc * dh)
        .max(0.0)
        .sqrt()
}

/// ΔE2000 entre dos luces vistas con el mismo blanco.
#[must_use]
pub fn delta_e(first: Xyz, second: Xyz, white: Xyz) -> f64 {
    ciede2000(Lab::from_xyz(first, white), Lab::from_xyz(second, white))
}

/// Cuánto baila un color, en ΔE2000, cuando cada componente tiene la desviación `sigma`.
///
/// Se mide moviendo cada componente por separado en vez de derivar ΔE, que en el cero tiene un
/// pico y ahí la derivada diría que no hay duda ninguna.
#[must_use]
pub fn noise_in_delta_e(color: Xyz, sigma: [f64; 3], white: Xyz) -> f64 {
    (0..3)
        .map(|i| {
            let mut moved = color;
            moved.0[i] += sigma[i];
            delta_e(color, moved, white).powi(2)
        })
        .sum::<f64>()
        .sqrt()
}

fn chroma_weight(chroma: f64) -> f64 {
    let c7 = chroma.powi(7);
    (c7 / (c7 + POW7_25)).sqrt()
}

fn hue(a: f64, b: f64) -> f64 {
    if a == 0.0 && b == 0.0 {
        0.0
    } else {
        b.atan2(a).to_degrees().rem_euclid(360.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los 34 pares que publicaron Sharma, Wu y Dalal para probar implementaciones.
    const PUBLISHED: &str = include_str!("../tests/ciede2000_sharma.tsv");

    #[test]
    fn matches_the_published_pairs_in_both_directions() {
        let mut checked = 0;
        for line in PUBLISHED.lines().filter(|line| !line.trim().is_empty()) {
            let v: Vec<f64> = line
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect();
            let lab = |i: usize| Lab {
                l: v[i],
                a: v[i + 1],
                b: v[i + 2],
            };
            for found in [ciede2000(lab(0), lab(3)), ciede2000(lab(3), lab(0))] {
                assert!((found - v[6]).abs() < 5.1e-5, "{line}: {found}");
            }
            checked += 1;
        }
        assert_eq!(checked, 34);
    }

    #[test]
    fn noise_is_zero_without_deviation_and_grows_with_it() {
        let white = Xyz([0.95, 1.0, 1.09]);
        let gray = white.scaled(0.2);
        let noise = |s: f64| noise_in_delta_e(gray, [s; 3], white);
        assert!(noise(0.0) < 1e-12);
        assert!(noise(0.002) > noise(0.001) && noise(0.001) > 0.0);
    }
}
