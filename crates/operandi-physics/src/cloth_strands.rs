//! Ropes meet the other cloths (`cloth_cloth.rs`): a sheet dropped on a
//! taut rope hangs over it, a rope dropped on another lies across it.
//!
//! A cloth's lines are kept, where the frame before left them, as
//! capsules twice its Thickness round. A point of another cloth closer
//! than that to one goes out to it, and a piece of another rope closer
//! than that is put out at its nearest point, its two ends sharing the
//! move by their weights there; then Coulomb friction along it, as a
//! point on another cloth's triangle gets. What that took from the
//! points' momentum goes to the rope's two points, which take it in the
//! next frame (`cloth_cloth.rs` keeps it).
//!
//! A triangle of another cloth is kept off a rope piece too, so a taut
//! line can't slip between a sheet's points.
//!
//! Own design, provisional: a rope piece meets another cloth's triangles
//! only at its points (one passing a triangle's edge between them goes
//! through), nothing stops a point that crosses a rope within one
//! substep, and VBD cloths don't meet ropes yet (`cloth_cloth.rs`).

use std::collections::HashMap;

use parry3d::math::Vector;

use crate::cloth::{ClothDesc, ClothFrame, ClothId};

/// A piece longer than this many cells (a torn-apart rope flung far) is
/// left out rather than filling the buckets.
const MAX_PIECE_CELLS: usize = 64;

/// Shorter than this a move or a piece counts as none, metres.
const TINY: f32 = 1.0e-9;

/// A cloth's lines, for the others to meet.
#[derive(Clone, Debug)]
pub(crate) struct Strand {
    pub cloth: ClothId,
    pub lines: Vec<[u32; 2]>,
}

impl Strand {
    /// The cloths of `descs` with lines that the others meet.
    pub fn of(descs: &[ClothDesc]) -> Vec<Strand> {
        (descs.iter())
            .filter(|d| d.meets_cloths() && !d.lines.is_empty())
            .map(|d| Strand {
                cloth: d.id,
                lines: d.lines.clone(),
            })
            .collect()
    }
}

/// One piece of another cloth's rope, where it stands still.
#[derive(Clone, Copy, Debug)]
struct Piece {
    strand: u32,
    ends: [u32; 2],
    at: [Vector; 2],
}

/// What a point or piece met: which strand and its two points, with
/// their shares of the push.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StrandHit {
    pub strand: u32,
    pub points: [u32; 2],
    pub weights: [f32; 2],
}

/// The other cloths' rope pieces held still, bucketed in cells of `dx`.
pub(crate) struct Strands {
    pieces: Vec<Piece>,
    near: HashMap<[i32; 3], Vec<u32>>,
    dx: f32,
    ids: Vec<ClothId>,
}

/// The nearest points of the pieces `p0 p1` and `q0 q1`, as how far
/// along each (0 to 1).
fn nearest_along(p: [Vector; 2], q: [Vector; 2]) -> (f32, f32) {
    let (d1, d2, r) = (p[1] - p[0], q[1] - q[0], p[0] - q[0]);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    if a <= TINY && e <= TINY {
        return (0.0, 0.0);
    }
    if a <= TINY {
        return (0.0, (f / e).clamp(0.0, 1.0));
    }
    let c = d1.dot(r);
    if e <= TINY {
        return ((-c / a).clamp(0.0, 1.0), 0.0);
    }
    let b = d1.dot(d2);
    let denom = a * e - b * b;
    let mut s = if denom > TINY {
        ((b * f - c * e) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (b * s + f) / e;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (s, t)
}

/// How far along the piece `q` the point `p` is nearest (0 to 1).
fn along(p: Vector, q: [Vector; 2]) -> f32 {
    let d = q[1] - q[0];
    let l = d.length_squared();
    if l <= TINY {
        0.0
    } else {
        ((p - q[0]).dot(d) / l).clamp(0.0, 1.0)
    }
}

/// A direction square to the piece `d`, for a point right on it.
fn across(d: Vector) -> Vector {
    let helper = if d.y.abs() < 0.9 * d.length() {
        Vector::Y
    } else {
        Vector::X
    };
    let n = d.cross(helper);
    if n.length() > TINY {
        n.normalize()
    } else {
        Vector::Y
    }
}

impl Strands {
    /// The strands of `strands` other than `own`, where `cloths` has
    /// them, in cells of `dx`; `None` with no pieces.
    pub fn still(
        strands: &[Strand],
        own: ClothId,
        cloths: &[ClothFrame],
        dx: f32,
    ) -> Option<Strands> {
        let mut pieces = Vec::new();
        let mut ids = Vec::new();
        for s in strands.iter().filter(|s| s.cloth != own) {
            let Some(frame) = cloths.iter().find(|c| c.cloth == s.cloth) else {
                continue;
            };
            let p = &frame.positions;
            let removed = frame.removed();
            let strand = ids.len() as u32;
            ids.push(s.cloth);
            for &[a, b] in &s.lines {
                let gone = |i: u32| removed.get(i as usize).copied().unwrap_or(false);
                let torn = crate::cloth_tear::on_torn(&[a, b], &frame.torn);
                let (Some(pa), Some(pb)) = (p.get(a as usize), p.get(b as usize)) else {
                    continue;
                };
                if gone(a) || gone(b) || torn {
                    continue;
                }
                pieces.push(Piece {
                    strand,
                    ends: [a, b],
                    at: [Vector::from_array(*pa), Vector::from_array(*pb)],
                });
            }
        }
        if pieces.is_empty() {
            return None;
        }
        let dx = dx.max(TINY);
        let cell = |p: Vector| (p / dx).floor().as_ivec3().to_array();
        let mut near: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        pieces.retain(|p| {
            p.at[0].is_finite()
                && p.at[1].is_finite()
                && p.at[0].distance(p.at[1]) < MAX_PIECE_CELLS as f32 * dx
        });
        for (k, piece) in pieces.iter().enumerate() {
            let (lo, hi) = (
                cell(piece.at[0].min(piece.at[1])),
                cell(piece.at[0].max(piece.at[1])),
            );
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        near.entry([x, y, z]).or_default().push(k as u32);
                    }
                }
            }
        }
        Some(Strands {
            pieces,
            near,
            dx,
            ids,
        })
    }

    /// Which cloth the strand `strand` of a hit is.
    pub fn cloth(&self, strand: u32) -> Option<ClothId> {
        self.ids.get(strand as usize).copied()
    }

    /// The pieces in reach `gap` of the box from `lo` to `hi`, each once.
    fn around(&self, lo: Vector, hi: Vector, gap: f32) -> Vec<u32> {
        let cell = |p: Vector| (p / self.dx).floor().as_ivec3().to_array();
        let (a, b) = (cell(lo - Vector::splat(gap)), cell(hi + Vector::splat(gap)));
        let cells: i64 = (0..3)
            .map(|k| (b[k] as i64 - a[k] as i64 + 1).max(0))
            .product();
        if !(lo.is_finite() && hi.is_finite()) {
            return Vec::new();
        }
        if cells > self.near.len() as i64 {
            // A box over more cells than hold pieces: look at them all.
            return (0..self.pieces.len() as u32).collect();
        }
        let mut found = Vec::new();
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    if let Some(list) = self.near.get(&[x, y, z]) {
                        found.extend_from_slice(list);
                    }
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Puts `p` out to `gap` from the nearest piece closer than that;
    /// says which it was.
    pub fn keep_off_point(&self, p: &mut Vector, gap: f32) -> Option<StrandHit> {
        let mut best: Option<(f32, u32, f32)> = None;
        for k in self.around(*p, *p, gap) {
            let piece = &self.pieces[k as usize];
            let t = along(*p, piece.at);
            let d = (*p - piece.at[0].lerp(piece.at[1], t)).length();
            if d < gap && best.is_none_or(|b| d < b.0) {
                best = Some((d, k, t));
            }
        }
        let (d, k, t) = best?;
        let piece = &self.pieces[k as usize];
        let on = piece.at[0].lerp(piece.at[1], t);
        let n = if d > TINY {
            (*p - on) / d
        } else {
            across(piece.at[1] - piece.at[0])
        };
        *p = on + n * gap;
        Some(StrandHit {
            strand: piece.strand,
            points: piece.ends,
            weights: [1.0 - t, t],
        })
    }

    /// The nearest piece closer than `gap` to the piece `a b`: how far to
    /// put the piece out (direction times depth), how far along it the
    /// nearest point is, and which piece.
    pub fn keep_off_piece(
        &self,
        (a, b): (Vector, Vector),
        (was_a, was_b): (Vector, Vector),
        gap: f32,
    ) -> Option<(Vector, f32, StrandHit)> {
        let mut best: Option<(f32, u32, f32, f32, Vector)> = None;
        for k in self.around(a.min(b), a.max(b), gap) {
            let piece = &self.pieces[k as usize];
            let (s, t) = nearest_along([a, b], piece.at);
            let (mine, theirs) = (a.lerp(b, s), piece.at[0].lerp(piece.at[1], t));
            let theirs_way = piece.at[1] - piece.at[0];
            let square = (b - a).cross(theirs_way);
            let inner = s > 0.0 && s < 1.0 && t > 0.0 && t < 1.0 && square.length() > TINY;
            // Crossing in the middle, the piece keeps to the side of the
            // other it was on before, so one that passed it this substep
            // goes back; else it goes straight away from it.
            let (out, apart) = if inner {
                let n = square.normalize();
                let before = (was_a.lerp(was_b, s) - theirs).dot(n);
                let n = if before >= 0.0 { n } else { -n };
                (n, (mine - theirs).dot(n))
            } else {
                let d = mine - theirs;
                let l = d.length();
                (if l > TINY { d / l } else { across(square) }, l)
            };
            if apart < gap && best.is_none_or(|x| apart < x.0) {
                best = Some((apart, k, s, t, out));
            }
        }
        let (apart, k, s, t, out) = best?;
        let piece = &self.pieces[k as usize];
        let hit = StrandHit {
            strand: piece.strand,
            points: piece.ends,
            weights: [1.0 - t, t],
        };
        Some((out * (gap - apart), s, hit))
    }
}

/// The point of the triangle `t` nearest `p`, with its weights on the
/// corners.
fn on_triangle(p: Vector, t: [Vector; 3]) -> (Vector, [f32; 3]) {
    // Ericson, Real-Time Collision Detection, 5.1.5.
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, [1.0 - v, v, 0.0]);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, [0.0, 1.0 - w, w]);
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    (a + ab * v + ac * w, [1.0 - v - w, v, w])
}

/// The nearest points of the piece `q` and the triangle `t`: the one on
/// the piece, the one on the triangle and its weights there.
fn piece_triangle(q: [Vector; 2], t: [Vector; 3]) -> (Vector, Vector, [f32; 3]) {
    let mut best = (f32::MAX, q[0], t[0], [1.0, 0.0, 0.0]);
    let mut keep = |on_piece: Vector, (on_tri, w): (Vector, [f32; 3])| {
        let d = (on_piece - on_tri).length_squared();
        if d < best.0 {
            best = (d, on_piece, on_tri, w);
        }
    };
    // Through the face.
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let (s0, s1) = ((q[0] - t[0]).dot(n), (q[1] - t[0]).dot(n));
    if s0 * s1 < 0.0 {
        let cut = q[0].lerp(q[1], s0 / (s0 - s1));
        keep(cut, on_triangle(cut, t));
    }
    for end in q {
        keep(end, on_triangle(end, t));
    }
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        let (s, u) = nearest_along(q, [t[i], t[j]]);
        let mut w = [0.0; 3];
        w[i] = 1.0 - u;
        w[j] = u;
        keep(q[0].lerp(q[1], s), (t[i].lerp(t[j], u), w));
    }
    (best.1, best.2, best.3)
}

impl Strands {
    /// The nearest piece closer than `gap` to the triangle now at `t`,
    /// before at `was`: how far to put the triangle out (direction times
    /// depth), its weights at the nearest point, and which piece. A piece
    /// over the face keeps to the side it was on before, so a triangle
    /// that passed it this substep goes back.
    pub fn keep_off_triangle(
        &self,
        t: [Vector; 3],
        was: [Vector; 3],
        gap: f32,
    ) -> Option<(Vector, [f32; 3], StrandHit)> {
        let lo = t[0].min(t[1]).min(t[2]);
        let hi = t[0].max(t[1]).max(t[2]);
        let mut best: Option<(f32, Vector, [f32; 3], u32)> = None;
        for k in self.around(lo, hi, gap) {
            let piece = &self.pieces[k as usize];
            let (on_piece, on_tri, w) = piece_triangle(piece.at, t);
            let face = (t[1] - t[0]).cross(t[2] - t[0]);
            let inner = w.iter().all(|x| *x > 0.0) && face.length() > TINY;
            // Which way the triangle goes, and how far from the piece it
            // is that way now.
            let (out, apart) = if inner {
                let n = face.normalize();
                let before = (was[1] - was[0]).cross(was[2] - was[0]);
                let side = (on_piece - was[0]).dot(before);
                let n = if side >= 0.0 { -n } else { n };
                (n, (on_tri - on_piece).dot(n))
            } else {
                let d = on_tri - on_piece;
                let l = d.length();
                (
                    if l > TINY {
                        d / l
                    } else {
                        -across(piece.at[1] - piece.at[0])
                    },
                    l,
                )
            };
            if apart < gap && best.is_none_or(|b| apart < b.0) {
                best = Some((apart, out, w, k));
            }
        }
        let (apart, out, w, k) = best?;
        let piece = &self.pieces[k as usize];
        let on_piece = piece_triangle(piece.at, t).0;
        let u = along(on_piece, piece.at);
        let hit = StrandHit {
            strand: piece.strand,
            points: piece.ends,
            weights: [1.0 - u, u],
        };
        Some((out * (gap - apart), w, hit))
    }
}

/// Every cloth has stepped from `start` to `state`, each meeting the
/// others' ropes where they started: a rope piece of a later cloth that
/// ended on the other side of an earlier cloth's rope piece than it
/// started goes back to its side, `gaps[i]` from it for the cloth `i`
/// (both ropes moved, so a quick one could pass the other between
/// frames: a rope dropped across a swinging line fell through it).
pub(crate) fn resettle(
    strands: &[Strand],
    start: &[ClothFrame],
    state: &mut [ClothFrame],
    gaps: &[(ClothId, f32)],
) {
    let ids: Vec<ClothId> = state.iter().map(|c| c.cloth).collect();
    let index = |id: ClothId| ids.iter().position(|c| *c == id);
    for (j, later) in strands.iter().enumerate() {
        let Some(lj) = index(later.cloth) else {
            continue;
        };
        let gap = gaps
            .iter()
            .find(|g| g.0 == later.cloth)
            .map_or(0.0, |g| g.1);
        for earlier in &strands[..j] {
            let Some(li) = index(earlier.cloth) else {
                continue;
            };
            let (Some(si), Some(sj)) = (
                start.iter().find(|c| c.cloth == earlier.cloth),
                start.iter().find(|c| c.cloth == later.cloth),
            ) else {
                continue;
            };
            let theirs_now = state[li].positions.clone();
            let c = &mut state[lj];
            if sj.positions.len() != c.positions.len() || si.positions.len() != theirs_now.len() {
                continue;
            }
            let v = |p: &[f32; 3]| Vector::from_array(*p);
            for &[a, b] in &later.lines {
                for &[p, q] in &earlier.lines {
                    let (a, b, p, q) = (a as usize, b as usize, p as usize, q as usize);
                    if a.max(b) >= c.positions.len() || p.max(q) >= theirs_now.len() {
                        continue;
                    }
                    let mine = [v(&c.positions[a]), v(&c.positions[b])];
                    let theirs = [v(&theirs_now[p]), v(&theirs_now[q])];
                    let (s, t) = nearest_along(mine, theirs);
                    let square = (mine[1] - mine[0]).cross(theirs[1] - theirs[0]);
                    // Half-open, so a crossing at a shared point counts once.
                    let inside = (0.0..1.0).contains(&s) && (0.0..1.0).contains(&t);
                    if !inside || square.length() <= TINY {
                        continue;
                    }
                    let n = square.normalize();
                    let (m, o) = (mine[0].lerp(mine[1], s), theirs[0].lerp(theirs[1], t));
                    let before = (v(&sj.positions[a]).lerp(v(&sj.positions[b]), s)
                        - v(&si.positions[p]).lerp(v(&si.positions[q]), t))
                    .dot(n);
                    let now = (m - o).dot(n);
                    if before * now >= 0.0 || (m - o).length() > 4.0 * gap.max(TINY) {
                        continue;
                    }
                    // Back to its side, the whole piece moved alike, and no
                    // speed on towards the other.
                    let side = if before > 0.0 { n } else { -n };
                    let shift = side * (gap - (m - o).dot(side));
                    for i in [a, b] {
                        c.positions[i] = (v(&c.positions[i]) + shift).to_array();
                        let vel = v(&c.velocities[i]);
                        let into = vel.dot(side).min(0.0);
                        c.velocities[i] = (vel - side * into).to_array();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_resting_across_a_rope_is_put_out_upward() {
        let line = Strand {
            cloth: ClothId(1),
            lines: vec![[0, 1], [1, 2]],
        };
        let frame = ClothFrame {
            cloth: ClothId(1),
            positions: vec![[-1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]],
            velocities: vec![[0.0; 3]; 3],
            ..ClothFrame::default()
        };
        let strands = Strands::still(&[line], ClothId(2), &[frame], 0.1).expect("pieces");
        let (a, b) = (Vector::new(0.03, 1.01, -0.6), Vector::new(0.03, 1.01, 0.6));
        let was = (a + Vector::Y * 0.02, b + Vector::Y * 0.02);
        let (out, s, hit) = strands.keep_off_piece((a, b), was, 0.02).expect("a touch");
        assert!(out.y > 0.009 && (s - 0.5).abs() < 1e-3, "{out:?} {s}");
        assert_eq!(hit.points, [1, 2]);
        // From below, it goes down.
        let was = (a - Vector::Y * 0.05, b - Vector::Y * 0.05);
        let (out, ..) = strands.keep_off_piece((a, b), was, 0.02).expect("a touch");
        assert!(out.y < -0.02, "{out:?}");
        let mut p = Vector::new(0.5, 1.005, 0.0);
        assert!(strands.keep_off_point(&mut p, 0.02).is_some());
        assert!((p.y - 1.02).abs() < 1e-5, "{p:?}");
    }

    #[test]
    fn crossing_pieces_are_nearest_where_they_cross() {
        let p = [Vector::new(-1.0, 0.0, 0.0), Vector::new(1.0, 0.0, 0.0)];
        let q = [Vector::new(0.5, 1.0, -1.0), Vector::new(0.5, 1.0, 1.0)];
        let (s, t) = nearest_along(p, q);
        assert!((s - 0.75).abs() < 1e-5 && (t - 0.5).abs() < 1e-5, "{s} {t}");
        let parallel = [Vector::new(0.0, 1.0, 0.0), Vector::new(2.0, 1.0, 0.0)];
        let (s, t) = nearest_along(p, parallel);
        let gap = (p[0].lerp(p[1], s) - parallel[0].lerp(parallel[1], t)).length();
        assert!(
            (gap - 1.0).abs() < 1e-5,
            "parallel pieces are 1 apart: {gap}"
        );
    }
}
