//! El modelo y la corrección, contra pantallas inventadas cuyo comportamiento se conoce entero.

// Las funciones de apoyo no llevan #[test], y clippy no ve que son parte de las pruebas.
#![allow(clippy::unwrap_used)]

use gc_color::matrix::Mat3;
use gc_color::{
    D65, DisplayModel, Measurement, Target, Verdict, Xyz, common_white, correct, delta_e,
    remove_drift,
};

struct Panel {
    matrix: Mat3,
    gamma: [f64; 3],
    black: Xyz,
    /// Luz blanca de más cuando se encienden los tres canales, como un OLED con subpíxel blanco.
    white_boost: f64,
}

/// Azulada y algo oscura.
const COOL: Panel = Panel {
    matrix: Mat3([[0.40, 0.33, 0.22], [0.21, 0.68, 0.085], [0.02, 0.10, 1.15]]),
    gamma: [2.2, 2.3, 2.1],
    black: Xyz([0.0009, 0.0010, 0.0013]),
    white_boost: 0.0,
};

/// Cálida, más luminosa y con otra curva.
const WARM: Panel = Panel {
    matrix: Mat3([[0.56, 0.42, 0.18], [0.29, 0.86, 0.07], [0.02, 0.12, 0.93]]),
    gamma: [2.4, 2.4, 2.5],
    black: Xyz([0.0004, 0.0004, 0.0005]),
    white_boost: 0.0,
};

impl Panel {
    fn show(&self, drive: [f64; 3]) -> Xyz {
        let light: [f64; 3] = std::array::from_fn(|c| drive[c].powf(self.gamma[c]));
        let extra = self.white_boost * light.iter().copied().fold(1.0, f64::min);
        Xyz(self.matrix.apply(light.map(|l| l + extra))).plus(self.black)
    }
}

/// Ruido gaussiano repetible, para no traer una dependencia solo por esto.
struct Noise(u64);

impl Noise {
    fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn gaussian(&mut self) -> f64 {
        (0..12).map(|_| self.uniform()).sum::<f64>() - 6.0
    }
}

fn training() -> Vec<[f64; 3]> {
    let levels = [32.0, 64.0, 96.0, 128.0, 160.0, 192.0, 224.0, 255.0].map(|v| v / 255.0);
    let mut patches = vec![[1.0; 3], [0.0; 3]];
    for level in levels {
        patches.push([level; 3]);
        patches.push([level, 0.0, 0.0]);
        patches.push([0.0, level, 0.0]);
        patches.push([1.0; 3]);
        patches.push([0.0, 0.0, level]);
    }
    patches
}

const CONTROL: [[f64; 3]; 6] = [
    [0.8, 0.4, 0.3],
    [0.3, 0.6, 0.8],
    [0.5, 0.7, 0.2],
    [0.45, 0.45, 0.45],
    [0.9, 0.7, 0.55],
    [0.2, 0.2, 0.35],
];

/// `relative` es ruido proporcional a la luz; siempre hay además un poco de ruido de fondo.
fn measure(
    panel: &Panel,
    patches: &[[f64; 3]],
    relative: f64,
    drift: f64,
    seed: u64,
) -> Vec<Measurement> {
    let mut noise = Noise(seed);
    patches
        .iter()
        .enumerate()
        .map(|(index, drive)| {
            let warmth = 1.0 + drift * index as f64 / patches.len() as f64;
            let clean = panel.show(*drive).scaled(warmth);
            let sigma = clean.0.map(|v| relative * (v + 0.002));
            Measurement {
                drive: *drive,
                xyz: Xyz(std::array::from_fn(|c| {
                    clean.0[c] + sigma[c] * noise.gaussian()
                })),
                sigma,
            }
        })
        .collect()
}

#[test]
fn recovers_a_clean_panel() {
    let model = DisplayModel::fit(&measure(&COOL, &training(), 0.0, 0.0, 1)).unwrap();
    let report = model.check(&measure(&COOL, &CONTROL, 0.0, 0.0, 1)).unwrap();
    assert_eq!(report.verdict(), Verdict::Fits);
    assert!(report.max() < 0.6, "{report:?}");
}

#[test]
fn survives_half_a_percent_of_noise() {
    for seed in 0..20 {
        let model = DisplayModel::fit(&measure(&WARM, &training(), 0.005, 0.0, seed)).unwrap();
        for drive in CONTROL {
            let error = delta_e(model.predict(drive), WARM.show(drive), WARM.show([1.0; 3]));
            assert!(error < 1.5, "seed {seed}, {drive:?}: {error}");
        }
    }
}

#[test]
fn repeated_whites_remove_the_drift() {
    let measured = measure(&COOL, &training(), 0.0, 0.10, 1);
    let (steady, drift) = remove_drift(&measured).unwrap();
    assert!(drift.worst > 1.0);
    let worst = |samples: &[Measurement]| {
        samples
            .iter()
            .map(|m| delta_e(m.xyz, COOL.show(m.drive), COOL.show([1.0; 3])))
            .fold(0.0, f64::max)
    };
    assert!(worst(&measured) > 1.0);
    assert!(worst(&steady) < 0.05, "{}", worst(&steady));
}

#[test]
fn a_panel_with_a_white_subpixel_is_rejected() {
    let panel = Panel {
        white_boost: 0.6,
        ..COOL
    };
    let model = DisplayModel::fit(&measure(&panel, &training(), 0.0, 0.0, 1)).unwrap();
    let report = model
        .check(&measure(&panel, &CONTROL, 0.0, 0.0, 1))
        .unwrap();
    assert_eq!(report.verdict(), Verdict::DoesNotFit, "{report:?}");
}

#[test]
fn noise_does_not_pass_for_a_bad_panel() {
    let model = DisplayModel::fit(&measure(&COOL, &training(), 0.0, 0.0, 1)).unwrap();
    let report = model
        .check(&measure(&COOL, &CONTROL, 0.15, 0.0, 3))
        .unwrap();
    assert_eq!(report.verdict(), Verdict::TooNoisy);
}

#[test]
fn two_different_panels_end_up_with_the_same_grays() {
    let models = [&COOL, &WARM]
        .map(|panel| DisplayModel::fit(&measure(panel, &training(), 0.0, 0.0, 1)).unwrap());
    let white = common_white(&models, D65).unwrap();
    let target = Target { white, gamma: 2.2 };
    let [cool, warm] = [0, 1].map(|i| correct(&models[i], target, 1024).unwrap());

    let mut worst_before: f64 = 0.0;
    let mut worst_after: f64 = 0.0;
    for step in 3..=20 {
        let gray = [f64::from(step) / 20.0; 3];
        worst_before = worst_before.max(delta_e(COOL.show(gray), WARM.show(gray), white));
        let (a, b) = (COOL.show(cool.apply(gray)), WARM.show(warm.apply(gray)));
        worst_after = worst_after.max(delta_e(a, b, white));
    }
    assert!(worst_before > 5.0, "{worst_before}");
    assert!(worst_after < 1.0, "{worst_after}");
}

#[test]
fn the_common_white_leaves_one_channel_at_full() {
    let model = DisplayModel::fit(&measure(&COOL, &training(), 0.0, 0.0, 1)).unwrap();
    let white = common_white(std::slice::from_ref(&model), D65).unwrap();
    let correction = correct(&model, Target { white, gamma: 2.2 }, 256).unwrap();
    let top = correction.white_light.iter().copied().fold(0.0, f64::max);
    assert!((top - 1.0).abs() < 1e-6);
    let brighter = Target {
        white: white.scaled(1.1),
        gamma: 2.2,
    };
    assert!(correct(&model, brighter, 256).is_err());
}

#[test]
fn a_sequence_without_primaries_is_refused() {
    let grays: Vec<_> = (0..=8).map(|i| [f64::from(i) / 8.0; 3]).collect();
    assert!(DisplayModel::fit(&measure(&COOL, &grays, 0.0, 0.0, 1)).is_err());
}
