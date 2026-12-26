// Las funciones de apoyo no llevan #[test], y clippy no ve que son parte de las pruebas.
#![allow(clippy::unwrap_used)]

use gc_color::{D50, Mat3, Xyz};
use gc_icc::{Curve, DisplayProfile, IccError, VideoCurves, read, write};

const PANEL: Mat3 = Mat3([[0.40, 0.33, 0.22], [0.21, 0.68, 0.085], [0.02, 0.10, 1.15]]);

fn curves() -> VideoCurves {
    let ramp = |top: f64| -> Vec<f64> { (0..1024).map(|i| top * f64::from(i) / 1023.0).collect() };
    VideoCurves::from_levels(&[ramp(1.0), ramp(0.95), ramp(0.8)]).unwrap()
}

fn sample(video_curves: Option<VideoCurves>) -> Vec<u8> {
    write(&DisplayProfile {
        description: "graycard · prueba",
        matrix: PANEL,
        gamma: 2.2,
        video_curves,
    })
    .unwrap()
}

#[test]
fn what_is_written_can_be_read_back() {
    let profile = read(&sample(Some(curves()))).unwrap();
    assert_eq!(profile.version, (4, 4));
    assert_eq!(profile.video_curves, Some(curves()));
    for curve in &profile.curves {
        assert!(matches!(curve, Curve::Gamma(g) if (g - 2.2).abs() < 1e-4));
    }
}

#[test]
fn the_white_of_the_profile_is_d50() {
    let white = Xyz(read(&sample(None)).unwrap().matrix.apply([1.0; 3]));
    for (found, wanted) in white.0.iter().zip(D50.0) {
        assert!((found - wanted).abs() < 5e-5, "{white:?}");
    }
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    assert_eq!(sample(Some(curves())), sample(Some(curves())));
}

#[test]
fn every_truncation_is_an_error_and_not_a_panic() {
    let whole = sample(Some(curves()));
    // Los dos últimos bytes son relleno: sin ellos no falta ningún dato.
    for length in 0..whole.len() - 2 {
        let mut cut = whole[..length].to_vec();
        assert!(read(&cut).is_err());
        // También con el tamaño de la cabecera «arreglado», para llegar a las etiquetas.
        if length >= 4 {
            cut[..4].copy_from_slice(&(length as u32).to_be_bytes());
            assert!(read(&cut).is_err(), "cut at {length}");
        }
    }
}

#[test]
fn damaged_bytes_never_panic() {
    let whole = sample(None);
    for position in 0..whole.len() {
        for value in [0x00, 0x7F, 0xFF] {
            let mut damaged = whole.clone();
            damaged[position] = value;
            // Da igual si lo acepta o no: lo que se comprueba es que no revienta.
            let _outcome = read(&damaged);
        }
    }
}

#[test]
fn refuses_curves_that_do_not_fit() {
    let bad = [vec![0.0, 1.0], vec![0.0, 1.0], vec![0.0, 1.2]];
    assert_eq!(VideoCurves::from_levels(&bad), Err(IccError::BadCurves));
    let uneven = [vec![0, 1], vec![0, 1, 2], vec![0, 1]];
    assert_eq!(VideoCurves::new(uneven), Err(IccError::BadCurves));
}

#[test]
fn refuses_a_display_without_light() {
    let dark = DisplayProfile {
        description: "dark",
        matrix: Mat3([[0.0; 3]; 3]),
        gamma: 2.2,
        video_curves: None,
    };
    assert_eq!(write(&dark), Err(IccError::BadMatrix));
}
