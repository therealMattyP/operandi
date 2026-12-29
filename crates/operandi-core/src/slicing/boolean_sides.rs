//! Union All where sides lie on each other (booleans/BOOLEAN-TYPES.md
//! BTY-06): the solid that comes first in the mesh keeps its polygon there.
//!
//! The engine breaks such ties one triangle at a time, by its own order, so
//! part of a later solid's side can stay in the middle of an earlier one's.
//! Here the result's triangles are cut along the earlier side's outline and
//! the ones on it handed over. The shape doesn't change.
use crate::Mesh;
use crate::boolean::{Gathered, Tri, bbox};
use crate::boolean_pieces::{solids, world};
use crate::edge_commands::OutFace;
use crate::geometry::polygon_maths::cross_sum;
use crate::path_slice::inside_polygon;
use glam::{DVec2, DVec3};
use std::collections::{HashMap, HashSet};

/// How far apart two points may be and still count as one, as a share of
/// the inputs' size.
const SAME_SHARE: f64 = 1e-9;
/// The largest sine of a corner that counts as straight.
const STRAIGHT: f64 = 1e-9;

/// A source polygon as the engines see it: recentred world space.
struct Side {
    face: usize,
    /// Its solid's place in the mesh's order.
    rank: usize,
    points: Vec<DVec3>,
    normal: DVec3,
    lo: DVec3,
    hi: DVec3,
}

/// Every polygon of `g` as a side, and each polygon's rank.
fn sides(g: &Gathered, centre: DVec3) -> (Vec<Side>, Vec<usize>) {
    let mut out = Vec::new();
    let mut rank_of = vec![0; g.combined.faces.len()];
    let inputs = std::iter::once(&g.target).chain(&g.drivers);
    let all = inputs.flat_map(|input| solids(g, input));
    for (rank, faces) in all.enumerate() {
        for face in faces {
            rank_of[face] = rank;
            let v = &g.combined.faces[face].vertices;
            let points: Vec<DVec3> = v.iter().map(|&v| world(g, v) - centre).collect();
            let Some(normal) = cross_sum(&points).try_normalize() else {
                continue;
            };
            let (lo, hi) = bbox(&points);
            out.push(Side {
                face,
                rank,
                points,
                normal,
                lo,
                hi,
            });
        }
    }
    (out, rank_of)
}

/// Hands the parts of `out` that lie on an earlier solid's side to that
/// side's polygon.
pub(crate) fn earlier_sides_win(g: &Gathered, out: &mut Tri, centre: DVec3, size: f64) {
    let slack = size * SAME_SHARE;
    let (sides, rank_of) = sides(g, centre);
    let shared = shared_sides(&sides, &rank_of, out, slack);
    if shared.is_empty() {
        return;
    }
    let mut skin = Skin::new(std::mem::take(out), slack);
    for (side, triangles) in shared {
        let side = &sides[side];
        let mut patch: Vec<usize> = (triangles.iter())
            .flat_map(|&t| &skin.parts[t])
            .copied()
            .filter(|&t| rank_of[skin.tri.owner[t] as usize] > side.rank)
            .collect();
        skin.hand_over(side, &mut patch);
    }
    *out = skin.tri;
}

/// The sides that a later solid's result triangles lie on, earliest first,
/// each with those triangles. Usually none.
fn shared_sides(
    sides: &[Side],
    rank_of: &[usize],
    out: &Tri,
    slack: f64,
) -> Vec<(usize, Vec<usize>)> {
    let boxes: Vec<(DVec3, DVec3)> = (out.tris.iter())
        .map(|t| bbox(&t.map(|i| out.pos[i as usize])))
        .collect();
    // Sweep along x over both lists.
    let mut by_x: Vec<usize> = (0..sides.len()).collect();
    by_x.sort_by(|&a, &b| sides[a].lo.x.total_cmp(&sides[b].lo.x));
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| boxes[a].0.x.total_cmp(&boxes[b].0.x));
    let mut found: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut check = |s: usize, t: usize| {
        let (side, (lo, hi)) = (&sides[s], boxes[t]);
        if side.rank < rank_of[out.owner[t] as usize]
            && (side.lo - slack).cmple(hi).all()
            && (lo - slack).cmple(side.hi).all()
            && lies_on(side, &out.tris[t].map(|i| out.pos[i as usize]), slack)
        {
            found.entry(s).or_default().push(t);
        }
    };
    let (mut open_sides, mut open_tris): (Vec<usize>, Vec<usize>) = Default::default();
    let mut waiting = by_x.into_iter().peekable();
    for t in order {
        let x = boxes[t].0.x;
        while let Some(s) = waiting.next_if(|&s| sides[s].lo.x <= x) {
            open_tris.retain(|&t| boxes[t].1.x >= sides[s].lo.x - slack);
            open_tris.iter().for_each(|&t| check(s, t));
            open_sides.push(s);
        }
        open_sides.retain(|&s| sides[s].hi.x >= x - slack);
        open_sides.iter().for_each(|&s| check(s, t));
        open_tris.push(t);
    }
    for s in waiting {
        open_tris.retain(|&t| boxes[t].1.x >= sides[s].lo.x - slack);
        open_tris.iter().for_each(|&t| check(s, t));
    }
    let mut found: Vec<(usize, Vec<usize>)> = found.into_iter().collect();
    found.sort_by_key(|&(s, _)| (sides[s].rank, sides[s].face));
    found
}

/// Whether the triangle is in `side`'s plane, facing the same way.
fn lies_on(side: &Side, tri: &[DVec3; 3], slack: f64) -> bool {
    let [a, b, c] = *tri;
    (b - a).cross(c - a).dot(side.normal) > 0.
        && (tri.iter()).all(|&p| (p - side.points[0]).dot(side.normal).abs() <= slack)
}

/// The closed result while its triangles are cut finer.
struct Skin {
    tri: Tri,
    /// The engine's triangle each one is part of.
    root: Vec<usize>,
    /// The other way round: the parts of each of the engine's triangles.
    parts: Vec<Vec<usize>>,
    /// The triangle on the left of each directed edge.
    left: HashMap<(u32, u32), usize>,
    slack: f64,
}

impl Skin {
    fn new(tri: Tri, slack: f64) -> Self {
        let mut skin = Self {
            root: (0..tri.tris.len()).collect(),
            parts: (0..tri.tris.len()).map(|t| vec![t]).collect(),
            left: HashMap::with_capacity(tri.tris.len() * 3),
            tri,
            slack,
        };
        for t in 0..skin.tri.tris.len() {
            skin.note(t);
        }
        skin
    }

    fn note(&mut self, t: usize) {
        let v = self.tri.tris[t];
        for k in 0..3 {
            self.left.insert((v[k], v[(k + 1) % 3]), t);
        }
    }

    fn set(&mut self, t: usize, corners: [u32; 3]) {
        self.tri.tris[t] = corners;
        self.note(t);
    }

    /// A new triangle, another part of `t`.
    fn part_of(&mut self, t: usize, corners: [u32; 3]) -> usize {
        let new = self.tri.tris.len();
        self.tri.tris.push(corners);
        self.tri.owner.push(self.tri.owner[t]);
        self.root.push(self.root[t]);
        self.parts[self.root[t]].push(new);
        self.note(new);
        new
    }

    fn point(&mut self, p: DVec3) -> u32 {
        self.tri.pos.push(p);
        self.tri.pos.len() as u32 - 1
    }

    /// Splits edge `a`-`b` at `p`, in the triangles on both sides of it.
    /// Returns the new triangles, each with the one it was part of.
    fn split_edge(&mut self, a: u32, b: u32, p: DVec3) -> Vec<(usize, usize)> {
        let v = self.point(p);
        let mut made = Vec::with_capacity(2);
        for (a, b) in [(a, b), (b, a)] {
            let Some(t) = self.left.remove(&(a, b)) else {
                continue;
            };
            let Some(c) = (self.tri.tris[t].into_iter()).find(|&c| c != a && c != b) else {
                continue;
            };
            self.set(t, [a, v, c]);
            made.push((t, self.part_of(t, [v, b, c])));
        }
        made
    }

    /// Cuts the triangles of `patch` along the outline of `side`, which lies
    /// in their plane, and gives those inside it to its polygon.
    fn hand_over(&mut self, side: &Side, patch: &mut Vec<usize>) {
        let (u, v) = side.normal.any_orthonormal_pair();
        let flat = |p: DVec3| DVec2::new(p.dot(u), p.dot(v));
        for &corner in &side.points {
            self.add_corner(corner, &flat, patch);
        }
        let n = side.points.len();
        for i in 0..n {
            let line = [side.points[i], side.points[(i + 1) % n]].map(flat);
            self.cut_along(line, &flat, patch);
        }
        let outline: Vec<DVec2> = side.points.iter().map(|&p| flat(p)).collect();
        for &t in patch.iter() {
            let [a, b, c] = self.tri.tris[t].map(|i| flat(self.tri.pos[i as usize]));
            if inside_polygon((a + b + c) / 3., &outline) {
                self.tri.owner[t] = side.face as u32;
            }
        }
    }

    /// Makes `corner` a point of the patch, when it is inside it.
    fn add_corner(&mut self, corner: DVec3, flat: &dyn Fn(DVec3) -> DVec2, patch: &mut Vec<usize>) {
        let p = flat(corner);
        for at in 0..patch.len() {
            let t = patch[at];
            let ids = self.tri.tris[t];
            let q = ids.map(|i| flat(self.tri.pos[i as usize]));
            if q.iter().any(|c| c.distance(p) <= self.slack) {
                return;
            }
            // How far inside each edge the corner is.
            let depth = [0, 1, 2].map(|k| {
                let along = q[(k + 1) % 3] - q[k];
                along.perp_dot(p - q[k]) / along.length().max(f64::MIN_POSITIVE)
            });
            if depth.iter().any(|&d| d < -self.slack) {
                continue;
            }
            if let Some(k) = depth.iter().position(|&d| d <= self.slack) {
                let made = self.split_edge(ids[k], ids[(k + 1) % 3], corner);
                add_parts(patch, &made);
            } else {
                let v = self.point(corner);
                let [a, b, c] = ids;
                self.set(t, [a, b, v]);
                patch.push(self.part_of(t, [b, c, v]));
                patch.push(self.part_of(t, [c, a, v]));
            }
            return;
        }
    }

    /// Splits every edge of the patch that `line` crosses. Each split joins
    /// the new point to the corner across, so the line ends up along edges.
    fn cut_along(
        &mut self,
        line: [DVec2; 2],
        flat: &dyn Fn(DVec3) -> DVec2,
        patch: &mut Vec<usize>,
    ) {
        let mut at = 0;
        while at < patch.len() {
            let ids = self.tri.tris[patch[at]];
            let crossed = (0..3).find_map(|k| {
                let (a, b) = (ids[k], ids[(k + 1) % 3]);
                let [p, q] = [a, b].map(|i| self.tri.pos[i as usize]);
                let t = crossing(line, [flat(p), flat(q)], self.slack)?;
                Some((a, b, p.lerp(q, t)))
            });
            let Some((a, b, p)) = crossed else {
                at += 1;
                continue;
            };
            let made = self.split_edge(a, b, p);
            add_parts(patch, &made);
            // A part of an earlier triangle can still cross the line.
            for (t, _) in made {
                if let Some(earlier) = patch[..at].iter().position(|&p| p == t) {
                    at = at.min(earlier);
                }
            }
        }
    }
}

/// Adds the new halves of triangles that are in `patch` to it.
fn add_parts(patch: &mut Vec<usize>, made: &[(usize, usize)]) {
    for &(t, new) in made {
        if patch.contains(&t) {
            patch.push(new);
        }
    }
}

/// How far along `edge` it properly crosses `line`; `None` when they only
/// touch at an end.
fn crossing(line: [DVec2; 2], edge: [DVec2; 2], slack: f64) -> Option<f64> {
    let (r, s) = (line[1] - line[0], edge[1] - edge[0]);
    let across = r.perp_dot(s);
    if across.abs() <= STRAIGHT * r.length() * s.length() {
        return None;
    }
    let t = (line[0] - edge[0]).perp_dot(r) / s.perp_dot(r);
    let u = (edge[0] - line[0]).perp_dot(s) / across;
    let within = |t: f64, length: f64| t * length > slack && (1. - t) * length > slack;
    (within(t, s.length()) && within(u, r.length())).then_some(t)
}

/// Takes out the new points that lie on a straight side of every polygon
/// they're on: leftovers of the engine's triangles, no corner of anything.
pub(crate) fn drop_straight_points(
    faces: &mut [OutFace],
    base: usize,
    new_point: impl Fn(u32) -> DVec3,
    mesh: &Mesh,
) {
    let at = |v: u32| {
        if (v as usize) < base {
            mesh.vertices[v as usize]
        } else {
            new_point(v)
        }
    };
    let mut bends: HashSet<u32> = HashSet::new();
    for f in faces.iter() {
        let n = f.vertices.len();
        for (i, &v) in f.vertices.iter().enumerate() {
            let before = at(v) - at(f.vertices[(i + n - 1) % n]);
            let after = at(f.vertices[(i + 1) % n]) - at(v);
            let straight = before.dot(after) > 0.
                && before.cross(after).length() <= STRAIGHT * before.length() * after.length();
            if !straight {
                bends.insert(v);
            }
        }
    }
    for f in faces {
        let keep: Vec<bool> = (f.vertices.iter())
            .map(|v| (*v as usize) < base || bends.contains(v))
            .collect();
        if keep.iter().all(|&k| k) {
            continue;
        }
        let mut kept = keep.iter();
        f.vertices.retain(|_| *kept.next().unwrap());
        let mut kept = keep.iter();
        f.donors.retain(|_| *kept.next().unwrap());
        let mut kept = keep.iter();
        f.blends.retain(|_| *kept.next().unwrap());
    }
}
