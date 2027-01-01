//! Pulling a patch of quads out of a turned shell, for the Screw op's
//! parts that aren't only turned (`meshop_screw.rs`): a wing nut's wings
//! and a tee nut's prongs.
//!
//! The patch is a grid of the shell's points, `ids[a][b]` with `a`
//! across and `b` along it. Its quads are taken out and the grid is
//! pulled through stations to an end cap: every station is the whole
//! grid moved by the caller, so the result stays quads and closed. The
//! caller also gives each corner its unrolled coordinates for the UVs.
use crate::screw_fill::retain_polys;
use crate::screw_parts::{Part, Piece};
use crate::screw_uv::CHART_SWEPT;
use std::collections::HashMap;

/// Each face's coordinates are moved this far apart (metres), so two
/// faces that meet never share a chart by chance; every chart is laid
/// out from its own corner anyway.
const FACE_APART: f64 = 1000.;

/// Which surface a pulled-out polygon is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// The side along `b` at `a = 0` (`Side(0)`) or at the last `a`.
    Side(usize),
    /// The side along `a` at `b = 0` (`Edge(0)`) or at the last `b`.
    Edge(usize),
    /// The end cap at the last station.
    Cap,
}
impl Face {
    fn offset(self) -> f64 {
        FACE_APART
            * match self {
                Face::Side(s) => 1. + s.min(1) as f64,
                Face::Edge(e) => 3. + e.min(1) as f64,
                Face::Cap => 5.,
            }
    }
}

/// Where the grid point (`a`, `b`) is at station `k` (k = 0 is the
/// shell's own point), in metres.
pub type PosFn<'a> = &'a dyn Fn(usize, usize, usize) -> [f64; 3];
/// A corner's unrolled coordinates on `face` at station `k`, point (a, b).
pub type UvFn<'a> = &'a dyn Fn(Face, usize, usize, usize) -> [f64; 2];

/// Takes out the quads between the patch's points; returns how many.
pub fn remove_patch(part: &mut Part, ids: &[Vec<u32>]) -> usize {
    let mut cells: HashMap<[u32; 4], ()> = HashMap::new();
    for a in 0..ids.len() - 1 {
        for b in 0..ids[0].len() - 1 {
            let mut q = [ids[a][b], ids[a + 1][b], ids[a + 1][b + 1], ids[a][b + 1]];
            q.sort_unstable();
            cells.insert(q, ());
        }
    }
    let keep: Vec<bool> = part
        .polys
        .iter()
        .map(|p| {
            if p.len() != 4 {
                return true;
            }
            let mut q = [p[0], p[1], p[2], p[3]];
            q.sort_unstable();
            !cells.contains_key(&q)
        })
        .collect();
    let removed = keep.iter().filter(|k| !**k).count();
    retain_polys(part, &keep);
    removed
}

/// The patch's outline as (a, b) points in order, each with the face of
/// the side that starts there.
fn outline(na: usize, nb: usize) -> Vec<((usize, usize), Face)> {
    let mut out = Vec::with_capacity(2 * (na + nb));
    out.extend((0..nb).map(|b| ((0, b), Face::Side(0))));
    out.extend((0..na).map(|a| ((a, nb), Face::Edge(1))));
    out.extend((1..=nb).rev().map(|b| ((na, b), Face::Side(1))));
    out.extend((1..=na).rev().map(|a| ((a, 0), Face::Edge(0))));
    out
}

fn apart(face: Face, [u, v]: [f64; 2]) -> [f64; 2] {
    [u + face.offset(), v]
}

/// Pulls the patch `ids` (already taken out with [`remove_patch`])
/// through `stations` stations and closes it with a cap.
pub fn extrude_patch(
    part: &mut Part,
    ids: &[Vec<u32>],
    stations: usize,
    pos: PosFn,
    uv: UvFn,
    piece: Piece,
) {
    let (na, nb) = (ids.len() - 1, ids[0].len() - 1);
    let ring = outline(na, nb);
    let mut point: HashMap<(usize, usize, usize), u32> = HashMap::new();
    for (a, col) in ids.iter().enumerate() {
        for (b, &id) in col.iter().enumerate() {
            point.insert((0, a, b), id);
        }
    }
    let mut add = |part: &mut Part, k: usize, a: usize, b: usize| -> u32 {
        *point.entry((k, a, b)).or_insert_with(|| {
            part.points.push(pos(k, a, b));
            part.points.len() as u32 - 1
        })
    };
    for k in 1..=stations {
        for (i, &((a0, b0), face)) in ring.iter().enumerate() {
            let (a1, b1) = ring[(i + 1) % ring.len()].0;
            let corners = [(k - 1, a0, b0), (k - 1, a1, b1), (k, a1, b1), (k, a0, b0)];
            let poly = corners.map(|(kk, a, b)| add(part, kk, a, b)).to_vec();
            let uvs = corners.map(|(kk, a, b)| apart(face, uv(face, kk, a, b)));
            part.push_poly_uv(poly, &uvs, piece, CHART_SWEPT);
        }
    }
    for a in 0..na {
        for b in 0..nb {
            let corners = [(a, b), (a + 1, b), (a + 1, b + 1), (a, b + 1)];
            let poly = corners.map(|(a, b)| add(part, stations, a, b)).to_vec();
            let uvs = corners.map(|(a, b)| apart(Face::Cap, uv(Face::Cap, stations, a, b)));
            part.push_poly_uv(poly, &uvs, piece, CHART_SWEPT);
        }
    }
}

/// Angles for `n` rays with flat-sided windows around each of
/// `centres` (each on a ray): the window's edge rays sit at ± `half(i)`
/// for station `i`, the rays inside it are spread evenly, and the rays
/// between two windows too. Returns the angles per ray and station and,
/// per window, its first ray and its width in rays. `typical` is the
/// half width (radians) that sets how many rays a window holds.
pub fn window_angles(
    n: usize,
    centres: &[usize],
    stations: usize,
    typical: f64,
    half: &dyn Fn(usize) -> f64,
) -> (Vec<Vec<f64>>, Vec<(usize, usize)>) {
    use std::f64::consts::PI;
    let step = 2. * PI / n as f64;
    let gap = n / centres.len();
    // Rays from the centre to the window's edge: about typical / step, at
    // least 1, leaving at least one ray between windows.
    let k = ((typical / step).round() as usize).clamp(1, (gap.saturating_sub(1) / 2).max(1));
    let mut angles = vec![vec![0.; stations]; n];
    #[allow(clippy::needless_range_loop)] // `i` is the inner index
    for i in 0..stations {
        let h = half(i);
        for (w, &c) in centres.iter().enumerate() {
            let next =
                centres[(w + 1) % centres.len()] + if w + 1 == centres.len() { n } else { 0 };
            let a0 = c as f64 * step;
            let a1 = next as f64 * step;
            // Inside the window.
            for j in 0..=k {
                angles[(c + j) % n][i] = a0 + h * j as f64 / k as f64;
                angles[(c + n - j) % n][i] = a0 - h * j as f64 / k as f64;
            }
            // Between this window's edge and the next one's.
            let (r0, r1) = (c + k, next - k);
            for j in r0..=r1 {
                let t = (j - r0) as f64 / (r1 - r0).max(1) as f64;
                angles[j % n][i] = (a0 + h) + t * ((a1 - h) - (a0 + h));
            }
        }
    }
    let windows = centres.iter().map(|&c| ((c + n - k) % n, 2 * k)).collect();
    (angles, windows)
}
