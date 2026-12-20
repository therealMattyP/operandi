//! Coverage of the sparse edges projected from the satin primitive studies.
//! One mask per physical size preserves the subpixel strokes on small buttons.

use crate::Picture;
use std::path::Path;

const CHARCOAL: [u8; 3] = [30, 40, 52];
const OPACITY: f32 = 0.82;

/// Composite in display space, as in the approved 32 px toolbar proof.
/// Only colour changes, so antialiased edges and holes keep their coverage.
pub(super) fn apply(folder: &Path, picture: &mut Picture) -> Result<(), String> {
    let path = folder.join(format!("{}.png", picture.px));
    let mask = image::open(&path)
        .map_err(|err| format!("Couldn't read {}: {err}", path.display()))?
        .into_luma8();
    if mask.dimensions() != (picture.px, picture.px) {
        return Err(format!("Wrong wire mask dimensions in {}", path.display()));
    }
    for (pixel, &coverage) in picture
        .rgba8
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(mask.as_raw())
    {
        if pixel[3] == 0 || coverage == 0 {
            continue;
        }
        let amount = OPACITY * f32::from(coverage) / 255.;
        for (channel, ink) in pixel[..3].iter_mut().zip(CHARCOAL) {
            let base = f32::from(*channel);
            *channel = (base + amount * (f32::from(ink) - base)).round() as u8;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Outline, renders};

    #[test]
    fn primitive_wires_cover_all_sizes_and_preserve_transparency() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/icon-studio/wires");
        for slug in [
            "prim-capsule",
            "prim-cone",
            "prim-cube",
            "prim-cylinder",
            "prim-ellipsoid",
            "prim-plane",
            "prim-sphere",
            "prim-torus",
            "text",
        ] {
            for (size, scale) in renders() {
                let px = size * scale;
                let mut picture = Picture {
                    px,
                    outline: Outline::None,
                    rgba8: [180, 190, 200, 127].repeat((px * px) as usize),
                };
                apply(&root.join(slug), &mut picture).unwrap();
                let mut pixels = picture.rgba8.as_chunks::<4>().0.iter();
                assert!(pixels.clone().all(|p| p[3] == 127));
                assert!(pixels.clone().any(|p| p[0] < 180), "{slug} at {px}");
                assert!(pixels.any(|p| p[0] == 180), "{slug} at {px}");
            }
        }
    }
}
