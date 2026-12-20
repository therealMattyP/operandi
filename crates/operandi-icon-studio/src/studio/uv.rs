//! UV toolbox art. The silhouette carries the action even in the single
//! column of unlabelled buttons (UIC-22, TMB-03). Dimensions below are in
//! pixels of the smallest picture, measured from its centre, positive Y up.
//! All sizes use the same geometry, including the high-density renders.
//! Keep clear corners on wide shapes. The outline and the app's filter
//! both need room when a 16 px render is displayed at 12 px.

use super::*;
use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const NEW: &str = "New";
const SELECTED: &str = "Selected";
const INK: &str = "Ink";
/// Metres per pixel at 16 px. Leave the outer pixel for the outline.
const PIXEL: f64 = HALF_SIZE / 8.;
/// Slope towards the key, and the side visible per unit of extrusion.
const FACE_SLOPE: Point = (0.12, -0.18);
const SIDE_SLOPE: Point = (0.2, -0.3);
/// A little over one pixel of relief, with a visible lower right edge.
const DEPTH: f64 = 1.4;
const BEHIND: f64 = -1.6;
const FRONT: f64 = 1.6;
/// Enough facets to keep curves smooth at 128 px too.
const SIDES: u32 = 32;
type Point = (f64, f64);

/// Tilt the faces slightly up towards the key. Keep long horizontal and
/// vertical edges square to the picture, especially on the Align buttons.
fn picture(mesh: Mesh) -> Mesh {
    let (right, up) = screen_axes();
    let out = DVec3::ONE.normalize();
    deformed(mesh, |p| {
        let z = p.z + FACE_SLOPE.0 * p.x + FACE_SLOPE.1 * p.y;
        (right * p.x + up * p.y + out * z) * PIXEL
    })
}

fn raised(mesh: Mesh, z: f64) -> Mesh {
    deformed(mesh, |p| p + DVec3::Z * z)
}

fn turn(mesh: Mesh, angle: f64) -> Mesh {
    let q = glam::DQuat::from_rotation_z(angle);
    deformed(mesh, |p| q * p)
}

/// Extrude a silhouette back from its specified front face. Winding can
/// differ between the two halves of a reflected pair.
fn piece(points: &[Point], z: f64, tag: &str) -> Result<Mesh> {
    let area: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&(x, y), &(u, v))| x * v - y * u)
        .sum();
    let mut outline = points.to_vec();
    if area < 0. {
        outline.reverse();
    }
    let mesh = slab(&outline, DEPTH, tag)?;
    Ok(deformed(mesh, |p| {
        let back = DEPTH * 0.5 - p.z;
        DVec3::new(
            p.x + SIDE_SLOPE.0 * back,
            p.y + SIDE_SLOPE.1 * back,
            z - back,
        )
    }))
}

fn rect((x, y): Point, (w, h): Point, z: f64, tag: &str) -> Result<Mesh> {
    let (a, b) = (w / 2., h / 2.);
    piece(
        &[
            (x - a, y - b),
            (x + a, y - b),
            (x + a, y + b),
            (x - a, y + b),
        ],
        z,
        tag,
    )
}

fn disc((x, y): Point, r: f64, z: f64, tag: &str) -> Result<Mesh> {
    let points: Vec<_> = (0..SIDES)
        .map(|k| {
            let a = TAU * f64::from(k) / f64::from(SIDES);
            (x + r * a.cos(), y + r * a.sin())
        })
        .collect();
    piece(&points, z, tag)
}

fn stroke(from: Point, to: Point, width: f64, z: f64, tag: &str) -> Result<Mesh> {
    let (a, b) = (DVec2::from(from), DVec2::from(to));
    let side = (b - a).normalize().perp() * (width * 0.5);
    piece(
        &[a - side, b - side, b + side, a + side].map(Into::into),
        z,
        tag,
    )
}

/// One solid arrow keeps a recognizable head even when the shaft is short.
fn pointer_arrow(from: Point, to: Point, width: f64, head: f64, z: f64, tag: &str) -> Result<Mesh> {
    let (a, b) = (DVec2::from(from), DVec2::from(to));
    let dir = (b - a).normalize();
    let neck = b - dir * (head * 0.52).min((b - a).length() * 0.68);
    let shaft = dir.perp() * (width * 0.5);
    let wing = dir.perp() * (head * 0.5);
    piece(
        &[
            a - shaft,
            neck - shaft,
            neck - wing,
            b,
            neck + wing,
            neck + shaft,
            a + shaft,
        ]
        .map(Into::into),
        z,
        tag,
    )
}

/// The same asymmetric, clipped island for operations on a whole patch.
fn patch((x, y): Point, size: f64, z: f64, tag: &str) -> Result<Mesh> {
    piece(
        &[
            (-0.5, -0.36),
            (0.19, -0.5),
            (0.5, -0.12),
            (0.32, 0.5),
            (-0.39, 0.31),
        ]
        .map(|(u, v)| (x + u * size, y + v * size)),
        z,
        tag,
    )
}

pub(super) fn alignment(sample: Sample) -> Result<Option<Mesh>> {
    use Sample::*;
    Ok(Some(picture(match sample {
        UvAlignUp | UvAlignUpOptions => align(0., sample == UvAlignUpOptions)?,
        UvAlignDown | UvAlignDownOptions => align(PI, sample == UvAlignDownOptions)?,
        UvAlignLeft | UvAlignLeftOptions => align(FRAC_PI_2, sample == UvAlignLeftOptions)?,
        UvAlignRight | UvAlignRightOptions => align(-FRAC_PI_2, sample == UvAlignRightOptions)?,
        UvIslandAlign => islands(-1., false)?,
        UvIslandUCenter => islands(0., false)?,
        UvIslandUMax => islands(1., false)?,
        UvIslandVMin => islands(-1., true)?,
        UvIslandVCenter => islands(0., true)?,
        UvIslandVMax => islands(1., true)?,
        UvQuickAlign | UvQuickU | UvQuickV => quick(sample)?,
        UvStraighten => straighten()?,
        _ => return Ok(None),
    })))
}

/// Ctrl opens the options first (UIC-27). Give the stop an ellipsis
/// instead of hanging a second, tiny symbol off the arrow.
fn align(angle: f64, options: bool) -> Result<Mesh> {
    let mut parts = vec![pointer_arrow(
        (0., -6.5),
        (0., if options { 1.5 } else { 2.8 }),
        3.6,
        10.,
        0.,
        NEW,
    )?];
    if options {
        parts.push(rect((0., 5.), (13., 3.7), 0., SELECTED)?);
        for x in [-4., 0., 4.] {
            parts.push(disc((x, 5.), 1.08, 0.45, INK)?);
        }
    } else {
        parts.push(rect((0., 5.7), (13., 2.3), 0., SELECTED)?);
    }
    Ok(turn(merge(parts)?, angle))
}

/// Two unequal islands share a near edge, a centre or a far edge. Turning
/// the whole pair swaps U and V without swapping min and max.
fn islands(side: f64, vertical: bool) -> Result<Mesh> {
    let mut parts = vec![rect((side * 5.7, 0.), (2., 13.), FRONT, SELECTED)?];
    for (y, w) in [(3., 6.), (-3., 10.5)] {
        let x = side * (4.4 - w * 0.5);
        let half = w * 0.5;
        parts.push(piece(
            &[
                (x - half, y - 2.),
                (x + half - 1., y - 2.),
                (x + half, y - 1.),
                (x + half, y + 2.),
                (x - half + 1., y + 2.),
                (x - half, y + 1.),
            ],
            0.,
            NEW,
        )?);
    }
    let mesh = merge(parts)?;
    Ok(if vertical {
        turn(mesh, FRAC_PI_2)
    } else {
        mesh
    })
}

/// A bold selected edge on a tapered island. Auto can take either axis.
fn quick(sample: Sample) -> Result<Mesh> {
    let mut parts = vec![
        piece(&[(-5., -4.), (5., -4.), (2.2, 5.6), (-4., 2.5)], 0., NEW)?,
        rect((0., -4.6), (13., 2.4), FRONT, SELECTED)?,
    ];
    if sample == Sample::UvQuickAlign {
        parts.push(rect((-5.2, 1.), (2.4, 10.8), FRONT + 0.1, SELECTED)?);
    } else {
        for x in [-5., 5.] {
            parts.push(disc((x, -4.6), 1.7, FRONT + 0.1, SELECTED)?);
        }
    }
    let mesh = merge(parts)?;
    Ok(if sample == Sample::UvQuickV {
        turn(mesh, -FRAC_PI_2)
    } else {
        mesh
    })
}

fn straighten() -> Result<Mesh> {
    let mut parts = vec![
        piece(
            &[
                (-6.6, 2.),
                (-2., 6.),
                (2., 2.6),
                (5.3, 5.5),
                (6.6, 3.9),
                (2., -0.1),
                (-2., 3.2),
                (-5.3, 0.4),
            ],
            0.,
            SELECTED,
        )?,
        rect((0., -3.8), (11., 2.), 0., NEW)?,
    ];
    for x in [-5., 0., 5.] {
        parts.push(disc((x, -3.8), 1.6, 0.4, NEW)?);
    }
    merge(parts)
}

pub(super) fn reflection(sample: Sample) -> Result<Option<Mesh>> {
    use Sample::*;
    Ok(Some(picture(match sample {
        UvFlipU | UvFlipV | UvMirrorU | UvMirrorV => {
            let mirror = matches!(sample, UvMirrorU | UvMirrorV);
            let pair = reflected_pair(mirror)?;
            if matches!(sample, UvFlipV | UvMirrorV) {
                turn(pair, FRAC_PI_2)
            } else {
                pair
            }
        }
        UvSymOff | UvSymU | UvSymV | UvSymCenter | UvSymmetrize => symmetry(sample)?,
        _ => return Ok(None),
    })))
}

/// Flip exchanges sides in place. Mirror has a separate, fixed centre line.
fn reflected_pair(mirror: bool) -> Result<Mesh> {
    let mut parts = Vec::new();
    for (s, tag) in [(-1., CLAY), (1., NEW)] {
        let inner = if mirror { 1.8 } else { 0.8 };
        let top = if mirror { 5.8 } else { 1.7 };
        parts.push(piece(
            &[(inner * s, -5.8), (s * 6.6, -5.8), (inner * s, top)],
            0.,
            tag,
        )?);
    }
    if mirror {
        parts.push(rect((0., 0.), (1.8, 13.4), 0., SELECTED)?);
    } else {
        parts.push(piece(
            &[
                (-6.7, 4.3),
                (-3.6, 7.),
                (-3.6, 5.4),
                (3.6, 5.4),
                (3.6, 7.),
                (6.7, 4.3),
                (3.6, 1.6),
                (3.6, 3.2),
                (-3.6, 3.2),
                (-3.6, 1.6),
            ],
            0.,
            SELECTED,
        )?);
    }
    merge(parts)
}

/// Two wing-shaped islands for live symmetry. Only the one-shot copy
/// starts with a neutral half. Center closes the gap on the welded line.
fn symmetry(sample: Sample) -> Result<Mesh> {
    use Sample::*;
    let mut parts = Vec::new();
    let off = sample == UvSymOff;
    let copy = sample == UvSymmetrize;
    for s in [-1., 1.] {
        let tag = if off || (copy && s < 0.) { CLAY } else { NEW };
        let inner = if sample == UvSymCenter { 0. } else { 1.8 };
        parts.push(piece(
            &[
                (s * inner, 3.),
                (s * 6.5, 5.6),
                (s * 6.5, 0.7),
                (s * 4.9, -0.7),
                (s * 5.9, -4.8),
                (s * inner, -3.),
            ],
            0.,
            tag,
        )?);
    }
    if off {
        parts.push(stroke((-5.6, -6.), (5.6, 6.), 2.5, FRONT, INK)?);
    } else if copy {
        parts.push(pointer_arrow(
            (-4.6, 0.),
            (5.4, 0.),
            2.4,
            6.7,
            FRONT,
            SELECTED,
        )?);
    } else {
        parts.push(rect((0., 0.), (1.8, 13.6), FRONT, SELECTED)?);
        if sample == UvSymCenter {
            parts.push(disc((0., 0.), 2.95, FRONT + 0.5, SELECTED)?);
            parts.push(disc((0., 0.), 1.25, FRONT + 0.9, INK)?);
        }
    }
    let mesh = merge(parts)?;
    Ok(if sample == UvSymV {
        turn(mesh, FRAC_PI_2)
    } else {
        mesh
    })
}

pub(super) fn mapping(sample: Sample) -> Result<Option<Mesh>> {
    use Sample::*;
    Ok(Some(picture(match sample {
        UvProject => projection()?,
        UvProjectView => view_projection()?,
        UvUnwrap | UvUnwrapTool => unfolded(sample == UvUnwrapTool)?,
        UvPelt | UvUnwrapRelax => relaxed_net(sample == UvUnwrapRelax)?,
        UvRelax => merge(vec![wave(2.6, 1.55)?, wave(-2.6, 1.55)?])?,
        UvPeeler => peeler()?,
        UvRectangle => rectangle()?,
        UvAtlas => atlas()?,
        _ => return Ok(None),
    })))
}

/// A solid cube above its flattened footprint. Preserve the studio's
/// actual isometric view of the cube inside the camera-facing artwork.
fn projection() -> Result<Mesh> {
    let (r, u) = screen_axes();
    let cube = deformed(cube_at(DVec3::ZERO, 6., CLAY)?, |v| {
        DVec3::new(r.dot(v), u.dot(v) + 2., v.dot(DVec3::ONE.normalize()))
    });
    merge(vec![
        cube,
        piece(
            &[(-6.8, -3.5), (0., -6.8), (6.8, -3.5), (0., -0.2)],
            -4.,
            NEW,
        )?,
    ])
}

/// The view itself is the projector.
fn view_projection() -> Result<Mesh> {
    let lid = |s: f64, k: u32| {
        let x = 2. * f64::from(k) / f64::from(SIDES) - 1.;
        (x * 6.9, s * 4.9 * (1. - x * x))
    };
    let eye: Vec<_> = (0..SIDES)
        .map(|k| lid(-1., k))
        .chain((1..=SIDES).rev().map(|k| lid(1., k)))
        .collect();
    merge(vec![
        piece(&eye, 0., CLAY)?,
        disc((0., 0.), 4.1, 0.6, NEW)?,
        disc((0., 0.), 2.2, 1., INK)?,
        disc((-1.1, 1.3), 0.8, 1.4, CLAY)?,
    ])
}

/// One of the two continuous ribbons on Relax.
fn wave(y: f64, amplitude: f64) -> Result<Mesh> {
    let edge = |k: u32, s: f64| {
        let t = f64::from(k) / f64::from(SIDES);
        ((t - 0.5) * 13., y + (t * TAU).sin() * amplitude + s * 1.35)
    };
    let points: Vec<_> = (0..=SIDES)
        .map(|k| edge(k, -1.))
        .chain((0..=SIDES).rev().map(|k| edge(k, 1.)))
        .collect();
    piece(&points, 0., NEW)
}

/// The cube net is common to both ways into Unwrap.
fn unfolded(seam: bool) -> Result<Mesh> {
    let mut parts = Vec::new();
    for (u, v) in [(0., 1.), (-1., 0.), (0., 0.), (1., 0.), (2., 0.), (0., -1.)] {
        let tag = if seam && u == 0. { SELECTED } else { NEW };
        parts.push(rect(((u - 0.5) * 3.45, v * 4.), (3.06, 3.55), 0., tag)?);
    }
    merge(parts)
}

/// Unwrap & Relax (uv.pelt). Widen the flaps so the even grid reads at
/// 16 px. Cut Map adds just the seam over the grid's long vertical edge.
fn relaxed_net(seam: bool) -> Result<Mesh> {
    // Five columns fill the width. Centre the two long grid lines on
    // pixels so the crossing stays sharp even in the smallest render.
    const CELL: f64 = 2.7;
    const LINE: f64 = 0.75;
    let (x, y) = (-1.5, 0.5);
    let middle = (x + CELL / 2., y);
    let mut parts = vec![
        rect(middle, (5. * CELL, 2. * CELL), 0., NEW)?,
        rect(middle, (5. * CELL, LINE), 0.2, INK)?,
        rect((x, y), (LINE, 4. * CELL), 0.3, INK)?,
    ];
    for side in [-1., 1.] {
        parts.push(rect(
            (x, y + side * 1.5 * CELL),
            (2. * CELL, CELL),
            0.,
            NEW,
        )?);
        parts.push(rect((x, y + side * CELL), (2. * CELL, LINE), 0.2, INK)?);
    }
    for column in [-1., 1., 2.] {
        parts.push(rect((x + column * CELL, y), (LINE, 2. * CELL), 0.3, INK)?);
    }
    if seam {
        parts.push(seam_line((x, y), 0.4)?);
    }
    merge(parts)
}

/// A row of quads peeling away from a roll, the leading edge selected.
fn peeler() -> Result<Mesh> {
    let mut parts = vec![rect((2.95, -4.5), (7.1, 3.4), 0., NEW)?];
    for x in [-0.6, 3.] {
        parts.push(rect((x, -4.5), (0.8, 3.4), 0.4, INK)?);
    }
    let arc = |r: f64, k: u32| {
        let a = -FRAC_PI_2 - 1.5 * PI * f64::from(k) / f64::from(SIDES);
        (-0.6 + r * a.cos(), 0.1 + r * a.sin())
    };
    let roll: Vec<_> = (0..=SIDES)
        .map(|k| arc(6.3, k))
        .chain((0..=SIDES).rev().map(|k| arc(2.9, k)))
        .collect();
    parts.push(piece(&roll, 0.1, NEW)?);
    parts.push(rect((4., 1.5), (3.4, 3.2), 0.6, SELECTED)?);
    merge(parts)
}

fn rectangle() -> Result<Mesh> {
    let mut parts = vec![rect((0., 0.), (13.2, 8.8), 0., NEW)?];
    for x in [-2., 2.] {
        parts.push(rect((x, 0.), (0.9, 8.8), 0.3, INK)?);
    }
    parts.push(rect((0., 0.), (13.2, 1.), 0.4, INK)?);
    merge(parts)
}

/// Irregular charts fitted together, in contrast to the separate
/// right-angled pieces of Pack.
fn atlas() -> Result<Mesh> {
    merge(vec![
        piece(
            &[
                (-6.6, 2.2),
                (-2.4, 6.5),
                (1.6, 6.5),
                (-1.6, 0.9),
                (-6.6, -0.6),
            ],
            0.,
            NEW,
        )?,
        piece(&[(4., 6.4), (6.6, 3.6), (6.6, -1.8), (0.6, 0.6)], 0., NEW)?,
        piece(
            &[(-6.6, -2.7), (-1.2, -1.2), (1.3, -6.5), (-4.5, -6.5)],
            0.,
            NEW,
        )?,
        piece(
            &[(1.6, -1.9), (6.5, -4.), (5.6, -6.5), (3.8, -6.5)],
            0.,
            NEW,
        )?,
    ])
}

pub(super) fn seams(sample: Sample) -> Result<Option<Mesh>> {
    use Sample::*;
    Ok(Some(picture(match sample {
        UvSeamDialog | UvSeamAdd | UvSeamClear | UvSeamSelect | UvSeamMarker | UvDeleteMap => {
            seam_map(sample)?
        }
        UvBrush => brush()?,
        UvSplit => split()?,
        UvSew | UvMoveSew => sew(sample == UvMoveSew)?,
        _ => return Ok(None),
    })))
}

/// Three broad orange dashes on a dark line, shared by the Cut Map icons.
fn seam_line((x, y): Point, z: f64) -> Result<Mesh> {
    let mut parts = vec![rect((x, y), (2.6, 10.6), z, INK)?];
    for center in [y - 3.9, y, y + 3.9] {
        parts.push(rect((x, center), (2.4, 2.8), z + 0.5, SELECTED)?);
    }
    merge(parts)
}

/// A cut down a folded map, leaving the lower right free for the action.
fn seam_map(sample: Sample) -> Result<Mesh> {
    use Sample::*;
    let mut parts = vec![
        piece(
            &[(-6.6, -6.), (-2., -3.8), (-2., 6.7), (-6.6, 4.4)],
            0.,
            CLAY,
        )?,
        piece(
            &[(-2., -3.8), (2.4, -5.7), (2.4, 4.5), (-2., 6.7)],
            BEHIND,
            CLAY,
        )?,
        seam_line((-2., 1.4), 0.1)?,
    ];
    match sample {
        UvSeamDialog => parts.push(piece(
            &[(2.4, -5.7), (6.6, -3.6), (6.6, 6.7), (2.4, 4.5)],
            0.,
            CLAY,
        )?),
        UvSeamAdd => {
            parts.push(rect((3., -2.5), (7.8, 2.5), FRONT, NEW)?);
            parts.push(rect((3., -2.5), (2.5, 7.8), FRONT + 0.1, NEW)?);
        }
        UvSeamClear => parts.push(rect((3., -2.5), (7.8, 2.8), FRONT, NEW)?),
        UvSeamSelect => {
            let cursor = [
                (-0.9, 2.8),
                (6.8, -1.5),
                (4., -2.2),
                (6., -5.8),
                (3.8, -6.9),
                (1.8, -3.4),
                (-0.3, -5.6),
            ];
            parts.push(piece(&cursor, FRONT, INK)?);
            let inset = cursor.map(|(x, y)| (2.5 + 0.68 * (x - 2.5), -2. + 0.68 * (y + 2.)));
            parts.push(piece(&inset, FRONT + 0.5, SELECTED)?);
        }
        UvSeamMarker => {
            parts.push(piece(
                &[(-0.6, -5.6), (0., -1.7), (4.4, 4.5), (7., 2.5), (2.6, -3.7)],
                FRONT,
                INK,
            )?);
            parts.push(stroke((1., -3.1), (5.7, 3.5), 2., FRONT + 0.35, SELECTED)?);
        }
        UvDeleteMap => parts.push(cross((3., -2.6), 3., 2.4, FRONT)?),
        _ => unreachable!(),
    }
    merge(parts)
}

fn cross((x, y): Point, span: f64, width: f64, z: f64) -> Result<Mesh> {
    merge(vec![
        stroke((x - span, y - span), (x + span, y + span), width, z, INK)?,
        stroke(
            (x - span, y + span),
            (x + span, y - span),
            width,
            z + 0.1,
            INK,
        )?,
    ])
}

/// A broad brush with a ferrule and a tapered handle.
fn brush() -> Result<Mesh> {
    let handle = tube_with(
        &[DVec3::new(-0.7, 0.1, 0.), DVec3::new(5.4, 6.2, 0.)],
        |t| 1.65 - 0.65 * t,
        16,
        CLAY,
    )?;
    merge(vec![
        handle,
        piece(
            &[
                (-6.8, -6.2),
                (-5.6, -4.2),
                (-5.3, -1.2),
                (-3., 0.3),
                (0.6, -3.3),
                (-0.8, -5.3),
                (-3., -6.4),
            ],
            0.,
            NEW,
        )?,
        stroke((-1.9, -2.1), (0., -0.2), 5.5, FRONT, INK)?,
    ])
}

/// Separate the sides far enough to see the cut even with a light outline.
fn split() -> Result<Mesh> {
    merge(vec![
        piece(
            &[
                (-6.7, -5.7),
                (-3.3, -5.7),
                (-0.8, -0.5),
                (-3., 0.5),
                (-0.4, 5.7),
                (-2.6, 5.7),
                (-6.7, 1.6),
            ],
            0.,
            NEW,
        )?,
        piece(
            &[
                (6.7, 5.7),
                (3.3, 5.7),
                (0.8, 0.5),
                (3., -0.5),
                (0.4, -5.7),
                (2.6, -5.7),
                (6.7, -1.6),
            ],
            0.,
            NEW,
        )?,
    ])
}

fn sew(moving: bool) -> Result<Mesh> {
    let mut parts = Vec::new();
    for side in [-1., 1.] {
        let outline = [(1.2, -5.7), (6.6, -5.7), (6.6, 2.), (2.9, 5.7), (1.2, 5.7)];
        parts.push(piece(&outline.map(|(x, y)| (side * x, y)), 0., NEW)?);
    }
    if moving {
        // Keep a full arrow above the join, clear of the stitch.
        parts.push(pointer_arrow(
            (-6.6, 3.),
            (6.5, 3.),
            2.8,
            7.8,
            FRONT,
            SELECTED,
        )?);
        parts.push(rect((0., -3.2), (7.2, 2.5), FRONT, SELECTED)?);
    } else {
        for y in [-4., 0., 4.] {
            parts.push(rect((0., y), (6.4, 1.9), FRONT, SELECTED)?);
        }
    }
    merge(parts)
}

pub(super) fn editing(sample: Sample) -> Result<Option<Mesh>> {
    use Sample::*;
    Ok(Some(picture(match sample {
        UvSelectBorder => merge(vec![
            patch((0., 0.), 13.2, 0., SELECTED)?,
            patch((0., 0.), 8.4, 0.45, NEW)?,
        ])?,
        UvUnmapped => unmapped()?,
        UvErrors => warning()?,
        UvCopy => merge(vec![
            patch((-2., 2.), 9.5, BEHIND, CLAY)?,
            patch((1.8, -1.8), 9.5, 0., NEW)?,
        ])?,
        UvCut => scissors()?,
        UvPaste => clipboard()?,
        UvDelete => merge(vec![
            patch((0., 0.), 12., 0., SELECTED)?,
            cross((0., 0.), 4.6, 2.6, FRONT)?,
        ])?,
        UvSetValue => number_sign()?,
        UvRotate => rotate_corner()?,
        UvExport => export()?,
        _ => return Ok(None),
    })))
}

fn warning() -> Result<Mesh> {
    merge(vec![
        piece(&[(-6.9, -5.7), (6.9, -5.7), (0., 6.8)], 0., SELECTED)?,
        rect((0., 0.), (2., 4.7), 0.5, INK)?,
        disc((0., -4.), 1.04, 0.5, INK)?,
    ])
}

/// An untextured face with a question mark.
fn unmapped() -> Result<Mesh> {
    merge(vec![
        patch((0., 0.), 13.5, 0., CLAY)?,
        piece(
            &[
                (-3., 1.6),
                (-3., 3.),
                (-1.6, 4.2),
                (1.6, 4.2),
                (3., 2.9),
                (3., 0.9),
                (1., -0.8),
                (1., -1.7),
                (-1., -1.7),
                (-1., 0.1),
                (1., 1.8),
                (1., 2.4),
                (-1., 2.4),
                (-1., 1.6),
            ],
            0.5,
            INK,
        )?,
        disc((0., -3.6), 1.1, 0.5, INK)?,
    ])
}

fn scissors() -> Result<Mesh> {
    let mut parts = Vec::new();
    for s in [-1., 1.] {
        parts.push(piece(
            &[
                (-3.9 * s, -3.),
                (-2.4 * s, -3.9),
                (5.3 * s, 5.),
                (5.6 * s, 6.9),
                (3.5 * s, 6.),
            ],
            s * 0.1,
            CLAY,
        )?);
        parts.push(disc((s * 3.6, -3.5), 3., 0.5, CLAY)?);
        parts.push(disc((s * 3.6, -3.5), 1.45, 1., INK)?);
    }
    parts.push(disc((0., 0.), 1., 0.5, INK)?);
    merge(parts)
}

fn clipboard() -> Result<Mesh> {
    merge(vec![
        piece(
            &[
                (-5.5, -6.6),
                (5.5, -6.6),
                (5.5, 3.),
                (3.2, 5.4),
                (-3.2, 5.4),
                (-5.5, 3.),
            ],
            0.,
            CLAY,
        )?,
        rect((0., 5.2), (6.8, 2.8), FRONT, INK)?,
        patch((0., -1.3), 7.8, 0.6, NEW)?,
    ])
}

/// Numeric input, as distinct from picking a point in the view.
fn number_sign() -> Result<Mesh> {
    let mut parts = Vec::new();
    for offset in [-2.8, 2.8] {
        parts.push(stroke(
            (offset - 1.5, -6.6),
            (offset + 1.5, 6.6),
            2.5,
            0.,
            CLAY,
        )?);
        parts.push(rect((0., offset), (13., 2.4), FRONT, SELECTED)?);
    }
    merge(parts)
}

/// One selected corner and a quarter turn to the next one.
fn rotate_corner() -> Result<Mesh> {
    let path: Vec<_> = (0..=SIDES)
        .map(|k| {
            let a = FRAC_PI_2 * f64::from(k) / f64::from(SIDES);
            DVec3::new(-3.7 + 8. * a.cos(), -2.9 + 8. * a.sin(), 0.)
        })
        .collect();
    merge(vec![
        rect((-2.5, -2.5), (7.7, 7.7), 0., NEW)?,
        disc((-4.9, 0.), 1.6, 0.6, SELECTED)?,
        tube(&path, 1.25, 12, CLAY)?,
        piece(&[(1., -1.9), (7., -1.9), (4.2, -6.6)], FRONT, CLAY)?,
    ])
}

fn export() -> Result<Mesh> {
    merge(vec![
        piece(
            &[
                (-6., -6.6),
                (2.6, -6.6),
                (2.6, 3.5),
                (-0.5, 6.6),
                (-6., 6.6),
            ],
            0.,
            CLAY,
        )?,
        piece(&[(-0.5, 6.6), (-0.5, 3.5), (2.6, 3.5)], 0.4, INK)?,
        pointer_arrow((-4., -0.9), (6.9, -0.9), 3.2, 8.4, FRONT, NEW)?,
    ])
}

pub(super) fn layout(sample: Sample) -> Result<Option<Mesh>> {
    use Sample::*;
    Ok(Some(picture(match sample {
        UvSelectTile => tiles(true)?,
        UvTexelDensity => checker()?,
        UvTileLeft => nudge(PI)?,
        UvTileRight => nudge(0.)?,
        UvTileDown => nudge(-FRAC_PI_2)?,
        UvTileUp => nudge(FRAC_PI_2)?,
        UvToOrigin => origin()?,
        UvPack => pack()?,
        UvFit => fit()?,
        UvOrient => orient()?,
        _ => return channels::sample_mesh(sample),
    })))
}

/// The UDIM picker and the four nudges share a four-tile grid.
fn tiles(select: bool) -> Result<Mesh> {
    let mut parts = Vec::new();
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let picked = select && x > 0. && y > 0.;
            let tag = if picked { SELECTED } else { CLAY };
            // Give the selected tile more space than its neighbours.
            let (pitch, size) = if select && !picked {
                (2.7, 4.)
            } else {
                (3.5, 5.6)
            };
            parts.push(rect(
                (pitch * x, pitch * y),
                (size, size),
                if picked { 0. } else { BEHIND },
                tag,
            )?);
        }
    }
    merge(parts)
}

fn nudge(angle: f64) -> Result<Mesh> {
    let grid = deformed(tiles(false)?, |p| p * 0.67 - DVec3::X * 2.4);
    Ok(turn(
        merge(vec![
            grid,
            pointer_arrow((-4.4, 0.), (6.8, 0.), 3.3, 10.4, FRONT, NEW)?,
        ])?,
        angle,
    ))
}

fn checker() -> Result<Mesh> {
    let mut parts = Vec::new();
    for i in -1..=1 {
        for j in -1..=1 {
            let tag = if (i + j) % 2 == 0 { NEW } else { CLAY };
            parts.push(rect(
                (f64::from(i) * 4.2, f64::from(j) * 4.2),
                (4.2, 4.2),
                0.,
                tag,
            )?);
        }
    }
    // Turn the checker on its point, so the pattern fills the frame
    // without the outer checks running into the outline at each corner.
    Ok(turn(merge(parts)?, FRAC_PI_2 * 0.5))
}

fn origin() -> Result<Mesh> {
    merge(vec![
        piece(
            &[
                (-6.7, 5.),
                (-4.5, 5.),
                (-4.5, -4.5),
                (5., -4.5),
                (5., -6.7),
                (-6.7, -6.7),
            ],
            0.,
            SELECTED,
        )?,
        pointer_arrow((5.7, 5.7), (-3.2, -3.2), 3., 9.3, 0., NEW)?,
    ])
}

fn pack() -> Result<Mesh> {
    merge(vec![
        piece(
            &[
                (-6.5, 2.5),
                (-2.5, 6.5),
                (-2., 6.5),
                (-2., -1.7),
                (1.8, -1.7),
                (1.8, -6.5),
                (-6.5, -6.5),
            ],
            0.,
            NEW,
        )?,
        rect((3., 3.2), (6.8, 6.6), 0., NEW)?,
        rect((4.9, -4.1), (3.1, 4.8), 0., NEW)?,
    ])
}

/// Two opposing corners of the tile and an expand arrow.
fn fit() -> Result<Mesh> {
    let corner = piece(
        &[
            (-6.7, 0.3),
            (-4.6, 0.3),
            (-4.6, 4.6),
            (-0.3, 4.6),
            (-0.3, 6.7),
            (-6.7, 6.7),
        ],
        0.,
        CLAY,
    )?;
    let end = pointer_arrow((-0.2, -0.2), (4.85, 4.85), 2.5, 6.5, 0., NEW)?;
    merge(vec![
        turn(corner.clone(), PI),
        corner,
        raised(turn(end.clone(), PI), 0.05),
        end,
    ])
}

/// A tilted island settling squarely. Keep the turn distinct from
/// Rotate Polygons, whose arrow sweeps around a single corner.
fn orient() -> Result<Mesh> {
    let tilted = turn(rect((0., 0.), (9., 4.), 0., CLAY)?, 0.56);
    merge(vec![
        deformed(tilted, |p| p + DVec3::new(-1.75, 2.6, 0.)),
        rect((-1.7, -4.), (9.6, 4.2), 0., NEW)?,
        pointer_arrow((4.8, 4.2), (4.8, -3.1), 2., 5., FRONT, SELECTED)?,
    ])
}
