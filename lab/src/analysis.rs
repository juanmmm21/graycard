//! Las preguntas del experimento, cada una con su número.

use gc_color::{
    CameraMatrix, CameraSample, ControlReport, Correction, D65, DisplayModel, Drift, Measurement,
    Target, Xyz, common_white, correct, delta_e, noise_in_delta_e, remove_drift, srgb_to_xyz,
};

use crate::LabError;
use crate::run::{Role, Run, Shot};

/// Comprueba que teléfono y pantalla fueron a la par: si no, cada foto es de otro parche.
///
/// # Errors
/// [`LabError::Unusable`] si los negros no son lo más oscuro o los blancos no son lo más claro.
pub fn check_order(run: &Run) -> Result<(), LabError> {
    let green = |role: Role| run.with_role(role).map(|s| s.rate[1]);
    let lowest_white = green(Role::White).fold(f64::INFINITY, f64::min);
    let highest_black = green(Role::Black).fold(f64::NEG_INFINITY, f64::max);
    let highest_other = green(Role::Fit)
        .chain(green(Role::Control))
        .fold(f64::NEG_INFINITY, f64::max);
    if !lowest_white.is_finite() || !highest_black.is_finite() {
        return Err(LabError::Unusable(format!(
            "{}: this is not a full color sequence",
            run.screen
        )));
    }
    if highest_black > 0.1 * lowest_white || highest_other > 1.02 * lowest_white {
        return Err(LabError::Unusable(format!(
            "{}: the phone and the screen were out of step, repeat the sequence",
            run.screen
        )));
    }
    Ok(())
}

/// Matriz de la cámara a partir de la pantalla patrón. La luz queda en unidades de su blanco.
///
/// # Errors
/// Si la secuencia no vale o no da para una matriz.
pub fn camera_from_reference(run: &Run) -> Result<CameraMatrix, LabError> {
    check_order(run)?;
    let blacks: Vec<&Shot> = run.with_role(Role::Black).collect();
    let black: [f64; 3] = std::array::from_fn(|c| {
        blacks.iter().map(|s| s.rate[c]).sum::<f64>() / blacks.len() as f64
    });
    let samples: Vec<CameraSample> = run
        .shots
        .iter()
        .filter(|shot| shot.role != Role::Black)
        .map(|shot| CameraSample {
            rgb: std::array::from_fn(|c| shot.rate[c] - black[c]),
            xyz: srgb_to_xyz(shot.patch),
        })
        .collect();
    Ok(CameraMatrix::fit(&samples, srgb_to_xyz([1.0; 3]))?)
}

/// Qué parte de lo medido se repite.
#[derive(Debug, Clone, PartialEq)]
pub struct Repeatability {
    /// Por colocación: mayor ΔE2000 entre una medida y la media de las suyas.
    pub within: Vec<(u32, f64)>,
    /// Mayor ΔE2000 entre las medias de dos colocaciones; `None` con una sola.
    pub between: Option<f64>,
    /// Lo mismo igualando la luminancia: cuánto cambia solo el tono.
    pub between_tone: Option<f64>,
}

impl Repeatability {
    pub const GOAL: f64 = 1.0;
    pub const ABANDON: f64 = 2.0;
}

/// # Errors
/// Si las tomas son de pantallas distintas o no tienen blancos.
pub fn repeatability(camera: &CameraMatrix, runs: &[Run]) -> Result<Repeatability, LabError> {
    if runs.windows(2).any(|pair| pair[0].screen != pair[1].screen) {
        return Err(LabError::Unusable(
            "the runs are from different screens".into(),
        ));
    }
    let mut placements: Vec<(u32, Vec<Xyz>)> = Vec::new();
    for run in runs {
        let whites = run.with_role(Role::White).map(|s| camera.to_xyz(s.rate));
        match placements.iter_mut().find(|(p, _)| *p == run.placement) {
            Some((_, all)) => all.extend(whites),
            None => placements.push((run.placement, whites.collect())),
        }
    }
    let mut means = Vec::new();
    let mut within = Vec::new();
    for (placement, whites) in &placements {
        if whites.is_empty() {
            return Err(LabError::Unusable(format!(
                "placement {placement} has no white"
            )));
        }
        let mean = whites
            .iter()
            .fold(Xyz([0.0; 3]), |sum, w| sum.plus(*w))
            .scaled(1.0 / whites.len() as f64);
        let worst = whites
            .iter()
            .map(|w| delta_e(*w, mean, mean))
            .fold(0.0, f64::max);
        means.push(mean);
        within.push((*placement, worst));
    }
    let worst_pair = |normalize: fn(Xyz) -> Xyz| {
        let mut worst: Option<f64> = None;
        for (i, a) in means.iter().enumerate() {
            for b in &means[i + 1..] {
                // El blanco más claro de los dos hace de referencia, para que Lab no pase de 100.
                let (a, b) = (normalize(*a), normalize(*b));
                let white = if a.y() >= b.y() { a } else { b };
                worst = Some(worst.unwrap_or(0.0).max(delta_e(a, b, white)));
            }
        }
        worst
    };
    Ok(Repeatability {
        within,
        between: worst_pair(|xyz| xyz),
        between_tone: worst_pair(|xyz| xyz.scaled(1.0 / xyz.y())),
    })
}

/// Desvío de una exposición respecto a la media de todas, en tanto por uno.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearityPoint {
    pub duration: f64,
    pub deviation: [f64; 3],
}

/// Objetivo de linealidad: menos de un 2 % de desvío.
pub const LINEARITY_GOAL: f64 = 0.02;

/// # Errors
/// Si hay menos de tres exposiciones distintas o algún canal no recibió luz.
pub fn linearity(run: &Run) -> Result<Vec<LinearityPoint>, LabError> {
    let mut durations: Vec<f64> = run.shots.iter().map(|s| s.duration).collect();
    durations.sort_by(f64::total_cmp);
    durations.dedup_by(|a, b| (*a / *b - 1.0).abs() < 0.01);
    if durations.len() < 3 {
        return Err(LabError::Unusable(
            "linearity needs at least three different exposures".into(),
        ));
    }
    let count = run.shots.len() as f64;
    let mean: [f64; 3] =
        std::array::from_fn(|c| run.shots.iter().map(|s| s.rate[c]).sum::<f64>() / count);
    if mean.iter().any(|v| *v <= 0.0) {
        return Err(LabError::Unusable("a channel received no light".into()));
    }
    Ok(run
        .shots
        .iter()
        .map(|shot| LinearityPoint {
            duration: shot.duration,
            deviation: std::array::from_fn(|c| shot.rate[c] / mean[c] - 1.0),
        })
        .collect())
}

/// Una pantalla medida entera, con su modelo y lo bien que se le ajusta.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub name: String,
    pub drift: Drift,
    pub model: DisplayModel,
    pub report: ControlReport,
    pub measurements: Vec<Measurement>,
}

/// # Errors
/// Si la secuencia no vale o no llega para ajustar el modelo.
pub fn screen(camera: &CameraMatrix, run: &Run) -> Result<Screen, LabError> {
    check_order(run)?;
    let raw: Vec<Measurement> = run
        .shots
        .iter()
        .map(|shot| Measurement {
            drive: shot.patch,
            xyz: camera.to_xyz(shot.rate),
            sigma: camera.sigma_to_xyz(shot.error),
        })
        .collect();
    let (steady, drift) = remove_drift(&raw)?;
    let pick = |control: bool| -> Vec<Measurement> {
        steady
            .iter()
            .zip(&run.shots)
            .filter(|(_, shot)| (shot.role == Role::Control) == control)
            .map(|(m, _)| *m)
            .collect()
    };
    let model = DisplayModel::fit(&pick(false))?;
    let report = model.check(&pick(true))?;
    Ok(Screen {
        name: run.screen.clone(),
        drift,
        model,
        report,
        measurements: steady,
    })
}

/// Diferencia de un gris entre dos pantallas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrayDifference {
    pub level: f64,
    pub delta_e: f64,
    pub uncertainty: f64,
}

/// Compara los grises que las dos pantallas enseñaron, con el blanco más claro como referencia.
#[must_use]
pub fn compare_grays(first: &Screen, second: &Screen) -> Vec<GrayDifference> {
    let (a, b) = (first.model.white(), second.model.white());
    let white = if a.y() >= b.y() { a } else { b };
    let mut found: Vec<GrayDifference> = Vec::new();
    for one in first.measurements.iter().filter(|m| is_gray(m)) {
        let Some(other) = second.measurements.iter().find(|m| m.drive == one.drive) else {
            continue;
        };
        if found.iter().any(|g| g.level == one.drive[0]) {
            continue;
        }
        found.push(GrayDifference {
            level: one.drive[0],
            delta_e: delta_e(one.xyz, other.xyz, white),
            uncertainty: noise_in_delta_e(one.xyz, one.sigma, white).hypot(noise_in_delta_e(
                other.xyz,
                other.sigma,
                white,
            )),
        });
    }
    found.sort_by(|a, b| a.level.total_cmp(&b.level));
    found
}

fn is_gray(m: &Measurement) -> bool {
    m.drive[0] > 0.0 && m.drive[0] == m.drive[1] && m.drive[1] == m.drive[2]
}

/// Curvas que llevan todas las pantallas al mismo blanco D65 y a gamma 2,2.
///
/// # Errors
/// Si alguna pantalla no cumple el modelo: corregirla a ciegas podría empeorarla.
pub fn match_screens(screens: &[Screen], entries: usize) -> Result<Vec<Correction>, LabError> {
    for screen in screens {
        if screen.report.verdict() != gc_color::Verdict::Fits {
            return Err(LabError::Unusable(format!(
                "{}: the control patches do not agree with the model (mean ΔE {:.2}, max {:.2}), \
                 so correcting it could make it worse",
                screen.name,
                screen.report.mean(),
                screen.report.max()
            )));
        }
    }
    let models: Vec<DisplayModel> = screens.iter().map(|s| s.model.clone()).collect();
    let target = Target {
        white: common_white(&models, D65)?,
        gamma: 2.2,
    };
    models
        .iter()
        .map(|model| Ok(correct(model, target, entries)?))
        .collect()
}
