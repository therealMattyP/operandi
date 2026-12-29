use super::{Rd, nested};
use crate::Result;
use crate::interchange::lwo_write::image::Sampling;
use crate::texture_locator::Tiling;

const INVALID: &str = "Invalid UV image setting";

pub(super) fn read(data: &[u8], normal: bool) -> Result<Sampling> {
    let values = |key: &[u8; 4], count: usize| -> Result<[f64; 3]> {
        let bytes = nested(data, &[key, b"VPRM", b"VPVL", b"    "])?.ok_or(INVALID)?;
        let mut r = Rd::new(bytes);
        let mut out = [0.; 3];
        for v in &mut out[..count] {
            *v = r.f32()?;
            if !v.is_finite() {
                return Err(INVALID.into());
            }
        }
        // The full re-encoding check rejects envelopes and trailing bytes.
        Ok(out)
    };
    let scalar = |key: &[u8; 4]| values(key, 1).map(|v| v[0]);
    let tiling = |key: &[u8; 4]| -> Result<Tiling> {
        match Rd::new(nested(data, &[key])?.ok_or(INVALID)?).u32()? {
            0 => Ok(Tiling::Reset),
            1 => Ok(Tiling::Repeat),
            2 => Ok(Tiling::Mirror),
            3 => Ok(Tiling::Edge),
            _ => Err(INVALID.into()),
        }
    };
    let s = Sampling {
        repeat: [scalar(b"IUTD")?, scalar(b"IVTD")?],
        tiling: [tiling(b"IUTL")?, tiling(b"IVTL")?],
        amplitude: scalar(b"IBMP")?,
        opacity: if normal { 1. } else { scalar(b"IOPC")? },
        background: if normal { [0.; 3] } else { values(b"IBGC", 3)? },
        scale: values(b"ISCL", 3)?,
        position: values(b"IPOS", 3)?,
        rotation: values(b"IROT", 3)?,
    };
    // Match TextureLocator's validation bound so one unusable sample
    // cannot prevent loading the entire object.
    const MAX_REPEAT: f64 = 1e6;
    // The material channel stores a distance, while IBMP is a ratio.
    const MAX_DISTANCE: f64 = 1e6;
    let height = crate::shader_tree::MaterialChannels::default().bump_amplitude * s.amplitude;
    if s.repeat.iter().any(|v| v.abs() > MAX_REPEAT)
        || !(0.0..=1.).contains(&s.opacity)
        || !(0.0..=MAX_DISTANCE).contains(&height)
    {
        return Err(INVALID.into());
    }
    Ok(s)
}
