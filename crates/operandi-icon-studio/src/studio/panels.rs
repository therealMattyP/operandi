//! Panel icons for the window zones' content strip (window_pie CONTENTS)
//! that are drawn here rather than in the big sample functions.
use super::*;

/// The slug of a panel sample, or `None` for any other.
pub(super) fn slug(sample: Sample) -> Option<&'static str> {
    Some(match sample {
        Sample::ImagesPanel => "images-panel",
        Sample::PresetBrowserPanel => "preset-browser-panel",
        _ => return super::preset_browser::slug(sample),
    })
}

/// The mesh of a panel sample, or `None` for any other.
pub(super) fn sample_mesh(sample: Sample) -> Result<Option<Mesh>> {
    Ok(Some(match sample {
        Sample::ImagesPanel => symbol(framed_picture()?)?,
        Sample::PresetBrowserPanel => symbol(folder_with_ball()?)?,
        _ => return super::preset_browser::sample_mesh(sample),
    }))
}

/// A picture's contents in a `hx` by `hy` half-size rectangle at
/// (cx, cy) on a tile: two Ink mountains on the bottom edge and a round
/// Glow sun top left.
fn picture_marks(cx: f64, cy: f64, hx: f64, hy: f64) -> Result<Vec<Mesh>> {
    let at = |x: f64, y: f64| (cx + x * hx, cy + y * hy);
    let lift = |mesh: Mesh, z: f64| deformed(mesh, move |v| v + DVec3::Z * z);
    let (sx, sy) = at(-0.45, 0.42);
    let r = 0.22 * hx.min(hy);
    let sun: Vec<(f64, f64)> = (0..24)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k) / 24.;
            (sx + r * a.cos(), sy + r * a.sin())
        })
        .collect();
    Ok(vec![
        lift(
            slab(
                &[at(-0.92, -0.92), at(0.6, -0.92), at(-0.1, 0.28)],
                0.04,
                "Ink",
            )?,
            -0.01,
        ),
        lift(
            slab(
                &[
                    at(0.05, -0.92),
                    at(0.92, -0.92),
                    at(0.92, -0.25),
                    at(0.5, 0.05),
                ],
                0.04,
                "Ink",
            )?,
            -0.015,
        ),
        lift(slab(&sun, 0.04, "Glow")?, -0.01),
    ])
}

/// A framed landscape picture: a Clay frame standing proud of a Clay
/// backing that carries the picture's marks.
fn framed_picture() -> Result<Vec<Mesh>> {
    const W: f64 = 0.6;
    const H: f64 = 0.5;
    const RIM: f64 = 0.11;
    let backing = slab(&[(-W, -H), (W, -H), (W, H), (-W, H)], 0.06, CLAY)?;
    let mut parts = vec![deformed(backing, |v| v - DVec3::Z * 0.06)];
    for (x0, y0, x1, y1) in [
        (-W, -H + RIM * 0.5, W, -H + RIM * 0.5),
        (-W, H - RIM * 0.5, W, H - RIM * 0.5),
        (-W + RIM * 0.5, -H + RIM, -W + RIM * 0.5, H - RIM),
        (W - RIM * 0.5, -H + RIM, W - RIM * 0.5, H - RIM),
    ] {
        parts.push(bar(x0, y0, x1, y1, RIM, 0.14, CLAY)?);
    }
    parts.extend(picture_marks(0., 0., W - RIM, H - RIM)?);
    Ok(parts)
}

/// The Preset Browser: a Clay folder (back with its tab, a front flap
/// standing proud of it) and a gold ball, a preset, resting in front of
/// the flap's right corner. Same front-facing build as the Images icon so
/// the strip reads as one set.
fn folder_with_ball() -> Result<Vec<Mesh>> {
    const W: f64 = 0.62;
    const BOTTOM: f64 = -0.46;
    const TOP: f64 = 0.34;
    let back = slab(
        &[(-W, BOTTOM), (W, BOTTOM), (W, TOP), (-W, TOP)],
        0.06,
        CLAY,
    )?;
    let tab = slab(
        &[
            (-W, TOP - 0.02),
            (-0.06, TOP - 0.02),
            (-0.16, TOP + 0.14),
            (-W, TOP + 0.14),
        ],
        0.06,
        CLAY,
    )?;
    // The flap is a little narrower at the top, as an open folder's is.
    let flap = slab(
        &[
            (-W, BOTTOM),
            (W, BOTTOM),
            (W - 0.04, 0.16),
            (-W + 0.04, 0.16),
        ],
        0.06,
        CLAY,
    )?;
    Ok(vec![
        deformed(back, |v| v - DVec3::Z * 0.08),
        deformed(tab, |v| v - DVec3::Z * 0.08),
        deformed(flap, |v| v + DVec3::Z * 0.04),
        ball(DVec3::new(0.34, -0.22, 0.26), 0.25, "Selected")?,
    ])
}
