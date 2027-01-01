//! Walking over a mesh's surface as if it were unrolled flat: a line out of
//! the seam to a given distance, and a line between two places. Both cross
//! soft edges and stop at the ones a strip must not cross ("kept" lines).
use crate::fxhash::FxHashMap;
use crate::geometry::polygon_maths::newell;
use crate::topology::edge_key;
use crate::topology_cache::{PointFaces, SideMates};
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

/// An edge sharper than this is a visible corner of the shape: the strip
/// has a corner on it instead of rounding it off.
const SHARP_DEGREES: f64 = 30.;
/// Lines leave a polygon through a side, never exactly through a point:
/// a crossing is kept this share of the side away from its ends.
const OFF_POINT: f64 = 1e-6;
/// How far outside a side's ends a crossing may round to.
const SIDE_SLACK: f64 = 1e-7;
/// Two UV values nearer than this are the same (no UV seam between them).
const SAME_UV: f64 = 1e-9;
/// A point this share of the search's reach off the surface is on it.
const ON_SURFACE: f64 = 1e-9;
/// Polygons one line may cross before it counts as lost.
const MAX_CROSSED: usize = 4000;

/// A side of a polygon: from its corner `1` to the next.
pub(super) type Side = (usize, usize);

/// A polygon laid flat.
pub(super) struct Flat {
    origin: DVec3,
    u: DVec3,
    v: DVec3,
    pub(super) normal: DVec3,
    pub(super) corners: Vec<DVec2>,
}

impl Flat {
    fn new(points: &[DVec3]) -> Option<Self> {
        let normal = newell(points).try_normalize()?;
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        let origin = points[0];
        let corners = points
            .iter()
            .map(|&p| DVec2::new((p - origin).dot(u), (p - origin).dot(v)))
            .collect();
        Some(Self {
            origin,
            u,
            v,
            normal,
            corners,
        })
    }
    pub(super) fn flat(&self, p: DVec3) -> DVec2 {
        DVec2::new((p - self.origin).dot(self.u), (p - self.origin).dot(self.v))
    }
    /// Whether a point laid flat with it is inside the polygon.
    fn has(&self, q: DVec2) -> bool {
        let n = self.corners.len();
        let mut inside = false;
        for i in 0..n {
            let (a, b) = (self.corners[i], self.corners[(i + 1) % n]);
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
        }
        inside
    }
    fn direction(&self, d: DVec3) -> DVec2 {
        DVec2::new(d.dot(self.u), d.dot(self.v))
    }
}

/// A place on the surface: in polygon `face`, on its side `side` when it
/// sits on one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub(super) pos: DVec3,
    pub(super) face: usize,
}

/// Where a line leaves a polygon.
#[derive(Clone, Copy, Debug)]
pub(super) struct Crossing {
    /// The side it leaves by, and the share of the way along it.
    pub(super) side: Side,
    pub(super) share: f64,
    pub(super) pos: DVec3,
}

/// Why a line out of the seam ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// It went the whole way.
    Reached,
    /// A line the strip may not cross is in the way.
    Kept,
    /// The surface could not be followed (a folded or empty polygon).
    Lost,
}

pub(super) struct Surface<'m> {
    pub(super) mesh: &'m Mesh,
    pub(super) seam: HashSet<(u32, u32)>,
    mates: Rc<SideMates>,
    pub(super) around: Rc<PointFaces>,
    flats: RefCell<FxHashMap<usize, Option<Rc<Flat>>>>,
    kept: RefCell<FxHashMap<Side, bool>>,
    sharp: f64,
}

impl<'m> Surface<'m> {
    pub(super) fn new(mesh: &'m Mesh, seam: HashSet<(u32, u32)>) -> Self {
        Self {
            mesh,
            seam,
            mates: mesh.side_mates(),
            around: mesh.point_faces(),
            flats: RefCell::default(),
            kept: RefCell::default(),
            sharp: SHARP_DEGREES.to_radians().cos(),
        }
    }

    pub(super) fn point(&self, v: u32) -> DVec3 {
        self.mesh.vertices[v as usize]
    }
    pub(super) fn len(&self, face: usize) -> usize {
        self.mesh.faces[face].vertices.len()
    }
    pub(super) fn ends(&self, (f, i): Side) -> (u32, u32) {
        let v = &self.mesh.faces[f].vertices;
        (v[i], v[(i + 1) % v.len()])
    }
    pub(super) fn key(&self, side: Side) -> (u32, u32) {
        let (a, b) = self.ends(side);
        edge_key(a, b)
    }
    /// The side of the neighbour across `side`.
    pub(super) fn mate(&self, (f, i): Side) -> Option<Side> {
        self.mates.of(f, i)
    }
    pub(super) fn is_seam(&self, side: Side) -> bool {
        self.seam.contains(&self.key(side))
    }
    /// The polygon laid flat; `None` when it has no area.
    pub(super) fn flat(&self, face: usize) -> Option<Rc<Flat>> {
        if let Some(flat) = self.flats.borrow().get(&face) {
            return flat.clone();
        }
        let v = &self.mesh.faces[face].vertices;
        let points: Vec<DVec3> = v.iter().map(|&i| self.point(i)).collect();
        let flat = Flat::new(&points).map(Rc::new);
        self.flats.borrow_mut().insert(face, flat.clone());
        flat
    }
    pub(super) fn normal(&self, face: usize) -> DVec3 {
        self.flat(face).map_or(DVec3::ZERO, |f| f.normal)
    }

    /// Whether the strip may not cross this side: the seam, an open border,
    /// a sharp or hard edge, a UV seam, or where the material, part or kind
    /// of polygon changes.
    pub(super) fn is_kept(&self, side: Side) -> bool {
        if let Some(&kept) = self.kept.borrow().get(&side) {
            return kept;
        }
        let kept = self.work_out_kept(side);
        self.kept.borrow_mut().insert(side, kept);
        kept
    }

    fn work_out_kept(&self, side: Side) -> bool {
        let Some(mate) = self.mate(side) else {
            return true;
        };
        let key = self.key(side);
        let (f, g) = (side.0, mate.0);
        let hard = crate::hard_edge_map::hard_edges(self.mesh);
        if self.seam.contains(&key) || hard.is_some_and(|h| h.contains(&key)) {
            return true;
        }
        // A polygon with no area has no direction to compare.
        let (n, m) = (self.normal(f), self.normal(g));
        if n != DVec3::ZERO && m != DVec3::ZERO && n.dot(m) < self.sharp {
            return true;
        }
        let (a, b) = (&self.mesh.faces[f], &self.mesh.faces[g]);
        let attributes = &self.mesh.attributes;
        (a.material, a.material_label, a.part, a.smooth)
            != (b.material, b.material_label, b.part, b.smooth)
            || attributes.representations.get(f) != attributes.representations.get(g)
            || attributes.smoothing_labels.get(f) != attributes.smoothing_labels.get(g)
            || self.uv_seam(side, mate)
    }

    /// Whether any UV map has different values on the two sides of an edge.
    fn uv_seam(&self, (f, i): Side, (g, j): Side) -> bool {
        let (fi, gj) = ((i + 1) % self.len(f), (j + 1) % self.len(g));
        let differ = |a: Option<DVec2>, b: Option<DVec2>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs().max_element() > SAME_UV,
            (a, b) => a.is_some() != b.is_some(),
        };
        let at = |rows: &Vec<Vec<Option<DVec2>>>, f: usize, c: usize| {
            rows.get(f).and_then(|r| r.get(c).copied().flatten())
        };
        self.mesh.uv_maps.values().any(|rows| {
            differ(at(rows, f, i), at(rows, g, gj)) || differ(at(rows, f, fi), at(rows, g, j))
        })
    }

    /// The way out of polygon `face` from `p` along `d`: the first side met
    /// other than the ones in `skip`, and how far off it is.
    fn way_out(&self, face: usize, p: DVec3, d: DVec3, skip: &[usize]) -> Option<(f64, Crossing)> {
        let flat = self.flat(face)?;
        let (q, d) = (flat.flat(p), flat.direction(d));
        let n = flat.corners.len();
        let mut best: Option<(f64, usize, f64)> = None;
        for i in (0..n).filter(|i| !skip.contains(i)) {
            let (a, b) = (flat.corners[i], flat.corners[(i + 1) % n]);
            let side = b - a;
            // Only through sides the line faces from inside.
            let facing = d.perp_dot(side);
            if facing <= SIDE_SLACK * side.length() * d.length() {
                continue;
            }
            let away = (a - q).perp_dot(side) / facing;
            let share = (a - q).perp_dot(d) / facing;
            let inside = (-SIDE_SLACK..=1. + SIDE_SLACK).contains(&share);
            let ahead = away > -SIDE_SLACK * side.length();
            if inside && ahead && best.is_none_or(|b| away < b.0) {
                best = Some((away.max(0.), i, share));
            }
        }
        let (away, i, share) = best?;
        let share = share.clamp(OFF_POINT, 1. - OFF_POINT);
        let side = (face, i);
        let (a, b) = self.ends(side);
        let pos = self.point(a).lerp(self.point(b), share);
        Some((away, Crossing { side, share, pos }))
    }

    /// Direction `d` carried over `side` into the neighbour, straight along
    /// the unrolled surface.
    fn carried(&self, side: Side, mate: Side, d: DVec3) -> DVec3 {
        let (a, b) = self.ends(side);
        let along = (self.point(b) - self.point(a)).normalize_or_zero();
        let out = along.cross(self.normal(side.0));
        let onward = along.cross(self.normal(mate.0));
        along * d.dot(along) + onward * d.dot(out)
    }

    /// Walk `length` along the surface from `p` in polygon `face` towards
    /// `d`. Gives where it ended, how far it got and why it stopped.
    pub(super) fn trace(
        &self,
        start: Place,
        d: DVec3,
        length: f64,
        skip: &[usize],
    ) -> (Place, f64, Stop) {
        let Place { mut pos, mut face } = start;
        let normal = self.normal(face);
        let mut d = (d - normal * d.dot(normal)).normalize_or_zero();
        let mut skip = skip.to_vec();
        let mut gone = 0.;
        for _ in 0..MAX_CROSSED {
            let here = Place { pos, face };
            let Some((away, out)) = self.way_out(face, pos, d, &skip) else {
                return (here, gone, Stop::Lost);
            };
            if gone + away >= length {
                pos += d * (length - gone);
                return (Place { pos, face }, length, Stop::Reached);
            }
            gone += away;
            pos = out.pos;
            if self.is_kept(out.side) {
                return (Place { pos, face }, gone, Stop::Kept);
            }
            let Some(mate) = self.mate(out.side) else {
                return (Place { pos, face }, gone, Stop::Kept);
            };
            d = self.carried(out.side, mate, d).normalize_or_zero();
            face = mate.0;
            skip = vec![mate.1];
        }
        (Place { pos, face }, gone, Stop::Lost)
    }

    /// The straight line over the surface from `a` to `b`: the sides it
    /// crosses, in order. `from` is the side `a` sits on, if any. An error
    /// when a kept line is in the way.
    pub(super) fn line(&self, a: Place, b: Place, from: Option<usize>) -> Result<Vec<Crossing>> {
        if a.face == b.face && self.sees(a, b) {
            return Ok(Vec::new());
        }
        let up = self.normal(a.face) + self.normal(b.face);
        // The line stays in the plane through both ends, upright on the
        // surface.
        let plane = (b.pos - a.pos).cross(up);
        let (mut face, mut pos) = (a.face, a.pos);
        let mut skip: Vec<usize> = from.into_iter().collect();
        let mut crossings: Vec<Crossing> = Vec::new();
        for _ in 0..MAX_CROSSED {
            let to_end = b.pos - pos;
            let out = if face == b.face {
                match self.way_out(face, pos, to_end, &skip) {
                    // Reached before leaving the polygon.
                    None => return Ok(crossings),
                    Some((away, _)) if away >= 1. - SIDE_SLACK => return Ok(crossings),
                    Some((_, out)) => out,
                }
            } else {
                let along = self.normal(face).cross(plane);
                let along = if along.dot(b.pos - a.pos) < 0. {
                    -along
                } else {
                    along
                };
                let (_, out) = self
                    .way_out(face, pos, along.normalize_or_zero(), &skip)
                    .ok_or(LOST)?;
                out
            };
            let mate = self.mate(out.side).filter(|_| !self.is_kept(out.side));
            let mate = mate.ok_or("A sharp edge is in the way of the strip")?;
            crossings.push(out);
            pos = out.pos;
            face = mate.0;
            skip = vec![mate.1];
        }
        Err(LOST.into())
    }

    /// The place on the surface nearest `p`, looking from the polygons
    /// `near` no further than `reach` and not across a kept line. On a flat
    /// face that is `p` itself.
    pub(super) fn nearest(&self, near: [Option<usize>; 4], p: DVec3, reach: f64) -> Place {
        let mut todo: Vec<usize> = near.into_iter().flatten().collect();
        let mut best = Place {
            pos: p,
            face: todo.first().copied().unwrap_or(0),
        };
        let mut off = f64::MAX;
        let mut seen: HashSet<usize> = HashSet::new();
        while let Some(face) = todo.pop() {
            if !seen.insert(face) {
                continue;
            }
            let Some(flat) = self.flat(face) else {
                continue;
            };
            let foot = if flat.has(flat.flat(p)) {
                let corner = self.point(self.mesh.faces[face].vertices[0]);
                p - flat.normal * (p - corner).dot(flat.normal)
            } else {
                self.nearest_side(face, p)
            };
            // The first of two as near, so rounding doesn't decide.
            if foot.distance(p) < off - ON_SURFACE * reach {
                off = foot.distance(p);
                best = Place { pos: foot, face };
            }
            for i in 0..self.len(face) {
                let (a, b) = self.ends((face, i));
                if !self.is_kept((face, i))
                    && on_segment(p, self.point(a), self.point(b)).distance(p) < reach
                    && let Some(mate) = self.mate((face, i))
                {
                    todo.push(mate.0);
                }
            }
        }
        if off <= ON_SURFACE * reach {
            best.pos = p;
        }
        best
    }

    fn nearest_side(&self, face: usize, p: DVec3) -> DVec3 {
        (0..self.len(face))
            .map(|i| {
                let (a, b) = self.ends((face, i));
                on_segment(p, self.point(a), self.point(b))
            })
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
            .unwrap_or(p)
    }

    /// Whether the straight line between two places of one polygon stays in
    /// it (always, unless the polygon has an inside corner).
    fn sees(&self, a: Place, b: Place) -> bool {
        let Some(flat) = self.flat(a.face) else {
            return false;
        };
        let (p, q) = (flat.flat(a.pos), flat.flat(b.pos));
        let n = flat.corners.len();
        let d = q - p;
        !(0..n).any(|i| {
            let (s, t) = (flat.corners[i], flat.corners[(i + 1) % n]);
            let side = t - s;
            let facing = d.perp_dot(side);
            if facing <= SIDE_SLACK * side.length() * d.length() {
                return false;
            }
            let away = (s - p).perp_dot(side) / facing;
            let share = (s - p).perp_dot(d) / facing;
            (SIDE_SLACK..1. - SIDE_SLACK).contains(&away) && (0. ..=1.).contains(&share)
        })
    }
}

/// The point of segment a-b nearest `p`.
pub(super) fn on_segment(p: DVec3, a: DVec3, b: DVec3) -> DVec3 {
    let d = b - a;
    let t = (p - a).dot(d) / d.length_squared().max(f64::MIN_POSITIVE);
    a + d * t.clamp(0., 1.)
}

pub(super) const LOST: &str = "The surface beside the seam could not be followed";
