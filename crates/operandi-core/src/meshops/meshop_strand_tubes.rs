//! Strand Tubes as a Mesh Stack op (`strand.tubes`, Operandi's own id):
//! a thin tube round each polyline, so strands (Grow Strands, simulated
//! hair, cables, grass) show with their thickness in the viewport, which
//! draws polylines one pixel wide (renders draw strands with widths as
//! hair curves themselves, strand_export.rs in operandi-cycles).
//!
//! Each tube has Sides sides. Its thickness at each point is the point's
//! value in the "widths" weight map (Grow Strands writes it, root to tip)
//! times Width Scale; points without one use Width. The ring round each
//! point is carried along the strand without turning about it (parallel
//! transport), so a curl doesn't twist the tube flat. The tube's polygons
//! take the polyline's material and part, are smooth, and get UVs in UV
//! Map: U round the tube, V from 0 at the strand's first point to 1 at its
//! last, so a gradient can colour hair from root to tip. A smooth curve's
//! tube follows the curve as it draws, and a closed line's tube closes on
//! itself without a gap or a twist. With Keep Strands off the polylines (and points only they use) go.
//!
//! Simulated strands use the same tubes (`tubes` below) after their
//! simulation (physics_cloth.rs, Show As Tubes).
//!
//! Our own design. Names and defaults are provisional (PHYS-Q15).
use crate::curves::{CurveKind, sample};
use crate::mesh_stack_builtin::{check, count, distance};
use crate::meshop_curve_common::drop_faces;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::meshops::meshop_strand_grow::WIDTHS_MAP;
use crate::outward::{between, square_to};
use crate::{Mesh, PolygonRepresentation, Result};
use glam::{DQuat, DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

pub const ID: &str = "strand.tubes";
/// The UV map the tubes' UVs go in by default.
pub const UV_MAP: &str = "Strand UV";
/// The fewest and most sides a tube has.
const FEWEST_SIDES: u32 = 3;
const MOST_SIDES: u32 = 32;
/// Points per span of a smooth curve, in tubes and in renders. Fixed
/// rather than by how far it turns, so a curve keeps its points while it
/// moves.
pub const SPAN_POINTS: usize = 6;
/// Shorter than this a span has no direction.
const TINY: f64 = 1.0e-12;

/// How the tubes look.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StrandTubesOp {
    pub sides: u32,
    /// Thickness where a point has no width, metres.
    pub width: f64,
    /// Scales every thickness.
    pub width_scale: f64,
    /// The UV map the tubes' UVs go in (empty: none).
    pub uv_map: String,
    /// Keep the polylines as well as the tubes.
    pub keep_strands: bool,
}

impl Default for StrandTubesOp {
    /// Provisional: thin four-sided tubes, a millimetre thick.
    fn default() -> Self {
        Self {
            sides: 4,
            width: 0.001,
            width_scale: 1.0,
            uv_map: UV_MAP.into(),
            keep_strands: false,
        }
    }
}

impl TypedOp for StrandTubesOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        if !(self.width.is_finite() && self.width_scale.is_finite()) {
            return Err("Width and Width Scale must be numbers".into());
        }
        Ok(tubes(ctx.input, self))
    }
}

/// `mesh` with a tube round each of its polylines (and, unless `look`
/// keeps them, without the polylines).
pub fn tubes(mesh: &Mesh, look: &StrandTubesOp) -> Mesh {
    let lines: BTreeSet<usize> = (0..mesh.faces.len())
        .filter(|&f| mesh.is_polyline(f) && mesh.faces[f].vertices.len() >= 2)
        .collect();
    if lines.is_empty() {
        return mesh.clone();
    }
    let mut out = if look.keep_strands {
        mesh.clone()
    } else {
        drop_faces(mesh, &lines).unwrap_or_else(|_| mesh.clone())
    };
    let uv_map = look.uv_map.trim();
    if !uv_map.is_empty() && !out.uv_maps.contains_key(uv_map) {
        let rows = out.faces.iter().map(|f| vec![None; f.vertices.len()]);
        out.uv_maps.insert(uv_map.into(), rows.collect());
    }
    let widths = mesh.attributes.typed_maps.get(WIDTHS_MAP);
    let sides = look.sides.clamp(FEWEST_SIDES, MOST_SIDES);
    for &f in &lines {
        let width = |v: u32| {
            let w = widths
                .and_then(|m| m.points.get(&v))
                .and_then(|w| w.first());
            w.copied().unwrap_or(look.width)
        };
        // A curve with too few points to draw has no tube.
        if let Some(mut line) = drawn_strand(mesh, f, width) {
            for r in &mut line.radii {
                *r *= look.width_scale.max(0.0);
            }
            add_tube(&mut out, &line, (sides, uv_map), &mesh.faces[f]);
        }
    }
    out
}

/// A strand as it draws: its points and the radius at each. A closed one
/// doesn't repeat its first point.
pub struct DrawnStrand {
    pub points: Vec<DVec3>,
    pub radii: Vec<f64>,
    pub closed: bool,
    /// Which way is outward at each point of a coil (`outward.rs`); empty
    /// for any other strand.
    pub outward: Vec<DVec3>,
}

/// Polyline `face` of `mesh` as it draws, `width` giving each point's
/// thickness: a smooth curve is sampled, its thickness along the same
/// spans. `None` for a polygon or when fewer than two points draw.
pub fn drawn_strand(mesh: &Mesh, face: usize, width: impl Fn(u32) -> f64) -> Option<DrawnStrand> {
    let Some(&PolygonRepresentation::Polyline { closed, curve }) =
        mesh.attributes.representations.get(face)
    else {
        return None;
    };
    let ids = &mesh.faces.get(face)?.vertices;
    if ids.len() < 2 {
        return None;
    }
    let mut points: Vec<DVec3> = ids.iter().map(|&v| mesh.vertices[v as usize]).collect();
    let mut radii: Vec<f64> = ids.iter().map(|&v| 0.5 * width(v).max(0.0)).collect();
    let mut outward = crate::outward::read(mesh, face);
    if !curve.is_line() {
        outward = sampled_ways(&outward, curve, points.len());
        points = sample(&points, curve, closed, SPAN_POINTS);
        let along: Vec<DVec3> = radii.iter().map(|r| DVec3::X * *r).collect();
        // A smooth curve through the radii may swing below nothing.
        radii = (sample(&along, curve, closed, SPAN_POINTS).iter())
            .map(|r| r.x.max(0.0))
            .collect();
    }
    (points.len() >= 2).then_some(DrawnStrand {
        points,
        radii,
        closed,
        outward,
    })
}

/// `ways` at every place [`sample`] gives of a `curve` of `count` points.
/// Only the plain smooth curve that a coil is: any other has none.
fn sampled_ways(ways: &[DVec3], curve: CurveKind, count: usize) -> Vec<DVec3> {
    let plain = CurveKind::Curve {
        start_control: false,
        end_control: false,
    };
    if ways.len() != count || curve != plain {
        return Vec::new();
    }
    let span = |pair: &[DVec3]| {
        let (a, b) = (pair[0], pair[1]);
        (0..SPAN_POINTS).map(move |k| between(a, b, k as f64 / SPAN_POINTS as f64))
    };
    ways.windows(2)
        .flat_map(span)
        .chain(ways.last().copied())
        .collect()
}

/// Each point's ring direction (square to the strand), carried along it
/// without turning. Round a closed strand the carried direction comes back
/// turned; that turn is spread over the points, so the last ring meets the
/// first. Round a coil the direction is outward instead, all the way.
fn frames(points: &[DVec3], outward: &[DVec3], closed: bool) -> Vec<(DVec3, DVec3)> {
    let n = points.len();
    let tangent = |i: usize| {
        let (a, b) = if closed {
            (points[(i + n - 1) % n], points[(i + 1) % n])
        } else {
            (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)])
        };
        (b - a).normalize_or_zero()
    };
    let carry = |(t, side): (DVec3, DVec3), next: DVec3| {
        if next.length_squared() <= TINY {
            return (t, side);
        }
        let side = DQuat::from_rotation_arc(t, next) * side;
        let side = (side - next * next.dot(side)).normalize_or(next.any_orthonormal_vector());
        (next, side)
    };
    let mut t = tangent(0);
    if t.length_squared() < TINY {
        t = DVec3::Y;
    }
    let out = |i: usize, t: DVec3| outward.get(i).and_then(|&way| square_to(way, t));
    let start = (t, out(0, t).unwrap_or(t.any_orthonormal_vector()));
    let mut at = start;
    let mut carried = Vec::with_capacity(n);
    for i in 0..n {
        at = carry(at, tangent(i));
        at.1 = out(i, at.0).unwrap_or(at.1);
        carried.push(at);
    }
    let turn = if closed {
        let (t, side) = carry(at, start.0);
        side.cross(start.1).dot(t).atan2(side.dot(start.1))
    } else {
        0.0
    };
    let turned = |(i, (t, side)): (usize, (DVec3, DVec3))| {
        let side = DQuat::from_axis_angle(t, turn * i as f64 / n as f64) * side;
        (side, t.cross(side))
    };
    carried.into_iter().enumerate().map(turned).collect()
}

/// Adds one tube round `line` to `out`, its polygons copying `template`'s
/// material and part.
fn add_tube(
    out: &mut Mesh,
    line: &DrawnStrand,
    (sides, uv_map): (u32, &str),
    template: &crate::Face,
) {
    let first = out.vertices.len() as u32;
    let rings = line.points.len() as u32;
    // Two points can't go round: such a line goes there and back.
    let closed = line.closed && rings > 2;
    let frames = frames(&line.points, &line.outward, closed);
    for ((p, radius), (side, other)) in line.points.iter().zip(&line.radii).zip(&frames) {
        for k in 0..sides {
            let angle = std::f64::consts::TAU * f64::from(k) / f64::from(sides);
            let ring = *side * angle.cos() + *other * angle.sin();
            out.vertices.push(*p + ring * *radius);
        }
    }
    let spans = if closed { rings } else { rings - 1 };
    for i in 0..spans {
        let next = (i + 1) % rings;
        for k in 0..sides {
            let k1 = (k + 1) % sides;
            let at = |i: u32, k: u32| first + i * sides + k;
            let ids = vec![at(i, k), at(i, k1), at(next, k1), at(next, k)];
            crate::vertex_commands::append_face(out, ids, None);
            let f = out.faces.len() - 1;
            let face = &mut out.faces[f];
            (face.material, face.part, face.smooth) = (template.material, template.part, true);
            if let Some(rows) = out.uv_maps.get_mut(uv_map) {
                let (u0, u1) = (f64::from(k), f64::from(k + 1));
                let (v0, v1) = (f64::from(i), f64::from(i + 1));
                let (s, last) = (f64::from(sides), f64::from(spans));
                rows[f] = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
                    .map(|(u, v)| Some(DVec2::new(u / s, v / last)))
                    .to_vec();
            }
        }
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(Typed::<StrandTubesOp>::new(
        ID,
        "Strand Tubes",
        "Curves",
        false,
        vec![
            count("sides", "Sides", FEWEST_SIDES, MOST_SIDES),
            distance("width", "Width"),
            Field::new("widthScale", "Width Scale", FieldKind::Percent),
            Field::new("uvMap", "UV Map", FieldKind::Text),
            check("keepStrands", "Keep Strands"),
        ],
    ))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_stay_square_to_a_bending_strand() {
        let points: Vec<DVec3> = (0..20)
            .map(|i| {
                let a = f64::from(i) * 0.3;
                DVec3::new(a.cos(), f64::from(i) * 0.1, a.sin())
            })
            .collect();
        for (i, (side, other)) in frames(&points, &[], false).iter().enumerate() {
            assert!((side.length() - 1.0).abs() < 1e-9 && (other.length() - 1.0).abs() < 1e-9);
            assert!(side.dot(*other).abs() < 1e-9, "point {i}");
        }
    }

    #[test]
    fn a_closed_strands_rings_meet_without_a_twist() {
        // A loop that doesn't lie flat, so the carried frame comes back
        // turned.
        let points: Vec<DVec3> = (0..40)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 40.0;
                DVec3::new(
                    a.cos(),
                    0.6 * (2.0 * a).sin(),
                    a.sin() + 0.4 * (3.0 * a).cos(),
                )
            })
            .collect();
        let frames = frames(&points, &[], true);
        for (i, (side, _)) in frames.iter().enumerate() {
            let next = frames[(i + 1) % frames.len()].0;
            let turned = side.angle_between(next).to_degrees();
            assert!(turned < 40.0, "ring {i} to the next turns {turned:.0}°");
        }
    }
}
