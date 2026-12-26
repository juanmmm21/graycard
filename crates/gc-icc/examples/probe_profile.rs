//! Escribe un perfil de prueba que se reconoce a simple vista en las curvas del sistema: el rojo
//! intacto, el verde al 98 % y el azul al 96 %. Lo usa `lab/gnome/profile.py probe`.

use gc_color::Mat3;
use gc_icc::{DisplayProfile, VideoCurves, write};

const SRGB: Mat3 = Mat3([
    [0.4124, 0.3576, 0.1805],
    [0.2126, 0.7152, 0.0722],
    [0.0193, 0.1192, 0.9505],
]);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("usage: probe_profile <file>")?;
    let ramp = |top: f64| -> Vec<f64> { (0..256).map(|i| top * f64::from(i) / 255.0).collect() };
    let profile = write(&DisplayProfile {
        description: "graycard test profile",
        matrix: SRGB,
        gamma: 2.2,
        video_curves: Some(VideoCurves::from_levels(&[
            ramp(1.0),
            ramp(0.98),
            ramp(0.96),
        ])?),
    })?;
    std::fs::write(path, profile)?;
    Ok(())
}
