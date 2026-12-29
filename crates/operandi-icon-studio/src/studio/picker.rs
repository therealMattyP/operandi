//! The colour picker's eyedropper button: an original glass dropper lying
//! across the picture, its dark rubber bulb up at the right and its
//! tapered clay tip down at the left. No drop of colour: the studio's
//! Selected yellow always means "selected".
use super::*;

/// The dropper's top (bulb end) and tip in the picture, screen right and up.
/// A diagonal so the long, thin shape fills the square frame.
const TOP_AT: (f64, f64) = (0.62, 0.62);
const TIP_AT: (f64, f64) = (-0.62, -0.62);
/// Where along the dropper (0 top, 1 tip) the bulb ends and the collar ends.
const BULB_END: f64 = 0.34;
const COLLAR_END: f64 = 0.42;
/// Where the glass barrel starts to taper toward the tip.
const TAPER_START: f64 = 0.78;
/// Radii: the bulb at its widest, the collar, the barrel and the tip.
const BULB_RADIUS: f64 = 0.23;
const COLLAR_RADIUS: f64 = 0.18;
const BARREL_RADIUS: f64 = 0.105;
const TIP_RADIUS: f64 = 0.035;
/// The smallest radius the rounded bulb end closes to (a tube needs one).
const END_RADIUS: f64 = 0.03;
/// Rings along each part, and sides round them.
const RINGS: usize = 24;
const SIDES: u32 = 16;

/// The slug of a colour picker sample, or `None` for any other.
pub(super) fn slug(sample: Sample) -> Option<&'static str> {
    Some(match sample {
        Sample::Eyedropper => "eyedropper",
        _ => return super::panels::slug(sample),
    })
}

/// The mesh of a colour picker sample, or `None` for any other.
pub(super) fn sample_mesh(sample: Sample) -> Result<Option<Mesh>> {
    Ok(Some(match sample {
        Sample::Eyedropper => eyedropper()?,
        _ => return super::panels::sample_mesh(sample),
    }))
}

/// A point `t` of the way from the top to the tip, in the picture's plane.
fn along_dropper(t: f64) -> DVec3 {
    let (right, up) = screen_axes();
    let at = |(x, y): (f64, f64)| right * x + up * y;
    at(TOP_AT).lerp(at(TIP_AT), t)
}

/// `RINGS + 1` points from `from` to `to` along the dropper.
fn span(from: f64, to: f64) -> Vec<DVec3> {
    (0..=RINGS)
        .map(|k| along_dropper(from + (to - from) * k as f64 / RINGS as f64))
        .collect()
}

/// The bulb's radius at `s` (0 its top, 1 where it meets the collar): a
/// rounded end that swells and narrows a little into the collar.
fn bulb_radius(s: f64) -> f64 {
    let swell = (std::f64::consts::PI * (0.08 + 0.84 * s)).sin();
    (BULB_RADIUS * swell.sqrt()).max(END_RADIUS)
}

/// The glass's radius at `s` (0 the collar's end, 1 the tip): straight,
/// then tapering to the tip.
fn glass_radius(s: f64) -> f64 {
    let t = COLLAR_END + (1. - COLLAR_END) * s;
    if t < TAPER_START {
        BARREL_RADIUS
    } else {
        let k = (t - TAPER_START) / (1. - TAPER_START);
        BARREL_RADIUS + (TIP_RADIUS - BARREL_RADIUS) * k
    }
}

fn eyedropper() -> Result<Mesh> {
    merge(vec![
        tube_with(&span(0., BULB_END), bulb_radius, SIDES, "Ink")?,
        tube(&span(BULB_END, COLLAR_END), COLLAR_RADIUS, SIDES, "Ink")?,
        tube_with(&span(COLLAR_END, 1.), glass_radius, SIDES, CLAY)?,
    ])
}
