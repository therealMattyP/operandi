//! Curve Generator sampling (generator.rs, RP2-Q06, provisional): points
//! spaced evenly along every curve of a mesh, for an Instancer's Point
//! Source.
//!
//! Each curve element (a Line, Curve, B-Spline or Bezier polygon) is drawn
//! as finely as a frozen curve and walked by arc length: a point at its
//! start and then one every Spacing metres. An open curve's last point is
//! its end when the length is a whole number of Spacings; a closed curve
//! doesn't repeat its start.
//!
//! Instance ids come from (curve element, point number), so changing one
//! curve leaves the other curves' copies alone, and a smaller Spacing keeps
//! the first copies' ids.
//!
//! With Align to Curve each copy's X axis follows the curve and its Y axis
//! stays as close to the mesh's +Y as it can, so copies along a flat curve
//! stand upright; off, copies keep the mesh's own axes.
use super::point_set::PointSet;
use crate::Mesh;
use crate::curves::{self, CurveKind};
use glam::{DMat3, DMat4, DQuat, DVec3};
use std::sync::Arc;

// Absorb floating-point error at an exact multiple of the spacing.
const STEP_ROUNDING_EPSILON: f64 = 1e-9;

/// One curve element drawn as a polyline, with its running length.
pub(super) struct Path {
    pub(super) face: u32,
    /// The drawn points; a closed curve repeats its start at the end.
    pub(super) points: Vec<DVec3>,
    /// Length from the start to each point (`cumulative[0] == 0`).
    pub(super) cumulative: Vec<f64>,
    pub(super) closed: bool,
}

impl Path {
    /// The path through `points` (a closed one repeats its start at the
    /// end); `None` when it has no length.
    pub(super) fn through(face: u32, points: Vec<DVec3>, closed: bool) -> Option<Self> {
        if points.len() < 2 || points.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let mut cumulative = Vec::with_capacity(points.len());
        let mut total = 0.;
        cumulative.push(0.);
        for w in points.windows(2) {
            total += w[0].distance(w[1]);
            cumulative.push(total);
        }
        (total > 0.).then_some(Self {
            face,
            points,
            cumulative,
            closed,
        })
    }

    pub(super) fn length(&self) -> f64 {
        *self.cumulative.last().unwrap_or(&0.)
    }

    /// How many points this curve gets at `spacing`.
    fn count(&self, spacing: f64) -> u64 {
        let steps = self.length() / spacing;
        if !steps.is_finite() {
            return 0;
        }
        let cap = u64::MAX as f64 / 2.;
        if self.closed {
            // Every k with k·Spacing short of the full length, which is the
            // start again (a hair of slack for rounding).
            ((steps - STEP_ROUNDING_EPSILON).ceil().min(cap) as u64).max(1)
        } else {
            // A hair of slack so a length of exactly n Spacings ends on
            // the end.
            (steps + STEP_ROUNDING_EPSILON).floor().min(cap) as u64 + 1
        }
    }

    /// Position and direction at arc length `s`.
    fn at(&self, s: f64) -> (DVec3, DVec3) {
        let i = self
            .cumulative
            .partition_point(|c| *c <= s)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let span = self.cumulative[i] - self.cumulative[i - 1];
        let t = if span > 0. {
            ((s - self.cumulative[i - 1]) / span).clamp(0., 1.)
        } else {
            0.
        };
        (a.lerp(b, t), (b - a).normalize_or_zero())
    }
}

struct Paths(Vec<Path>);

fn paths(mesh: &Mesh) -> Paths {
    let mut out = Vec::new();
    for f in 0..mesh.faces.len() {
        let Some((kind, closed)) = crate::curve_convert::curve_of(mesh, f) else {
            continue;
        };
        let knots: Vec<DVec3> = mesh.faces[f]
            .vertices
            .iter()
            .map(|&v| mesh.vertices[v as usize])
            .collect();
        let steps = if kind == CurveKind::Line {
            1
        } else {
            curves::FREEZE_STEPS
        };
        let mut points = curves::sample(&knots, kind, closed, steps);
        if closed && let Some(&first) = points.first() {
            points.push(first);
        }
        out.extend(Path::through(f as u32, points, closed));
    }
    Paths(out)
}

fn cached(mesh: &crate::MeshSlot) -> Arc<Paths> {
    mesh.shared().derived(paths)
}

/// How many points the curves of `mesh` take at `spacing`.
pub fn curve_count(mesh: &crate::MeshSlot, spacing: f64) -> u64 {
    if spacing.is_nan() || spacing <= 0. {
        return 0;
    }
    cached(mesh)
        .0
        .iter()
        .fold(0u64, |n, p| n.saturating_add(p.count(spacing)))
}

/// Up to `limit` points along the curves of `mesh`, in the mesh's own
/// space (`world` left at identity).
pub fn curve_points(mesh: &crate::MeshSlot, spacing: f64, align: bool, limit: usize) -> PointSet {
    let mut set = PointSet {
        world: DMat4::IDENTITY,
        ..Default::default()
    };
    if spacing.is_nan() || spacing <= 0. {
        return set;
    }
    let paths = cached(mesh);
    'paths: for path in &paths.0 {
        for k in 0..path.count(spacing) {
            if set.len() >= limit {
                break 'paths;
            }
            let (point, direction) = path.at((k as f64 * spacing).min(path.length()));
            let frame = if align {
                frame_along(direction)
            } else {
                DQuat::IDENTITY
            };
            set.push(point_id(path.face, k), point, frame, DVec3::ONE);
            set.tangents.push(if direction == DVec3::ZERO {
                DVec3::X
            } else {
                direction
            });
        }
    }
    set
}

/// X along `direction`, Y as near the mesh's +Y as it can be (+Z when the
/// curve runs straight up or down).
fn frame_along(direction: DVec3) -> DQuat {
    if direction == DVec3::ZERO {
        return DQuat::IDENTITY;
    }
    let x = direction;
    let up = if x.dot(DVec3::Y).abs() > 0.999 {
        DVec3::Z
    } else {
        DVec3::Y
    };
    let y = (up - x * up.dot(x)).normalize();
    DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize()
}

/// Point `k` of curve element `face`'s instance id: below 2^53, the same
/// for any Spacing.
fn point_id(face: u32, k: u64) -> u64 {
    super::surface_generator::mix(0, face, k, 0xC0E5) >> 11
}
