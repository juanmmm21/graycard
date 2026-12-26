use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use gc_color::{CameraMatrix, Verdict};
use gc_icc::{DisplayProfile, VideoCurves, write};
use gc_lab::analysis::{
    LINEARITY_GOAL, Repeatability, Screen, camera_from_reference, compare_grays, linearity,
    match_screens, repeatability, screen,
};
use gc_lab::{LabError, Run};

/// Mutter 50 usa 1024 niveles con las dos tarjetas del PC; el sistema interpola si son otros.
const CURVE_ENTRIES: usize = 1024;

/// Por encima de esto, la dispersión dentro del recorte ya no parece ruido del sensor.
const TEXTURE_LIMIT: f64 = 0.05;

#[derive(Parser)]
#[command(
    about = "Analyze the runs exported by the graycard iPhone app",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Fit the camera matrix on the reference screen and show how far to trust it
    Reference { reference: PathBuf },
    /// How much white moves without touching the phone and after placing it again
    Repeat {
        #[arg(long)]
        reference: PathBuf,
        #[arg(required = true)]
        runs: Vec<PathBuf>,
    },
    /// Whether twice the exposure gives twice the signal
    Linearity { run: PathBuf },
    /// Gray differences between two screens
    Compare {
        #[arg(long)]
        reference: PathBuf,
        first: PathBuf,
        second: PathBuf,
    },
    /// Write one ICC profile per screen that brings their grays together
    Match {
        #[arg(long)]
        reference: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(required = true)]
        runs: Vec<PathBuf>,
    },
}

fn main() -> ExitCode {
    match run(&Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: &Command) -> Result<(), LabError> {
    match command {
        Command::Reference { reference } => {
            load_reference(reference)?;
        }
        Command::Repeat { reference, runs } => {
            let reference = load_reference(reference)?;
            let runs = runs
                .iter()
                .map(|p| reference.load(p))
                .collect::<Result<Vec<_>, _>>()?;
            show_repeatability(&repeatability(&reference.camera, &runs)?);
        }
        Command::Linearity { run } => show_linearity(&load(run)?)?,
        Command::Compare {
            reference,
            first,
            second,
        } => {
            let reference = load_reference(reference)?;
            let (first, second) = (
                load_screen(&reference, first)?,
                load_screen(&reference, second)?,
            );
            println!("\ngray   dE2000");
            let grays = compare_grays(&first, &second);
            for gray in &grays {
                println!(
                    "{:4.0}   {:.2} ± {:.2}",
                    gray.level * 255.0,
                    gray.delta_e,
                    gray.uncertainty
                );
            }
            let mean = grays.iter().map(|g| g.delta_e).sum::<f64>() / grays.len() as f64;
            println!("mean   {mean:.2}");
            println!("The ± only covers noise, not how the camera sees each backlight.");
        }
        Command::Match {
            reference,
            out,
            runs,
        } => {
            let reference = load_reference(reference)?;
            let screens = runs
                .iter()
                .map(|p| load_screen(&reference, p))
                .collect::<Result<Vec<_>, _>>()?;
            write_profiles(&screens, out)?;
        }
    }
    Ok(())
}

fn load(path: &Path) -> Result<Run, LabError> {
    let run = Run::load(path)?;
    if run.texture() > TEXTURE_LIMIT {
        println!(
            "warning: {} varies {:.1} % inside the measured area; look for moiré or reflections",
            run.screen,
            run.texture() * 100.0
        );
    }
    Ok(run)
}

/// La toma del patrón y la matriz que sale de ella.
struct Reference {
    run: Run,
    camera: CameraMatrix,
}

impl Reference {
    /// Una toma que se puede comparar con el patrón.
    fn load(&self, path: &Path) -> Result<Run, LabError> {
        let run = load(path)?;
        self.run.check_same_aperture(&run)?;
        Ok(run)
    }
}

fn load_reference(path: &Path) -> Result<Reference, LabError> {
    let run = load(path)?;
    let camera = camera_from_reference(&run)?;
    println!(
        "camera matrix from {}: dE2000 {:.2} mean, {:.2} max on colors left out of the fit",
        run.screen,
        camera.mean_error(),
        camera.max_error()
    );
    Ok(Reference { run, camera })
}

fn load_screen(reference: &Reference, path: &Path) -> Result<Screen, LabError> {
    let measured = screen(&reference.camera, &reference.load(path)?)?;
    let verdict = match measured.report.verdict() {
        Verdict::Fits => "fits the model",
        Verdict::DoesNotFit => "DOES NOT fit the model",
        Verdict::TooNoisy => "is too noisy to tell",
    };
    println!(
        "{}: {verdict}; control dE2000 {:.2} mean ± {:.2}, {:.2} max; white drift {:.2}",
        measured.name,
        measured.report.mean(),
        measured.report.mean_uncertainty(),
        measured.report.max(),
        measured.drift.worst
    );
    if let Some(tone) = measured.model.white().chromaticity() {
        println!(
            "  white: {:.0} % of the reference luminance, xy {:.4} {:.4}",
            measured.model.white().y() * 100.0,
            tone.x,
            tone.y
        );
    }
    Ok(measured)
}

fn show_repeatability(result: &Repeatability) {
    for (placement, worst) in &result.within {
        println!(
            "placement {placement}: dE2000 up to {worst:.2} without touching the phone ({})",
            goal(*worst < Repeatability::GOAL)
        );
    }
    match (result.between, result.between_tone) {
        (Some(total), Some(tone)) => {
            println!(
                "placing it again: dE2000 up to {total:.2}, {tone:.2} of tone alone ({})",
                goal(total < Repeatability::GOAL)
            );
            if total > Repeatability::ABANDON {
                println!(
                    "ABANDON: it is over the limit of {:.0} set before measuring",
                    Repeatability::ABANDON
                );
            }
        }
        _ => println!("only one placement: the abandon criterion cannot be checked yet"),
    }
}

fn show_linearity(run: &Run) -> Result<(), LabError> {
    let points = linearity(run)?;
    let mut worst: f64 = 0.0;
    println!("exposure      red    green     blue");
    for point in &points {
        let [r, g, b] = point.deviation.map(|v| v * 100.0);
        println!(
            "{:6.1} ms  {r:+5.2} %  {g:+5.2} %  {b:+5.2} %",
            point.duration * 1000.0
        );
        worst = point
            .deviation
            .iter()
            .fold(worst, |worst, v| worst.max(v.abs()));
    }
    println!(
        "worst deviation: {:.2} % ({})",
        worst * 100.0,
        goal(worst < LINEARITY_GOAL)
    );
    Ok(())
}

fn goal(met: bool) -> &'static str {
    if met { "goal met" } else { "goal NOT met" }
}

fn write_profiles(screens: &[Screen], out: &Path) -> Result<(), LabError> {
    let corrections = match_screens(screens, CURVE_ENTRIES)?;
    std::fs::create_dir_all(out).map_err(|source| unwritable(out, source))?;
    for (screen, correction) in screens.iter().zip(&corrections) {
        let bytes = write(&DisplayProfile {
            description: &format!("graycard {}", screen.name),
            matrix: correction.corrected_matrix,
            gamma: correction.gamma,
            video_curves: Some(VideoCurves::from_levels(&correction.curves)?),
        })?;
        let path = out.join(format!("graycard-{}.icc", file_name(&screen.name)));
        std::fs::write(&path, bytes).map_err(|source| unwritable(&path, source))?;
        let [r, g, b] = correction.white_light.map(|v| v * 100.0);
        println!(
            "wrote {} (white at {r:.0} % red, {g:.0} % green, {b:.0} % blue)",
            path.display()
        );
    }
    Ok(())
}

/// El nombre de la pantalla lo escribe una persona: que no pueda salirse de la carpeta.
fn file_name(screen: &str) -> String {
    screen
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect()
}

fn unwritable(path: &Path, source: std::io::Error) -> LabError {
    LabError::Unusable(format!("cannot write {}: {source}", path.display()))
}
