//! Cutting a box out of a triangle surface, for section cuts in renders.
//!
//! Nothing here edits a mesh: a render hands over its triangles, already
//! placed in the box's own space (the box is the cube from -1 to 1), and
//! gets back which triangles stay, which go and the pieces of those the
//! box's sides cross. It works on any triangles, closed surface or not:
//! each is cut by the box's six planes one after another, so it needs none
//! of what a solid Boolean asks for (`boolean.rs` refuses open meshes and
//! meshes that pass through themselves).
//!
//! It also gives the lines where the surface crosses each side's plane.
//! `section_fill.rs` turns those into the filled cut face.
//!
//! Neighbouring triangles have to agree on the points along the edge they
//! share, to the last bit, or the cut edge has cracks and the lines don't
//! join up. So a crossing is always worked out from the edge's ends in one
//! fixed order ([`crossing`]).
use glam::{DVec2, DVec3};

/// One side of the box: the plane where `axis` (0, 1, 2) equals `sign`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Side {
    pub axis: usize,
    pub positive: bool,
}

impl Side {
    pub const ALL: [Side; 6] = [
        Side::new(0, false),
        Side::new(0, true),
        Side::new(1, false),
        Side::new(1, true),
        Side::new(2, false),
        Side::new(2, true),
    ];

    const fn new(axis: usize, positive: bool) -> Self {
        Self { axis, positive }
    }

    fn sign(self) -> f64 {
        if self.positive { 1. } else { -1. }
    }

    /// How far `p` is on the box's side of the plane; 0 or less is outside
    /// the box.
    fn depth(self, p: DVec3) -> f64 {
        1. - self.sign() * p[self.axis]
    }

    /// The way a cut face on this side faces: into the box, where the
    /// cut-away part was.
    pub fn facing(self) -> DVec3 {
        -DVec3::AXES[self.axis] * self.sign()
    }

    /// `p` in this side's own 2D coordinates. Turning counter-clockwise in
    /// them is counter-clockwise seen from inside the box ([`Self::facing`]).
    pub fn flat(self, p: DVec3) -> DVec2 {
        let (u, v) = (p[(self.axis + 1) % 3], p[(self.axis + 2) % 3]);
        if self.positive {
            DVec2::new(v, u)
        } else {
            DVec2::new(u, v)
        }
    }

    /// The point of this side's plane at 2D coordinates `q`.
    pub fn place(self, q: DVec2) -> DVec3 {
        let (u, v) = if self.positive {
            (q.y, q.x)
        } else {
            (q.x, q.y)
        };
        let mut p = DVec3::ZERO;
        p[self.axis] = self.sign();
        p[(self.axis + 1) % 3] = u;
        p[(self.axis + 2) % 3] = v;
        p
    }
}

/// A corner of a cut triangle: where it is, and how much of each corner of
/// the triangle it comes from it takes (for UVs, normals and the like).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub point: DVec3,
    pub weights: DVec3,
}

/// A part of a cut triangle that stays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// The triangle it is a part of.
    pub triangle: usize,
    pub corners: [Corner; 3],
}

/// What a box leaves of a surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxCut {
    /// Triangles the box doesn't touch, in their old order.
    pub whole: Vec<usize>,
    /// What is left of the triangles it cuts, in their old order.
    pub pieces: Vec<Piece>,
    /// Whether the box takes anything away.
    pub touched: bool,
}

/// Triangles in the box's space.
#[derive(Clone, Copy, Debug)]
pub struct Surface<'a> {
    pub points: &'a [DVec3],
    /// Corner indices into `points`.
    pub triangles: &'a [[u32; 3]],
    /// The way into the box's space mirrors them, so their corners turn
    /// the other way round there.
    pub mirrored: bool,
}

impl Surface<'_> {
    fn corners(&self, triangle: [u32; 3]) -> [DVec3; 3] {
        triangle.map(|i| self.points[i as usize])
    }

    /// The side a triangle lies on with its solid in the box: that part of
    /// the surface goes with the solid. One whose solid only touches the
    /// box from outside stays.
    fn lid_of(&self, p: [DVec3; 3]) -> Option<Side> {
        let side = Side::ALL
            .into_iter()
            .find(|side| p.iter().all(|&q| side.depth(q) == 0.))?;
        let normal = (p[1] - p[0]).cross(p[2] - p[0]);
        let inward = normal.dot(side.facing()) > 0.;
        (inward == self.mirrored).then_some(side)
    }
}

/// Cuts the box out of `surface`. A triangle without a finite place stays
/// as it is.
pub fn cut_box(surface: Surface) -> BoxCut {
    let mut out = BoxCut::default();
    for (n, &t) in surface.triangles.iter().enumerate() {
        let p = surface.corners(t);
        match cut_triangle(p, surface.lid_of(p)) {
            None => out.whole.push(n),
            Some(kept) => {
                out.touched = true;
                let pieces = kept.into_iter().map(|corners| Piece {
                    triangle: n,
                    corners,
                });
                out.pieces.extend(pieces);
            }
        }
    }
    out
}

/// What is left of one triangle; `None` when the box doesn't touch it. It
/// counts as inside the side `lid` it lies on.
fn cut_triangle(p: [DVec3; 3], lid: Option<Side>) -> Option<Vec<[Corner; 3]>> {
    let sides = || Side::ALL.into_iter().filter(|&side| Some(side) != lid);
    let misses = |side: Side| p.iter().all(|&q| side.depth(q) <= 0.);
    if p.iter().any(|q| !q.is_finite()) || sides().any(misses) {
        return None;
    }
    let mut kept = Vec::new();
    // The part still inside every plane so far; what each plane puts
    // outside is kept, and what is left at the end was in the box.
    let mut inside: Vec<Corner> = (0..3)
        .map(|k| Corner {
            point: p[k],
            weights: DVec3::AXES[k],
        })
        .collect();
    for side in sides() {
        let (within, outside) = split(&inside, side);
        push_fan(&outside, &mut kept);
        inside = within;
        if inside.len() < 3 {
            // It passes by a corner of the box: nothing goes after all.
            return None;
        }
    }
    Some(kept)
}

/// A convex polygon split by a side's plane: the part on the box's side,
/// then the rest.
fn split(polygon: &[Corner], side: Side) -> (Vec<Corner>, Vec<Corner>) {
    let (mut within, mut outside) = (Vec::new(), Vec::new());
    for (k, &a) in polygon.iter().enumerate() {
        let b = polygon[(k + 1) % polygon.len()];
        let (da, db) = (side.depth(a.point), side.depth(b.point));
        if da > 0. {
            within.push(a);
        } else {
            outside.push(a);
        }
        if (da > 0.) != (db > 0.) {
            let (point, t) = crossing(a.point, b.point, side);
            let c = Corner {
                point,
                weights: a.weights.lerp(b.weights, t),
            };
            within.push(c);
            outside.push(c);
        }
    }
    (within, outside)
}

/// Where the edge from `a` to `b` crosses a side's plane, and how far along
/// it that is. The same point to the last bit whichever end comes first.
fn crossing(a: DVec3, b: DVec3, side: Side) -> (DVec3, f64) {
    let swap = a.to_array().map(f64::to_bits) > b.to_array().map(f64::to_bits);
    let (p, q) = if swap { (b, a) } else { (a, b) };
    let (dp, dq) = (side.depth(p), side.depth(q));
    // An end on the plane is the crossing itself.
    if dp == 0. || dq == 0. {
        let at_b = side.depth(b) == 0.;
        return if at_b { (b, 1.) } else { (a, 0.) };
    }
    let t = dp / (dp - dq);
    let mut point = p + (q - p) * t;
    point[side.axis] = side.sign();
    (point, if swap { 1. - t } else { t })
}

/// The triangles of a convex polygon, leaving out those without area.
fn push_fan(polygon: &[Corner], out: &mut Vec<[Corner; 3]>) {
    for k in 1..polygon.len().saturating_sub(1) {
        let t = [polygon[0], polygon[k], polygon[k + 1]];
        let [a, b, c] = t.map(|c| c.point);
        if (b - a).cross(c - a) != DVec3::ZERO {
            out.push(t);
        }
    }
}

/// The lines where the surface crosses `side`'s plane, in the side's 2D
/// coordinates, over the whole plane and not only the box's side: the
/// outline of a solid closes only when it is all there. The solid is on the
/// left of each line for a surface facing out.
///
/// Where the solid ends exactly at the plane there is nothing to close: its
/// outline is taken again the other way, round its own polygons there.
pub fn section(surface: Surface, side: Side) -> Vec<[DVec2; 2]> {
    let mut out = Vec::new();
    for &t in surface.triangles {
        let mut p = surface.corners(t);
        if p.iter().any(|q| !q.is_finite()) {
            continue;
        }
        if surface.lid_of(p) == Some(side) {
            let [a, b, c] = p.map(|q| side.flat(q));
            let lines = [[a, b], [b, c], [c, a]];
            out.extend(lines.map(|[a, b]| if surface.mirrored { [b, a] } else { [a, b] }));
            continue;
        }
        if surface.mirrored {
            p.swap(1, 2);
        }
        let within = p.map(|q| side.depth(q) > 0.);
        let (mut enters, mut leaves) = (None, None);
        for k in 0..3 {
            let j = (k + 1) % 3;
            if within[k] == within[j] {
                continue;
            }
            let at = side.flat(crossing(p[k], p[j], side).0);
            if within[j] {
                enters = Some(at);
            } else {
                leaves = Some(at);
            }
        }
        if let (Some(enters), Some(leaves)) = (enters, leaves)
            && enters != leaves
        {
            out.push([leaves, enters]);
        }
    }
    out
}
