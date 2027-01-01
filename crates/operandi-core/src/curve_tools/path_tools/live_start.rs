//! How Curve Extrude in a Mesh Stack holds its polygons on the path
//! (CURVE-EXTRUDE-SECTIONS, CES-40..47, measured 2026-12-31): all of them
//! together, as one stiff piece.
//!
//! - The middle of the box round all their points, or the place Pivot
//!   names, sits on the path.
//! - Angle turns them about the mesh's origin, round the box's thinnest
//!   direction. So polygons drawn away from the origin leave the path.
//! - They face along the path by the plane through all their points,
//!   whichever way the polygons themselves face.
//!
//! Ours: which direction counts when two are equally thin (the first), and
//! which way round a slanted plane goes when it lies along the path
//! (CES-46: its largest part positive).
use super::{SweepEffector, unit_or};
use crate::Mesh;
use glam::{DMat3, DQuat, DVec3, Vec3Swizzles};
use std::collections::BTreeSet;

/// Points this close to one plane, as a part of the box, are in it.
const FLAT: f64 = 1e-6;
/// A plane whose normal is this square to the path faces neither way.
const SQUARE: f64 = 1e-6;

/// Which place of the box sits on the path (CES-41).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SweepPivot {
    /// Left, middle or right (-1, 0, 1), and bottom, middle or top.
    Side(f64, f64),
    /// The mesh's own (0, 0, 0).
    Origin,
}
impl Default for SweepPivot {
    fn default() -> Self {
        Self::Side(0., 0.)
    }
}
/// The step's Pivot choices, in their saved order.
pub const SWEEP_PIVOTS: [(&str, SweepPivot); 10] = [
    ("Center", SweepPivot::Side(0., 0.)),
    ("Left Top", SweepPivot::Side(-1., 1.)),
    ("Center Top", SweepPivot::Side(0., 1.)),
    ("Right Top", SweepPivot::Side(1., 1.)),
    ("Left Center", SweepPivot::Side(-1., 0.)),
    ("Right Center", SweepPivot::Side(1., 0.)),
    ("Left Bottom", SweepPivot::Side(-1., -1.)),
    ("Center Bottom", SweepPivot::Side(0., -1.)),
    ("Right Bottom", SweepPivot::Side(1., -1.)),
    ("Origin", SweepPivot::Origin),
];

#[derive(Clone, Copy, Debug)]
pub(super) struct LiveStart {
    /// From the pivot to the box's middle.
    shift: DVec3,
    /// The place that sits on the path.
    pub(super) centre: DVec3,
    /// The turn by Angle, about the mesh's origin.
    pub(super) angle: DQuat,
    /// The plane's normal, pointing along the path's start.
    pub(super) facing: DVec3,
}

impl LiveStart {
    /// For `faces` of `mesh`, on a path that starts along `along`.
    pub(super) fn new(mesh: &Mesh, faces: &[u32], along: DVec3, sweep: &SweepEffector) -> Self {
        let used: BTreeSet<u32> = faces
            .iter()
            .flat_map(|&f| mesh.faces[f as usize].vertices.iter().copied())
            .collect();
        let points: Vec<DVec3> = used.iter().map(|&v| mesh.vertices[v as usize]).collect();
        let lo = points.iter().copied().fold(DVec3::INFINITY, DVec3::min);
        let hi = points.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
        let box_size = hi - lo;
        let normal = plane_normal(mesh, faces, &points, box_size.length());
        let centre = (lo + hi) / 2.;
        let axis = thinnest(box_size);
        // Left to right and bottom to top, seen along the thinnest direction.
        let (across, up) = (axis.zxy(), axis.yzx());
        let shift = match sweep.pivot {
            SweepPivot::Side(h, v) => (across * h + up * v) * box_size / -2.,
            SweepPivot::Origin => centre - axis * centre.dot(axis),
        };
        Self {
            shift,
            centre,
            angle: DQuat::from_axis_angle(axis, sweep.angle.to_radians()),
            facing: towards(normal, along),
        }
    }
    /// The point `q` moved by Pivot and turned by Angle.
    pub(super) fn turned(&self, q: DVec3) -> DVec3 {
        self.angle * (q + self.shift)
    }
}

fn thinnest(size: DVec3) -> DVec3 {
    if size.x <= size.y && size.x <= size.z {
        DVec3::X
    } else if size.y <= size.z {
        DVec3::Y
    } else {
        DVec3::Z
    }
}

/// The normal of the plane all `points` lie in; when they don't, of the
/// plane `n · p = 1` that fits them best, which depends on where the mesh's
/// origin is (CES-44).
fn plane_normal(mesh: &Mesh, faces: &[u32], points: &[DVec3], size: f64) -> DVec3 {
    let first = faces
        .iter()
        .map(|&f| mesh.normal(f as usize))
        .find(|n| *n != DVec3::ZERO)
        .unwrap_or(DVec3::Y);
    let flat = |p: &DVec3| (*p - points[0]).dot(first).abs() <= FLAT * size;
    if points.iter().all(flat) {
        return first;
    }
    let mut squares = DMat3::ZERO;
    let mut sum = DVec3::ZERO;
    for &p in points {
        squares += DMat3::from_cols(p * p.x, p * p.y, p * p.z);
        sum += p;
    }
    unit_or(squares.inverse() * sum, first)
}

/// `normal` or its opposite, whichever is nearer to `along` (CES-45, 46).
fn towards(normal: DVec3, along: DVec3) -> DVec3 {
    let dot = normal.dot(along);
    let forward = if dot.abs() > SQUARE {
        dot > 0.
    } else {
        let size = normal.abs();
        let largest = if size.x >= size.y && size.x >= size.z {
            normal.x
        } else if size.y >= size.z {
            normal.y
        } else {
            normal.z
        };
        largest > 0.
    };
    if forward { normal } else { -normal }
}
