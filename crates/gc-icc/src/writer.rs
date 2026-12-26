use gc_color::{D50, Mat3, Xyz};

use crate::layout::{HEADER, TAG_ENTRY};
use crate::{IccError, VideoCurves};

/// Una pantalla ya corregida, lista para describirla en un perfil.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayProfile<'a> {
    pub description: &'a str,
    /// Luz de cada canal a XYZ, tal como se ve con las curvas puestas.
    pub matrix: Mat3,
    pub gamma: f64,
    /// Las que la tarjeta gráfica tiene que aplicar para que lo anterior sea cierto.
    pub video_curves: Option<VideoCurves>,
}

const BRADFORD: Mat3 = Mat3([
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
]);

/// Escribe un perfil ICC v4.
///
/// No lleva fecha real: el mismo perfil da siempre los mismos bytes, y así los sistemas, que los
/// reconocen por su suma de comprobación, no lo toman por otro distinto.
///
/// # Errors
/// Si la matriz o la gamma no caben en los números de coma fija del formato.
pub fn write(profile: &DisplayProfile<'_>) -> Result<Vec<u8>, IccError> {
    let white = Xyz(profile.matrix.apply([1.0; 3]));
    if !white.is_finite() || white.y() <= 0.0 {
        return Err(IccError::BadMatrix);
    }
    let adaptation = adapt_to_d50(white.scaled(1.0 / white.y()))?;
    let relative = Mat3(profile.matrix.0.map(|row| row.map(|v| v / white.y())));
    let columns = adaptation.times(&relative);

    let mut tags: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"desc", text(profile.description)),
        (*b"cprt", text("No copyright, use freely")),
        (*b"wtpt", xyz(D50.0)?),
        (*b"chad", fixed_array(&adaptation.0.concat())?),
        (*b"rXYZ", xyz(columns.column(0))?),
        (*b"gXYZ", xyz(columns.column(1))?),
        (*b"bXYZ", xyz(columns.column(2))?),
    ];
    let tone = gamma(profile.gamma)?;
    for signature in [*b"rTRC", *b"gTRC", *b"bTRC"] {
        tags.push((signature, tone.clone()));
    }
    if let Some(curves) = &profile.video_curves {
        tags.push((*b"vcgt", video_card(curves)));
    }
    Ok(assemble(&tags))
}

/// Matriz de Bradford que lleva ese blanco (de luminancia 1) a D50.
fn adapt_to_d50(white: Xyz) -> Result<Mat3, IccError> {
    let from = BRADFORD.apply(white.0);
    let to = BRADFORD.apply(D50.0);
    if from.iter().any(|v| *v <= 0.0) {
        return Err(IccError::BadMatrix);
    }
    let scale = Mat3::diagonal(std::array::from_fn(|i| to[i] / from[i]));
    let back = BRADFORD.inverse().map_err(|_| IccError::BadMatrix)?;
    Ok(back.times(&scale).times(&BRADFORD))
}

fn assemble(tags: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut table = (tags.len() as u32).to_be_bytes().to_vec();
    let mut data: Vec<u8> = Vec::new();
    let start = HEADER + 4 + tags.len() * TAG_ENTRY;
    let mut written: Vec<(&[u8], usize)> = Vec::new();
    for (signature, content) in tags {
        // Las tres curvas son iguales: el formato deja que compartan los mismos bytes.
        let shared = written.iter().find(|(c, _)| *c == content.as_slice());
        let offset = if let Some((_, offset)) = shared {
            *offset
        } else {
            let offset = start + data.len();
            data.extend(content);
            data.resize(data.len().next_multiple_of(4), 0);
            written.push((content, offset));
            offset
        };
        table.extend(signature);
        table.extend((offset as u32).to_be_bytes());
        table.extend((content.len() as u32).to_be_bytes());
    }

    let mut out = Vec::with_capacity(start + data.len());
    out.extend(((start + data.len()) as u32).to_be_bytes());
    out.extend([0; 4]);
    out.extend([4, 0x40, 0, 0]);
    out.extend(b"mntrRGB XYZ ");
    for part in [2026_u16, 1, 1, 0, 0, 0] {
        out.extend(part.to_be_bytes());
    }
    out.extend(b"acsp");
    out.resize(68, 0);
    // Blanco D50 con los enteros exactos que pide la especificación.
    for value in [0x0000_F6D6_u32, 0x0001_0000, 0x0000_D32D] {
        out.extend(value.to_be_bytes());
    }
    out.resize(HEADER, 0);
    out.extend(table);
    out.extend(data);
    out
}

fn fixed(value: f64) -> Result<[u8; 4], IccError> {
    let scaled = (value * 65_536.0).round();
    if scaled.is_finite() && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&scaled) {
        Ok((scaled as i32).to_be_bytes())
    } else {
        Err(IccError::BadMatrix)
    }
}

fn fixed_array(values: &[f64]) -> Result<Vec<u8>, IccError> {
    let mut out = b"sf32\0\0\0\0".to_vec();
    for value in values {
        out.extend(fixed(*value)?);
    }
    Ok(out)
}

fn xyz(values: [f64; 3]) -> Result<Vec<u8>, IccError> {
    let mut out = b"XYZ \0\0\0\0".to_vec();
    for value in values {
        out.extend(fixed(value)?);
    }
    Ok(out)
}

fn gamma(value: f64) -> Result<Vec<u8>, IccError> {
    if !(0.1..=10.0).contains(&value) {
        return Err(IccError::BadGamma);
    }
    let mut out = b"para\0\0\0\0\0\0\0\0".to_vec();
    out.extend(fixed(value)?);
    Ok(out)
}

fn text(content: &str) -> Vec<u8> {
    let encoded: Vec<u8> = content.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut out = b"mluc\0\0\0\0".to_vec();
    out.extend(1_u32.to_be_bytes());
    out.extend(12_u32.to_be_bytes());
    out.extend(b"enUS");
    out.extend((encoded.len() as u32).to_be_bytes());
    out.extend(28_u32.to_be_bytes());
    out.extend(encoded);
    out
}

fn video_card(curves: &VideoCurves) -> Vec<u8> {
    let mut out = b"vcgt\0\0\0\0\0\0\0\0".to_vec();
    // `VideoCurves` ya garantiza que las entradas caben en 16 bits.
    for value in [3, curves.entries() as u16, 2] {
        out.extend(value.to_be_bytes());
    }
    for channel in curves.channels() {
        out.extend(channel.iter().flat_map(|v| v.to_be_bytes()));
    }
    out
}
