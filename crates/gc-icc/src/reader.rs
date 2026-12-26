use gc_color::Mat3;

use crate::layout::{HEADER, TAG_ENTRY};
use crate::{IccError, VideoCurves};

/// Curva de un canal tal como la guarda el perfil.
#[derive(Debug, Clone, PartialEq)]
pub enum Curve {
    Gamma(f64),
    /// Luz para niveles repartidos por igual entre 0 y 1.
    Table(Vec<u16>),
    /// Curva por tramos de ICC v4: número de función y parámetros.
    Parametric(u16, Vec<f64>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub version: (u8, u8),
    /// Canales a XYZ, adaptados a D50.
    pub matrix: Mat3,
    pub curves: [Curve; 3],
    pub video_curves: Option<VideoCurves>,
}

/// Lee un perfil de pantalla de tipo matriz.
///
/// # Errors
/// [`IccError::Malformed`] si está roto y [`IccError::Unsupported`] si es de otra clase.
pub fn read(data: &[u8]) -> Result<Profile, IccError> {
    if data.len() < HEADER + 4 || &data[36..40] != b"acsp" {
        return Err(IccError::Malformed("missing signature"));
    }
    if u32_at(data, 0)? as usize != data.len() {
        return Err(IccError::Malformed("wrong size"));
    }
    if &data[12..16] != b"mntr" || &data[16..20] != b"RGB " {
        return Err(IccError::Unsupported("not an RGB display"));
    }
    let tag = |signature: &[u8; 4]| find_tag(data, signature);
    if tag(b"A2B0")?.is_some() {
        return Err(IccError::Unsupported("table based"));
    }
    let required = |signature| tag(signature)?.ok_or(IccError::Malformed("missing tag"));
    let columns = [
        xyz(required(b"rXYZ")?)?,
        xyz(required(b"gXYZ")?)?,
        xyz(required(b"bXYZ")?)?,
    ];
    let curves = [
        curve(required(b"rTRC")?)?,
        curve(required(b"gTRC")?)?,
        curve(required(b"bTRC")?)?,
    ];
    Ok(Profile {
        version: (data[8], data[9] >> 4),
        matrix: Mat3::from_columns(columns),
        curves,
        video_curves: tag(b"vcgt")?.map(video_card).transpose()?,
    })
}

fn find_tag<'a>(data: &'a [u8], signature: &[u8; 4]) -> Result<Option<&'a [u8]>, IccError> {
    let count = u32_at(data, HEADER)? as usize;
    let table = slice(data, HEADER + 4, count.saturating_mul(TAG_ENTRY))?;
    for entry in table.as_chunks::<TAG_ENTRY>().0 {
        if entry[..4] == signature[..] {
            let (offset, size) = (u32_at(entry, 4)? as usize, u32_at(entry, 8)? as usize);
            return slice(data, offset, size).map(Some);
        }
    }
    Ok(None)
}

fn xyz(tag: &[u8]) -> Result<[f64; 3], IccError> {
    expect_type(tag, b"XYZ ")?;
    Ok([fixed_at(tag, 8)?, fixed_at(tag, 12)?, fixed_at(tag, 16)?])
}

fn curve(tag: &[u8]) -> Result<Curve, IccError> {
    if expect_type(tag, b"curv").is_ok() {
        let count = u32_at(tag, 8)? as usize;
        let values = u16_values(slice(tag, 12, count.saturating_mul(2))?);
        return Ok(match values.as_slice() {
            [] => Curve::Gamma(1.0),
            [gamma] => Curve::Gamma(f64::from(*gamma) / 256.0),
            _ => Curve::Table(values),
        });
    }
    expect_type(tag, b"para")?;
    let function = u16_at(tag, 8)?;
    let count = match function {
        0 => 1,
        1 => 3,
        2 => 4,
        3 => 5,
        4 => 7,
        _ => return Err(IccError::Malformed("unknown curve function")),
    };
    let parameters = (0..count)
        .map(|i| fixed_at(tag, 12 + 4 * i))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(match (function, parameters.as_slice()) {
        (0, [gamma]) => Curve::Gamma(*gamma),
        _ => Curve::Parametric(function, parameters),
    })
}

fn video_card(tag: &[u8]) -> Result<VideoCurves, IccError> {
    expect_type(tag, b"vcgt")?;
    match u32_at(tag, 8)? {
        0 => {
            let (channels, entries, bytes) = (u16_at(tag, 12)?, u16_at(tag, 14)?, u16_at(tag, 16)?);
            if channels != 3 {
                return Err(IccError::Unsupported("video curves without three channels"));
            }
            let entries = usize::from(entries);
            let size = usize::from(bytes);
            let read = |channel: usize| -> Result<Vec<u16>, IccError> {
                let raw = slice(tag, 18 + channel * entries * size, entries * size)?;
                match size {
                    1 => Ok(raw.iter().map(|v| u16::from(*v) * 257).collect()),
                    2 => Ok(u16_values(raw)),
                    _ => Err(IccError::Malformed("wrong video curve precision")),
                }
            };
            VideoCurves::new([read(0)?, read(1)?, read(2)?])
        }
        1 => {
            // Fórmula en vez de tabla: gamma, mínimo y máximo de cada canal.
            let build = |channel: usize| -> Result<Vec<f64>, IccError> {
                let base = 12 + channel * 12;
                let (gamma, low, high) = (
                    fixed_at(tag, base)?,
                    fixed_at(tag, base + 4)?,
                    fixed_at(tag, base + 8)?,
                );
                Ok((0..256)
                    .map(|i| low + (high - low) * (f64::from(i) / 255.0).powf(gamma))
                    .collect())
            };
            VideoCurves::from_levels(&[build(0)?, build(1)?, build(2)?])
        }
        _ => Err(IccError::Malformed("unknown video curve type")),
    }
}

fn expect_type(tag: &[u8], signature: &[u8; 4]) -> Result<(), IccError> {
    if tag.starts_with(signature) {
        Ok(())
    } else {
        Err(IccError::Malformed("unexpected tag type"))
    }
}

fn slice(data: &[u8], offset: usize, size: usize) -> Result<&[u8], IccError> {
    offset
        .checked_add(size)
        .and_then(|end| data.get(offset..end))
        .ok_or(IccError::Malformed("data ends too early"))
}

fn u32_at(data: &[u8], offset: usize) -> Result<u32, IccError> {
    let bytes = slice(data, offset, 4)?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn u16_at(data: &[u8], offset: usize) -> Result<u16, IccError> {
    let bytes = slice(data, offset, 2)?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn fixed_at(data: &[u8], offset: usize) -> Result<f64, IccError> {
    Ok(f64::from(u32_at(data, offset)?.cast_signed()) / 65_536.0)
}

fn u16_values(raw: &[u8]) -> Vec<u16> {
    raw.as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect()
}
