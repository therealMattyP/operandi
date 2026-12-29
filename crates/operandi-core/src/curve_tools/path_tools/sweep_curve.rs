//! Curve Extrude on a selected curve (ESR-08): the curve is the swept
//! shape, one line of points per section, joined to the next by quads. The
//! curve itself is used up.
//!
//! - Curve Cage off sweeps the smooth curve. A B-Spline is cut into 18
//!   even pieces a span, as measured; the reference's cut of plain curves
//!   and Beziers isn't known, so they use Radial Sweep's
//!   (`curves::sweep_sample`) and their counts differ.
//! - Curve Cage on sweeps the straight lines between a B-Spline's control
//!   points, or a Bezier's anchors and handles. Lines and plain curves
//!   have no cage of their own and sweep the same either way.
//! - With d the direction along the shape and T the path's, Invert on
//!   faces the walls d × T, off T × d.
//! - Caps have every point of the section and face the way the walls do.
//!   The reference leaves an open curve's last point out and turns the
//!   caps against the walls; that is a deliberate difference.
use super::{Placement, SweepBuild};
use crate::curves::{self, CurveKind};
use crate::vertex_commands::append_face;
use crate::{Mesh, PolygonRepresentation, Result};
use glam::DVec3;

/// Pieces a B-Spline span is cut into (measured with 4 to 8 points).
const B_SPLINE_PIECES: usize = 18;

/// Whether Curve Cage changes how a curve of `kind` is swept.
pub fn has_cage(kind: CurveKind) -> bool {
    matches!(kind, CurveKind::BSpline | CurveKind::Bezier)
}

/// The line of points curve element `f` sweeps, and whether it closes;
/// `None` when `f` isn't a curve or has too few points to draw one.
fn swept_line(mesh: &Mesh, f: usize, cage: bool) -> Option<(Vec<DVec3>, bool)> {
    let Some(PolygonRepresentation::Polyline { closed, curve }) =
        mesh.attributes.representations.get(f)
    else {
        return None;
    };
    let (closed, curve) = (*closed, *curve);
    let points: Vec<DVec3> = mesh.faces[f]
        .vertices
        .iter()
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let drawable = if curve.is_line() {
        points.len() >= 2
    } else {
        curves::span_count(&points, curve, closed) > 0
    };
    if !drawable {
        return None;
    }
    let line = match curve {
        _ if cage && has_cage(curve) => points,
        CurveKind::BSpline => curves::sample(&points, curve, closed, B_SPLINE_PIECES),
        _ => curves::sweep_sample(&points, curve, closed),
    };
    Some((line, closed))
}

/// The curves among `selected` that make a shape to sweep.
pub(super) fn curves_to_sweep(mesh: &Mesh, selected: &[u32]) -> Vec<u32> {
    selected
        .iter()
        .copied()
        .filter(|&f| (f as usize) < mesh.faces.len())
        .filter(|&f| swept_line(mesh, f as usize, true).is_some())
        .collect()
}

/// Sweeps curve element `f` into `b`.
pub(super) fn sweep_curve(
    mesh: &Mesh,
    f: u32,
    placement: &Placement,
    b: &mut SweepBuild,
) -> Result<()> {
    let sweep = &placement.tool.sweep;
    let Some((line, closed)) = swept_line(mesh, f as usize, sweep.cage) else {
        return Ok(());
    };
    let sections = placement.path.len();
    // A closed path's last section is its first (EC-27).
    let made = if b.ring { sections - 1 } else { sections };
    let first = b.out.vertices.len();
    let end = first + made * line.len();
    if u32::try_from(end).is_err() {
        return Err("Too many points".into());
    }
    for k in 0..made {
        b.out
            .vertices
            .extend(line.iter().map(|&p| placement.place(k, p)));
    }
    let point = |k: usize, i: usize| (first + (k % made) * line.len() + i % line.len()) as u32;
    let first_new = b.out.faces.len();
    let template = Some(f as usize);
    let pieces = if closed { line.len() } else { line.len() - 1 };
    for k in 1..sections {
        for i in 0..pieces {
            let quad = vec![
                point(k - 1, i),
                point(k - 1, i + 1),
                point(k, i + 1),
                point(k, i),
            ];
            append_face(&mut b.out, quad, template);
        }
    }
    if !b.ring && has_area(&line) {
        // In the shape's own order the far cap carries on from the walls,
        // and the near one is turned round.
        if sweep.cap_start {
            let cap = (0..line.len()).rev().map(|i| point(0, i)).collect();
            append_face(&mut b.out, cap, template);
            b.end_caps.push((b.out.faces.len() - 1) as u32);
        }
        if sweep.cap_end {
            let cap = (0..line.len()).map(|i| point(sections - 1, i)).collect();
            append_face(&mut b.out, cap, template);
            b.end_caps.push((b.out.faces.len() - 1) as u32);
        }
    }
    if !sweep.invert {
        b.reversed.extend(first_new..b.out.faces.len());
    }
    b.removed.insert(f as usize);
    b.used_up
        .extend(mesh.faces[f as usize].vertices.iter().copied());
    Ok(())
}

/// Whether a cap over `line` would be a polygon: a straight line isn't one.
fn has_area(line: &[DVec3]) -> bool {
    let length: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let area =
        crate::geometry::polygon_maths::cross_sum_of(line.len(), |i| line[i] - line[0]).length();
    line.len() >= 3 && area > 1e-9 * length * length
}
