//! Lectura del CSV de una toma y promedio de sus fotos.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::LabError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    White,
    Black,
    Fit,
    Control,
}

/// Una foto: señal media de cada canal en el recorte, ya sin negro y de 0 a 1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Frame {
    slot: usize,
    patch: [f64; 3],
    role: Role,
    duration: f64,
    iso: f64,
    aperture: f64,
    signal: [f64; 3],
    /// Mayor dispersión relativa entre los píxeles de un canal: el moaré la dispara.
    texture: f64,
    clipped: f64,
}

/// Un parche medido: la media de sus fotos, por unidad de exposición.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub patch: [f64; 3],
    pub role: Role,
    pub duration: f64,
    /// Señal dividida por segundos e ISO, para comparar tomas con distinta exposición.
    pub rate: [f64; 3],
    /// Error típico de `rate`, sacado de cuánto difieren las fotos del mismo parche.
    pub error: [f64; 3],
    pub texture: f64,
}

/// Una toma: el contenido de un CSV.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub screen: String,
    pub placement: u32,
    pub test: String,
    /// Número f de todas sus fotos.
    pub aperture: f64,
    pub shots: Vec<Shot>,
}

/// Fracción de píxeles saturados a partir de la cual una foto no vale.
const CLIPPED_LIMIT: f64 = 0.001;

/// Diferencia relativa de número f que ya no es un redondeo.
const APERTURE_TOLERANCE: f64 = 0.001;

impl Run {
    /// # Errors
    /// Si el fichero no se puede leer o no es un CSV de la app.
    pub fn load(path: &Path) -> Result<Self, LabError> {
        let text = std::fs::read_to_string(path).map_err(|source| LabError::Read {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&text)
    }

    /// # Errors
    /// Si falta una columna, un valor no se entiende o alguna foto está saturada.
    pub fn parse(text: &str) -> Result<Self, LabError> {
        let mut lines = text
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty());
        let Some((_, header)) = lines.next() else {
            return Err(LabError::Unusable("the file is empty".into()));
        };
        let columns: HashMap<&str, usize> = header
            .split(',')
            .enumerate()
            .map(|(i, name)| (name.trim(), i))
            .collect();

        let mut frames = Vec::new();
        let mut identity: Option<(String, u32, String)> = None;
        for (index, line) in lines {
            let row = Row {
                line: index + 1,
                fields: line.split(',').map(str::trim).collect(),
                columns: &columns,
            };
            let this = (
                row.text("screen")?.to_owned(),
                row.number("placement")? as u32,
                row.text("test")?.to_owned(),
            );
            if identity.get_or_insert_with(|| this.clone()) != &this {
                return Err(row.problem("the file mixes different runs"));
            }
            frames.push(row.frame()?);
        }
        let Some((screen, placement, test)) = identity else {
            return Err(LabError::Unusable("the file has no measurements".into()));
        };
        let aperture = frames[0].aperture;
        if frames.iter().any(|f| differs(f.aperture, aperture)) {
            return Err(LabError::Unusable(format!(
                "{screen}: the lens aperture changed between photos"
            )));
        }
        Ok(Self {
            screen,
            placement,
            test,
            aperture,
            shots: average(&frames)?,
        })
    }

    /// Con otra apertura llega otra cantidad de luz, y el número f no la da con exactitud.
    ///
    /// # Errors
    /// Si las dos tomas no se hicieron con la misma apertura.
    pub fn check_same_aperture(&self, other: &Self) -> Result<(), LabError> {
        if differs(self.aperture, other.aperture) {
            return Err(LabError::Unusable(format!(
                "{} was measured at f/{:.2} and {} at f/{:.2}: they cannot be compared",
                self.screen, self.aperture, other.screen, other.aperture
            )));
        }
        Ok(())
    }

    /// Parches de la toma con ese papel.
    pub fn with_role(&self, role: Role) -> impl Iterator<Item = &Shot> {
        self.shots.iter().filter(move |shot| shot.role == role)
    }

    /// Mayor dispersión vista en los blancos.
    #[must_use]
    pub fn texture(&self) -> f64 {
        self.with_role(Role::White)
            .map(|shot| shot.texture)
            .fold(0.0, f64::max)
    }
}

fn differs(a: f64, b: f64) -> bool {
    (a / b - 1.0).abs() > APERTURE_TOLERANCE
}

struct Row<'a> {
    line: usize,
    fields: Vec<&'a str>,
    columns: &'a HashMap<&'a str, usize>,
}

impl Row<'_> {
    fn problem(&self, problem: &str) -> LabError {
        LabError::Csv {
            line: self.line,
            problem: problem.to_owned(),
        }
    }

    fn text(&self, column: &str) -> Result<&str, LabError> {
        self.columns
            .get(column)
            .and_then(|i| self.fields.get(*i))
            .copied()
            .ok_or_else(|| self.problem(&format!("missing column {column}")))
    }

    fn number(&self, column: &str) -> Result<f64, LabError> {
        self.text(column)?
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
            .ok_or_else(|| self.problem(&format!("{column} is not a number")))
    }

    fn frame(&self) -> Result<Frame, LabError> {
        let role = match self.text("role")? {
            "white" => Role::White,
            "black" => Role::Black,
            "fit" => Role::Fit,
            "control" => Role::Control,
            _ => return Err(self.problem("unknown role")),
        };
        let (duration, iso) = (self.number("duration_s")?, self.number("iso")?);
        if duration <= 0.0 || iso <= 0.0 {
            return Err(self.problem("the exposure must be positive"));
        }
        let aperture = self.number("aperture")?;
        if aperture <= 0.0 {
            return Err(self.problem("the aperture must be positive"));
        }
        let mut texture: f64 = 0.0;
        for channel in ["r", "g1", "g2", "b"] {
            let mean = self.number(channel)?;
            let spread = self.number(&format!("sd_{channel}"))?;
            if mean > 0.0 {
                texture = texture.max(spread / mean);
            }
        }
        Ok(Frame {
            slot: self.number("slot")? as usize,
            patch: [
                self.number("patch_r")? / 255.0,
                self.number("patch_g")? / 255.0,
                self.number("patch_b")? / 255.0,
            ],
            role,
            duration,
            iso,
            aperture,
            signal: [
                self.number("r")?,
                f64::midpoint(self.number("g1")?, self.number("g2")?),
                self.number("b")?,
            ],
            texture,
            clipped: self.number("clipped")?,
        })
    }
}

fn average(frames: &[Frame]) -> Result<Vec<Shot>, LabError> {
    let mut slots: BTreeMap<usize, Vec<&Frame>> = BTreeMap::new();
    for frame in frames {
        if frame.clipped > CLIPPED_LIMIT {
            return Err(LabError::Unusable(format!(
                "patch {} is overexposed: set the exposure again on white",
                frame.slot
            )));
        }
        slots.entry(frame.slot).or_default().push(frame);
    }
    slots
        .into_iter()
        .map(|(slot, frames)| {
            let count = frames.len() as f64;
            if frames.len() < 2 {
                return Err(LabError::Unusable(format!(
                    "patch {slot} has a single photo, so its noise is unknown"
                )));
            }
            let rates: Vec<[f64; 3]> = frames
                .iter()
                .map(|f| f.signal.map(|v| v / (f.duration * f.iso)))
                .collect();
            let rate: [f64; 3] =
                std::array::from_fn(|c| rates.iter().map(|r| r[c]).sum::<f64>() / count);
            let error = std::array::from_fn(|c| {
                let squares: f64 = rates.iter().map(|r| (r[c] - rate[c]).powi(2)).sum();
                (squares / (count - 1.0) / count).sqrt()
            });
            Ok(Shot {
                patch: frames[0].patch,
                role: frames[0].role,
                duration: frames.iter().map(|f| f.duration).sum::<f64>() / count,
                rate,
                error,
                texture: frames.iter().map(|f| f.texture).fold(0.0, f64::max),
            })
        })
        .collect()
}
