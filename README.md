# graycard

Match the grays of the screens on your desk, using an iPhone camera as the sensor and a MacBook display as the reference.

Two monitors side by side rarely agree on what white is. A colorimeter fixes that; graycard explores how far you can get with the phone you already own. The phone takes RAW photos of color patches, a Rust program turns them into a model of each screen, and the result is one ICC profile per monitor.

This is a feasibility experiment, not a calibration tool. It reports how consistent the measurements are with each other, never how accurate they are: only a colorimeter can tell you that.

## How it works

```text
 iPhone (Swift)                          Computer (Rust)
 ┌────────────────────┐                  ┌───────────────────────────────┐
 │ Bayer RAW photo    │                  │ camera matrix, from MacBook   │
 │ fixed focus, ISO   │                  │ model of each screen          │
 │ mean of the center │──── CSV ────────►│ check on unseen patches       │
 └─────────▲──────────┘                  │ common white and gray curves  │
           │ light                       │ one ICC profile per screen    │
 ┌─────────┴──────────┐                  └───────────────────────────────┘
 │ patch page (HTML)  │
 └────────────────────┘
```

1. **Measure.** The app locks focus at infinity, so the pixel grid blurs away instead of causing moiré, uses the same aperture every time on phones that can change it, and picks exposures that last a whole number of 60 Hz refreshes. It subtracts the black level each photo declares and keeps only averages; no image leaves the phone.
2. **Learn the camera.** The MacBook shows known sRGB colors. Fitting them gives a 3×3 matrix from what this phone sees to CIE XYZ, along with its error on colors left out of the fit.
3. **Model each screen.** A black level, one curve per channel and a 3×3 matrix. Repeated whites cancel drift as the panel warms up.
4. **Check before correcting.** Control patches that never took part in the fit are compared with the prediction. If the screen does not behave like the model, graycard refuses to correct it.
5. **Match.** All screens are brought to the brightest D65 white that every one of them can reach, with gamma 2.2.

## What is in the repository

| Path | Contents |
| --- | --- |
| `crates/gc-color` | CIEDE2000, camera matrix, display model, correction curves. No I/O |
| `crates/gc-icc` | Reads and writes matrix ICC profiles with video card curves (`vcgt`) |
| `lab` | Command line analysis, the patch page and a GNOME profile tool |
| `ios/CaptureCore` | RAW statistics, exposure, timing and CSV, with no Apple frameworks |
| `ios/Graycard` | The SwiftUI app around the camera |
| `docs/decisions` | Why things are the way they are (in Spanish) |

## Usage

### Patches

Open `lab/patches/index.html` in a browser. On Linux, `lab/patches/show.sh` also keeps the screen awake and stops the browser from converting colors.

### iPhone app

It needs a Mac with Xcode, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and an iPhone whose main camera offers Bayer RAW.

```bash
cd ios
cp Local.xcconfig.example Local.xcconfig   # your development team
xcodegen
open Graycard.xcodeproj
```

### Analysis

```bash
cargo run -p gc-lab -- reference macbook.csv
cargo run -p gc-lab -- repeat    --reference macbook.csv asus-1.csv asus-2.csv asus-3.csv
cargo run -p gc-lab -- linearity asus-linearity.csv
cargo run -p gc-lab -- compare   --reference macbook.csv asus.csv samsung.csv
cargo run -p gc-lab -- match     --reference macbook.csv --out profiles asus.csv samsung.csv
```

### Profiles on GNOME

```bash
lab/gnome/profile.py status
lab/gnome/profile.py apply DP-3 profiles/graycard-asus.icc
lab/gnome/profile.py restore
```

`apply` remembers the profile that was there and `restore` brings it back.

## Limits

- **Metamerism.** Two backlights can look the same to the eye and different to the camera. The matrix learned from the MacBook is only fully right for screens with similar light.
- **The reference is a laptop.** Any error in the MacBook display carries over to everything matched to it.
- **Grays only, on GNOME.** Mutter 50 applies the curves of a profile to the whole desktop but not its matrix, so saturated colors still differ between panels.
- **SDR only.**

## Tests

```bash
cargo test --workspace
swift test --package-path ios/CaptureCore
```

CIEDE2000 is checked against the 34 pairs published by [Sharma, Wu and Dalal](https://hajim.rochester.edu/ece/sites/gsharma/ciede2000/). The display model and the correction run against simulated panels with noise, with drift, and with a white subpixel that breaks the model on purpose. The curves in a generated profile have been read back from the graphics card on GNOME 50. No results from real screens are published here.

## License

MIT
