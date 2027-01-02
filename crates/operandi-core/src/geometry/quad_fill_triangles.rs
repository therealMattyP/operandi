//! The triangles `quad_fill` starts from: every outline point is used, no
//! triangle is flat, and neighbours are evened out (Delaunay), so strokes
//! are crossed the short way.
use crate::geometry::polygon_maths::signed_area;
use glam::DVec2;
use std::collections::HashMap;

/// In `Triangles::near`: no neighbour, the edge is on the outline.
pub(crate) const OUTLINE: u32 = u32::MAX;
/// A triangle below this share of the shape's box (squared) is flat.
const FLAT: f64 = 1e-10;
/// How far points are nudged for ear cutting, as a share of the box: along
/// a straight piece, and each its own way.
const DENT: f64 = 1e-5;
const NUDGE: f64 = 1e-9;
/// An outline turning less than this (sine) is straight.
const STRAIGHT: f64 = 1e-7;

pub(crate) struct Triangles {
    pub points: Vec<DVec2>,
    /// Counter-clockwise.
    pub corners: Vec<[u32; 3]>,
    /// The triangle across edge k (corner k to k + 1).
    pub near: Vec<[u32; 3]>,
    /// The rings, as points.
    pub loops: Vec<Vec<u32>>,
}

impl Triangles {
    pub fn edge(&self, t: u32, k: usize) -> [u32; 2] {
        let c = self.corners[t as usize];
        [c[k], c[(k + 1) % 3]]
    }
}

/// The rings' triangles: the first ring outside, counter-clockwise, the
/// rest holes, clockwise. `None` when they can't be cut up cleanly.
pub(crate) fn triangulate(rings: &[Vec<DVec2>]) -> Option<Triangles> {
    let points: Vec<DVec2> = rings.iter().flat_map(|r| r.iter().copied()).collect();
    let mut next: Vec<u32> = Vec::with_capacity(points.len());
    let mut holes = Vec::new();
    let mut loops = Vec::new();
    for ring in rings {
        let start = next.len() as u32;
        if start > 0 {
            holes.push(start);
        }
        let n = ring.len() as u32;
        loops.push((start..start + n).collect());
        next.extend((0..n).map(|i| start + (i + 1) % n));
    }
    let mut raw: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(nudged(rings, box_size(&points)), &holes, &mut raw);
    let corners: Vec<[u32; 3]> = raw
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            if signed_area(&t.map(|i| points[i as usize])) < 0. {
                [t[0], t[2], t[1]]
            } else {
                *t
            }
        })
        .collect();
    // A shape of n points and h holes is always n + 2h − 2 triangles.
    if corners.len() + 2 != points.len() + 2 * holes.len() {
        return None;
    }
    let near = neighbours(&corners, &next)?;
    let mut mesh = Triangles {
        points,
        corners,
        near,
        loops,
    };
    even_out(&mut mesh);
    let flat = flat_area(&mesh.points);
    let sound = mesh
        .corners
        .iter()
        .all(|t| signed_area(&t.map(|i| mesh.points[i as usize])) > flat);
    let area: f64 = rings.iter().map(|r| signed_area(r)).sum();
    let filled: f64 = mesh
        .corners
        .iter()
        .map(|t| signed_area(&t.map(|i| mesh.points[i as usize])))
        .sum();
    (sound && (area - filled).abs() <= area.abs() * 1e-6).then_some(mesh)
}

/// The diagonal of the points' box.
fn box_size(points: &[DVec2]) -> f64 {
    let (lo, hi) = points.iter().fold(
        (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    (hi - lo).length()
}

fn flat_area(points: &[DVec2]) -> f64 {
    box_size(points).powi(2) * FLAT
}

/// The rings' points, each moved a hair. Ear cutting drops points that lie
/// exactly on a line; nudged, it uses them all. Points along a straight
/// piece go inwards, as if it were dented, so no triangle is cut from that
/// piece alone; every point also goes its own way, for lines that meet by
/// chance. `even_out` turns what flat triangles remain into real ones.
fn nudged(rings: &[Vec<DVec2>], size: f64) -> Vec<[f64; 2]> {
    const GOLDEN_ANGLE: f64 = 2.399_963_229_728_653;
    let mut out = Vec::new();
    for ring in rings {
        let n = ring.len();
        let straight = |i: usize| {
            let (a, b) = (ring[i] - ring[(i + n - 1) % n], ring[(i + 1) % n] - ring[i]);
            a.perp_dot(b).abs() <= a.length() * b.length() * STRAIGHT && a.dot(b) > 0.
        };
        for (i, &p) in ring.iter().enumerate() {
            let mut dent = DVec2::ZERO;
            if straight(i) {
                // The straight piece's ends.
                let back = (1..n).find(|d| !straight((i + n - d) % n)).unwrap_or(1);
                let ahead = (1..n).find(|d| !straight((i + d) % n)).unwrap_or(1);
                let (a, b) = (ring[(i + n - back) % n], ring[(i + ahead) % n]);
                let along = a.distance(p) / a.distance(b);
                dent = (b - a).normalize_or_zero().perp() * (along * (1. - along) * size * DENT);
            }
            let own = DVec2::from_angle(out.len() as f64 * GOLDEN_ANGLE) * size * NUDGE;
            let p = p + dent + own;
            out.push([p.x, p.y]);
        }
    }
    out
}

/// Who is across each edge; `None` unless the edges with nobody across are
/// exactly the outline.
fn neighbours(corners: &[[u32; 3]], next: &[u32]) -> Option<Vec<[u32; 3]>> {
    let mut edges: HashMap<[u32; 2], u32> = HashMap::new();
    for (t, c) in corners.iter().enumerate() {
        for k in 0..3 {
            if edges.insert([c[k], c[(k + 1) % 3]], t as u32).is_some() {
                return None;
            }
        }
    }
    corners
        .iter()
        .map(|c| {
            let mut near = [OUTLINE; 3];
            for (k, n) in near.iter_mut().enumerate() {
                let (a, b) = (c[k], c[(k + 1) % 3]);
                match edges.get(&[b, a]) {
                    Some(&t) => *n = t,
                    None if next[a as usize] == b => {}
                    None => return None,
                }
            }
            Some(near)
        })
        .collect()
}

/// Turns the edge between two triangles round wherever that gives better
/// ones, until nothing changes.
fn even_out(m: &mut Triangles) {
    let flat = flat_area(&m.points);
    let mut open: Vec<(u32, usize)> = (0..m.corners.len() as u32)
        .flat_map(|t| (0..3).map(move |k| (t, k)))
        .collect();
    // Each turn improves the shape, so this ends by itself; the limit only
    // guards against rounding.
    let mut turns = 20 * m.corners.len() * (m.corners.len() + 10);
    while let Some((t, k)) = open.pop() {
        let n = m.near[t as usize][k];
        if n == OUTLINE || turns == 0 {
            continue;
        }
        let j = (0..3)
            .find(|&j| m.near[n as usize][j] == t)
            .expect("neighbours know each other");
        let (c, d) = (m.corners[t as usize], m.corners[n as usize]);
        let [a, b, tip, other] = [c[k], c[(k + 1) % 3], c[(k + 2) % 3], d[(j + 2) % 3]];
        let at = |i: u32| m.points[i as usize];
        let area = |x, y, z| signed_area(&[at(x), at(y), at(z)]);
        let (new, old) = (
            area(a, other, tip).min(area(other, b, tip)),
            area(a, b, tip).min(area(b, a, other)),
        );
        if new <= flat || !(old <= flat || in_circle(at(a), at(b), at(tip), at(other))) {
            continue;
        }
        turns -= 1;
        // t: a, other, tip. n: other, b, tip.
        let (t_near, n_near) = (m.near[t as usize], m.near[n as usize]);
        let (b_tip, tip_a) = (t_near[(k + 1) % 3], t_near[(k + 2) % 3]);
        let (a_other, other_b) = (n_near[(j + 1) % 3], n_near[(j + 2) % 3]);
        m.corners[t as usize] = [a, other, tip];
        m.near[t as usize] = [a_other, n, tip_a];
        m.corners[n as usize] = [other, b, tip];
        m.near[n as usize] = [other_b, b_tip, t];
        for (moved, from, to) in [(a_other, n, t), (b_tip, t, n)] {
            if moved != OUTLINE {
                for e in &mut m.near[moved as usize] {
                    if *e == from {
                        *e = to;
                        break;
                    }
                }
            }
        }
        open.extend((0..3).flat_map(|k| [(t, k), (n, k)]));
    }
}

/// Whether `p` lies inside the circle through `a`, `b` and `c` (by more
/// than rounding, so four points on a circle don't turn for ever).
fn in_circle(a: DVec2, b: DVec2, c: DVec2, p: DVec2) -> bool {
    let (a, b, c) = (a - p, b - p, c - p);
    let (la, lb, lc) = (a.length_squared(), b.length_squared(), c.length_squared());
    let det = la * b.perp_dot(c) + lb * c.perp_dot(a) + lc * a.perp_dot(b);
    let size = la.max(lb).max(lc);
    det > size * size * 1e-9
}
