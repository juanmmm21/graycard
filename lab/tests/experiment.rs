//! El experimento entero con una cámara y unas pantallas inventadas, pasando por el CSV.

// Las funciones de apoyo no llevan #[test], y clippy no ve que son parte de las pruebas.
#![allow(clippy::unwrap_used)]

use gc_color::matrix::Mat3;
use gc_color::{Verdict, srgb_to_xyz};
use gc_lab::Run;
use gc_lab::analysis::{
    camera_from_reference, compare_grays, linearity, match_screens, repeatability, screen,
};

const SEQUENCE: &str = include_str!("../patches/sequence.json");
const PAGE: &str = include_str!("../patches/index.html");

const HEADER: &str = "screen,placement,test,slot,patch_r,patch_g,patch_b,role,frame,duration_s,iso,aperture,r,g1,g2,b,sd_r,sd_g1,sd_g2,sd_b,clipped\n";
const SENSOR: Mat3 = Mat3([[0.60, 0.25, 0.03], [0.22, 1.05, 0.12], [0.02, 0.28, 0.70]]);
const COOL: Mat3 = Mat3([[0.40, 0.33, 0.22], [0.21, 0.68, 0.085], [0.02, 0.10, 1.15]]);
const WARM: Mat3 = Mat3([[0.50, 0.38, 0.17], [0.26, 0.78, 0.07], [0.02, 0.11, 0.85]]);

fn patches() -> Vec<([u16; 3], String)> {
    let sequence: serde_json::Value = serde_json::from_str(SEQUENCE).unwrap();
    sequence["patches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let rgb = std::array::from_fn(|c| p["rgb"][c].as_u64().unwrap() as u16);
            (rgb, p["role"].as_str().unwrap().to_owned())
        })
        .collect()
}

/// Lo que apuntaría el teléfono si la pantalla fuera `late` parches por detrás.
fn csv(name: &str, late: usize, light: impl Fn([f64; 3]) -> [f64; 3]) -> String {
    let patches = patches();
    let mut out = HEADER.to_owned();
    for (slot, ([pr, pg, pb], role)) in patches.iter().enumerate() {
        let shown = patches[slot.saturating_sub(late)].0;
        let seen = SENSOR.apply(light(shown.map(|v| f64::from(v) / 255.0)));
        for frame in 0..3 {
            // Una milésima de diferencia entre fotos, para que haya ruido que estimar.
            let [r, g, b] = seen.map(|v| 0.5 * v * (1.0 + 0.001 * (f64::from(frame) - 1.0)));
            out += &format!(
                "{name},1,color,{slot},{pr},{pg},{pb},{role},{frame},0.05,50,2.8,{r},{g},{g},{b},0,0,0,0,0\n"
            );
        }
    }
    out
}

fn panel(matrix: Mat3, gamma: f64) -> impl Fn([f64; 3]) -> [f64; 3] {
    move |drive| {
        matrix
            .apply(drive.map(|d| d.powf(gamma)))
            .map(|v| v + 0.001)
    }
}

fn camera() -> gc_color::CameraMatrix {
    let reference = csv("macbook", 0, |drive| srgb_to_xyz(drive).0);
    camera_from_reference(&Run::parse(&reference).unwrap()).unwrap()
}

#[test]
fn the_page_and_the_app_use_the_same_sequence() {
    let start = "<script type=\"application/json\" id=\"sequence\">";
    let embedded = PAGE.split_once(start).unwrap().1;
    let embedded = embedded.split_once("</script>").unwrap().0;
    let page: serde_json::Value = serde_json::from_str(embedded).unwrap();
    let file: serde_json::Value = serde_json::from_str(SEQUENCE).unwrap();
    assert_eq!(page, file);
}

#[test]
fn two_screens_are_measured_and_matched() {
    let camera = camera();
    assert!(camera.max_error() < 0.1, "{}", camera.max_error());

    let measure = |name: &str, light: &dyn Fn([f64; 3]) -> [f64; 3]| {
        let run = Run::parse(&csv(name, 0, light)).unwrap();
        screen(&camera, &run).unwrap()
    };
    let (cool, warm) = (panel(COOL, 2.1), panel(WARM, 2.4));
    let screens = [measure("cool", &cool), measure("warm", &warm)];
    assert!(screens.iter().all(|s| s.report.verdict() == Verdict::Fits));

    let worst = |a: &_, b: &_| {
        compare_grays(a, b)
            .iter()
            .map(|g| g.delta_e)
            .fold(0.0, f64::max)
    };
    let before = worst(&screens[0], &screens[1]);
    let corrections = match_screens(&screens, 1024).unwrap();
    let after = worst(
        &measure("cool", &|d| cool(corrections[0].apply(d))),
        &measure("warm", &|d| warm(corrections[1].apply(d))),
    );
    assert!(before > 5.0 && after < 1.0, "{before} -> {after}");
}

#[test]
fn a_sequence_out_of_step_is_refused() {
    let camera = camera();
    for late in 1..=8 {
        let run = Run::parse(&csv("late", late, panel(COOL, 2.2))).unwrap();
        let error = screen(&camera, &run).unwrap_err().to_string();
        assert!(error.contains("out of step"), "{late}: {error}");
    }
}

fn whites(placement: u32, tint: [f64; 3]) -> Run {
    let mut out = HEADER.to_owned();
    let light = srgb_to_xyz([1.0; 3]).0;
    let seen = SENSOR.apply(std::array::from_fn(|c| light[c] * tint[c]));
    for slot in 0..10 {
        for frame in 0..3 {
            let wobble = 1.0 + 0.0005 * f64::from((slot + frame) % 3);
            let [r, g, b] = seen.map(|v| 0.5 * v * wobble);
            out += &format!(
                "asus,{placement},repeat,{slot},255,255,255,white,{frame},0.05,50,2.8,{r},{g},{g},{b},0,0,0,0,0\n"
            );
        }
    }
    Run::parse(&out).unwrap()
}

#[test]
fn placing_the_phone_again_is_told_apart_from_noise() {
    let camera = camera();
    let against_first = |tint| repeatability(&camera, &[whites(1, [1.0; 3]), whites(2, tint)]);

    let steady = against_first([1.0; 3]).unwrap();
    assert!(steady.between.unwrap() < 0.1);

    let moved = against_first([1.0, 1.0, 1.1]).unwrap();
    assert!(moved.within.iter().all(|(_, worst)| *worst < 0.1));
    assert!(moved.between.unwrap() > 2.0);

    let dimmer = against_first([0.9; 3]).unwrap();
    assert!(dimmer.between.unwrap() > 1.0);
    assert!(dimmer.between_tone.unwrap() < 0.1);

    let single = repeatability(&camera, &[whites(1, [1.0; 3])]).unwrap();
    assert_eq!(single.between, None);
}

#[test]
fn a_sensor_that_bends_fails_linearity() {
    let worst = |bend: f64| {
        let mut out = HEADER.to_owned();
        for (slot, duration) in [0.05, 0.025, 0.0125, 0.00625].iter().enumerate() {
            let signal = duration * 12.0;
            let s = signal * (1.0 - bend * signal);
            for frame in 0..3 {
                out += &format!(
                    "asus,1,linearity,{slot},255,255,255,white,{frame},{duration},50,2.8,{s},{s},{s},{s},0,0,0,0,0\n"
                );
            }
        }
        linearity(&Run::parse(&out).unwrap())
            .unwrap()
            .iter()
            .flat_map(|p| p.deviation)
            .fold(0.0, |worst: f64, v| worst.max(v.abs()))
    };
    assert!(worst(0.0) < 1e-9);
    assert!(worst(0.1) > 0.02);
}

#[test]
fn bad_files_say_what_is_wrong() {
    let problem = |text: &str| Run::parse(text).unwrap_err().to_string();
    assert!(problem("").contains("empty"));
    assert!(problem(HEADER).contains("no measurements"));
    assert!(problem("screen,placement\nasus,1\n").contains("missing column test"));
    let row = "asus,1,repeat,0,255,255,255,white,0,0.05,50,2.8,0.5,0.5,0.5,0.5,0,0,0,0,0.2\n";
    assert!(problem(&format!("{HEADER}{row}")).contains("overexposed"));
}

#[test]
fn a_different_aperture_is_not_mistaken_for_a_different_light() {
    let text = csv("asus", 0, panel(COOL, 2.2));
    let wide = Run::parse(&text.replace(",50,2.8,", ",50,1.48,")).unwrap();
    let run = Run::parse(&text).unwrap();
    assert!(run.check_same_aperture(&run).is_ok());
    let error = run.check_same_aperture(&wide).unwrap_err().to_string();
    assert!(
        error.contains("f/2.80") && error.contains("f/1.48"),
        "{error}"
    );

    let moved = Run::parse(&text.replacen(",50,2.8,", ",50,1.48,", 1)).unwrap_err();
    assert!(moved.to_string().contains("aperture changed"), "{moved}");
}
