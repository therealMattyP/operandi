//! Clean quad topology for the Screw op (`meshop_screw.rs`): ring to ring
//! strips, bands that halve a ring's point count with quads only, and the
//! disc fill that closes a ring with concentric halving bands and a grid
//! patch instead of an n-gon or a triangle fan.
//!
//! Polygons come out in any winding: the part is oriented as a whole
//! afterwards ([`orient_consistently`]).
use crate::screw_parts::Part;
use std::collections::{HashMap, VecDeque};

/// How a flat or nearly flat opening is closed (the op's Caps value).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapFill {
    /// Concentric halving bands and a grid patch: quads only.
    Quads,
    /// One polygon (flat openings only; a curved one gets a fan).
    NGon,
    /// Triangles around a centre point.
    Fan,
}

/// Rings with fewer points than this are closed with the grid patch
/// straight away; larger ones are halved first.
const GRID_RING_MAX: usize = 24;

/// How far inside its neighbours' chord a halving band's middle coarse
/// point sits, as a share of the chord's distance from the axis.
const CHORD_DIP: f64 = 0.97;

/// Quads between two closed rings of the same count, point i to point i.
pub fn ring_quads(a: &[u32], b: &[u32]) -> Vec<Vec<u32>> {
    let n = a.len();
    (0..n)
        .map(|j| {
            let j1 = (j + 1) % n;
            vec![a[j], a[j1], b[j1], b[j]]
        })
        .collect()
}

/// Quads joining a closed ring `coarse` (c points, c even) to `fine` (2c
/// points, `fine[2t]` beside `coarse[t]`), through `mids` (c / 2 points,
/// `mids[t]` between `fine[4t + 2]` and `coarse[2t + 1]`). Four quads per
/// two coarse edges, no triangles.
pub fn halving_band(coarse: &[u32], fine: &[u32], mids: &[u32]) -> Vec<Vec<u32>> {
    let c = coarse.len();
    let f = |i: usize| fine[i % fine.len()];
    let k = |i: usize| coarse[i % c];
    let mut out = Vec::with_capacity(2 * c);
    for (t, &m) in mids.iter().enumerate() {
        let (c0, c1, c2) = (k(2 * t), k(2 * t + 1), k(2 * t + 2));
        let (f0, f1, f2, f3, f4) = (
            f(4 * t),
            f(4 * t + 1),
            f(4 * t + 2),
            f(4 * t + 3),
            f(4 * t + 4),
        );
        out.push(vec![f0, f1, m, c0]);
        out.push(vec![f1, f2, f3, m]);
        out.push(vec![f3, f4, c2, m]);
        out.push(vec![c0, m, c2, c1]);
    }
    out
}

fn add_point(part: &mut Part, p: [f64; 3]) -> u32 {
    part.points.push(p);
    part.points.len() as u32 - 1
}

/// A ring like `ring`, scaled towards the axis by `f`, on the surface
/// `y_of_r`.
fn scaled_ring(part: &mut Part, ring: &[u32], f: f64, y_of_r: &dyn Fn(f64) -> f64) -> Vec<u32> {
    ring.iter()
        .map(|&v| {
            let p = part.points[v as usize];
            let (x, z) = (p[0] * f, p[2] * f);
            add_point(part, [x, y_of_r(x.hypot(z)), z])
        })
        .collect()
}

/// Closes the ring `ring` (in angle order around the Y axis) on the
/// surface y = `y_of_r(r)`. Returns the new polygons; their points are
/// added to `part`. `support` adds a SubD support ring just inside.
pub fn disc_fill(
    part: &mut Part,
    ring: &[u32],
    y_of_r: &dyn Fn(f64) -> f64,
    fill: CapFill,
    support: bool,
    flat: bool,
) -> Vec<Vec<u32>> {
    let mut polys = Vec::new();
    if ring.len() < 3 {
        return polys;
    }
    match fill {
        CapFill::NGon if flat && !support => {
            polys.push(ring.to_vec());
            return polys;
        }
        CapFill::NGon | CapFill::Fan => {
            fan(part, ring, y_of_r, &mut polys);
            return polys;
        }
        CapFill::Quads => {}
    }
    let mut cur = ring.to_vec();
    if support {
        let inner = scaled_ring(part, &cur, 0.94, y_of_r);
        polys.extend(ring_quads(&cur, &inner));
        cur = inner;
    }
    // Halve only to a ring whose grid corners can sit on undipped points
    // (a multiple of 4, so `grid_sides` comes out even).
    while cur.len() > GRID_RING_MAX && cur.len().is_multiple_of(8) {
        let (next, band) = halve_inwards(part, &cur, y_of_r);
        polys.extend(band);
        cur = next;
    }
    if cur.len().is_multiple_of(2) && cur.len() >= 4 {
        grid_patch(part, &cur, y_of_r, &mut polys);
    } else {
        fan(part, &cur, y_of_r, &mut polys);
    }
    polys
}

fn fan(part: &mut Part, ring: &[u32], y_of_r: &dyn Fn(f64) -> f64, polys: &mut Vec<Vec<u32>>) {
    let c = add_point(part, [0., y_of_r(0.), 0.]);
    for j in 0..ring.len() {
        polys.push(vec![ring[j], ring[(j + 1) % ring.len()], c]);
    }
}

/// One halving band towards the axis: the next ring has half the points
/// and sits about two edge lengths further in.
fn halve_inwards(
    part: &mut Part,
    ring: &[u32],
    y_of_r: &dyn Fn(f64) -> f64,
) -> (Vec<u32>, Vec<Vec<u32>>) {
    let n = ring.len();
    let step = (2. * 2. * std::f64::consts::PI / n as f64).min(0.45);
    let f_out = 1. - step;
    // Every other coarse point sits a little inside the chord of its two
    // neighbours, so the band's middle quads stay convex (on the circle
    // they would fold over at that point).
    let dip = (4. * std::f64::consts::PI / n as f64).cos() * CHORD_DIP;
    let coarse: Vec<u32> = (0..n / 2)
        .map(|t| {
            let f = if t % 2 == 1 { f_out * dip } else { f_out };
            scaled_ring(part, &[ring[2 * t]], f, y_of_r)[0]
        })
        .collect();
    let mid_src: Vec<u32> = (0..n / 4).map(|t| ring[4 * t + 2]).collect();
    let mids = scaled_ring(part, &mid_src, 1. - 0.5 * step, y_of_r);
    (coarse.clone(), halving_band(&coarse, ring, &mids))
}

/// The grid patch's side lengths for a ring of `n` points (n even): as
/// square as it gets, both even when n is a multiple of 4 so the corners
/// fall on even ring points (a halving band dips the odd ones).
fn grid_sides(n: usize) -> (usize, usize) {
    let half = n / 2;
    let mut a = (half / 2).max(1);
    if n.is_multiple_of(4) && a % 2 == 1 {
        a -= 1;
    }
    let a = a.max(1);
    (a, half - a)
}

/// An a × b grid patch whose border is the ring (2a + 2b points), shaped
/// by a Coons patch and relaxed a little.
fn grid_patch(
    part: &mut Part,
    ring: &[u32],
    y_of_r: &dyn Fn(f64) -> f64,
    polys: &mut Vec<Vec<u32>>,
) {
    let n = ring.len();
    let (ka, kb) = grid_sides(n);
    // Corners near 45°, 135° ... when the ring starts at 0°, on an even
    // ring point.
    let o = (ka / 2) & !1;
    let at = |i: usize| ring[(o + i) % n];
    // Border ids of the (ka + 1) × (kb + 1) grid, by (a, b).
    let border = |a: usize, b: usize| -> Option<u32> {
        if b == 0 {
            Some(at(a))
        } else if a == ka {
            Some(at(ka + b))
        } else if b == kb {
            Some(at(ka + kb + (ka - a)))
        } else if a == 0 {
            Some(at(2 * ka + kb + (kb - b)))
        } else {
            None
        }
    };
    let pos = |part: &Part, v: u32| {
        let p = part.points[v as usize];
        (p[0], p[2])
    };
    let mut xz = vec![vec![(0., 0.); kb + 1]; ka + 1];
    for (a, col) in xz.iter_mut().enumerate() {
        for (b, cell) in col.iter_mut().enumerate() {
            if let Some(v) = border(a, b) {
                *cell = pos(part, v);
            }
        }
    }
    let lerp =
        |p: (f64, f64), q: (f64, f64), t: f64| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
    let snapshot = xz.clone();
    for a in 1..ka {
        for b in 1..kb {
            let (u, v) = (a as f64 / ka as f64, b as f64 / kb as f64);
            let side = |c: usize| {
                let ub = lerp(snapshot[a][0], snapshot[a][kb], v);
                let vb = lerp(snapshot[0][b], snapshot[ka][b], u);
                let corners = lerp(
                    lerp(snapshot[0][0], snapshot[ka][0], u),
                    lerp(snapshot[0][kb], snapshot[ka][kb], u),
                    v,
                );
                [ub, vb, corners][c]
            };
            let (s0, s1, s2) = (side(0), side(1), side(2));
            xz[a][b] = (s0.0 + s1.0 - s2.0, s0.1 + s1.1 - s2.1);
        }
    }
    for _ in 0..4 {
        let prev = xz.clone();
        for a in 1..ka {
            for b in 1..kb {
                let s = [
                    prev[a - 1][b],
                    prev[a + 1][b],
                    prev[a][b - 1],
                    prev[a][b + 1],
                ];
                let m = s.iter().fold((0., 0.), |acc, p| (acc.0 + p.0, acc.1 + p.1));
                xz[a][b] = (
                    0.5 * prev[a][b].0 + 0.125 * m.0,
                    0.5 * prev[a][b].1 + 0.125 * m.1,
                );
            }
        }
    }
    let mut ids = vec![vec![0u32; kb + 1]; ka + 1];
    for a in 0..=ka {
        for b in 0..=kb {
            ids[a][b] = match border(a, b) {
                Some(v) => v,
                None => {
                    let (x, z) = xz[a][b];
                    add_point(part, [x, y_of_r(x.hypot(z)), z])
                }
            };
        }
    }
    for a in 0..ka {
        for b in 0..kb {
            polys.push(vec![
                ids[a][b],
                ids[a + 1][b],
                ids[a + 1][b + 1],
                ids[a][b + 1],
            ]);
        }
    }
}

/// Gives every polygon of each connected shell the winding of its first
/// polygon, then turns closed shells whose volume comes out negative.
/// Open shells (markings) keep the winding of their first polygon.
pub fn orient_consistently(part: &mut Part) {
    let np = part.polys.len();
    let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, poly) in part.polys.iter().enumerate() {
        for e in 0..poly.len() {
            let (a, b) = (poly[e], poly[(e + 1) % poly.len()]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let forward = |poly: &[u32], a: u32, b: u32| {
        (0..poly.len()).any(|e| poly[e] == a && poly[(e + 1) % poly.len()] == b)
    };
    let mut seen = vec![false; np];
    for seed in 0..np {
        if seen[seed] {
            continue;
        }
        seen[seed] = true;
        let mut shell = vec![seed];
        let mut queue = VecDeque::from([seed]);
        let mut closed = true;
        while let Some(i) = queue.pop_front() {
            let poly = part.polys[i].clone();
            for e in 0..poly.len() {
                let (a, b) = (poly[e], poly[(e + 1) % poly.len()]);
                let users = &edges[&(a.min(b), a.max(b))];
                if users.len() != 2 {
                    closed = false;
                    continue;
                }
                let o = if users[0] == i { users[1] } else { users[0] };
                if seen[o] {
                    continue;
                }
                seen[o] = true;
                if forward(&part.polys[o], a, b) {
                    part.polys[o].reverse();
                    part.poly_uvs[o].reverse();
                }
                shell.push(o);
                queue.push_back(o);
            }
        }
        if closed && shell_volume(part, &shell) < 0. {
            for &i in &shell {
                part.polys[i].reverse();
                part.poly_uvs[i].reverse();
            }
        }
    }
}

fn shell_volume(part: &Part, shell: &[usize]) -> f64 {
    let mut v = 0.;
    for &i in shell {
        let poly = &part.polys[i];
        let p0 = part.points[poly[0] as usize];
        for t in 1..poly.len() - 1 {
            let (a, b) = (
                part.points[poly[t] as usize],
                part.points[poly[t + 1] as usize],
            );
            v += p0[0] * (a[1] * b[2] - a[2] * b[1]) - p0[1] * (a[0] * b[2] - a[2] * b[0])
                + p0[2] * (a[0] * b[1] - a[1] * b[0]);
        }
    }
    v / 6.
}

/// Quads between neighbouring rays of a turned part (`rays[j]` holds the
/// point ids of ray j's stations, `s[j]` their profile lengths for the
/// UVs). Repeated corners drop out. `closed_profile`: the last station
/// joins the first (a washer's cross-section). `tag` gives the piece and
/// chart group of the quads between station i and i + 1.
pub fn grid_quads(
    part: &mut Part,
    rays: &[Vec<u32>],
    s: &[Vec<f64>],
    closed_profile: bool,
    tag: &dyn Fn(usize) -> (crate::screw_parts::Piece, u16),
) {
    let m = rays.len();
    let l = rays[0].len();
    let last = if closed_profile { l } else { l - 1 };
    for j in 0..m {
        let j1 = (j + 1) % m;
        for i in 0..last {
            let i1 = (i + 1) % l;
            // A closed profile's last row runs on past its full length.
            let s_of = |jj: usize, ii: usize, wrap: bool| {
                if wrap {
                    s[jj][l - 1] + seg_len(part, rays[jj][l - 1], rays[jj][0])
                } else {
                    s[jj][ii]
                }
            };
            let wrap = closed_profile && i1 == 0;
            let quad = [
                (rays[j][i], s_of(j, i, false)),
                (rays[j1][i], s_of(j1, i, false)),
                (rays[j1][i1], s_of(j1, i1, wrap)),
                (rays[j][i1], s_of(j, i1, wrap)),
            ];
            let Some(corners) = crate::screw_parts::clean_quad(&quad) else {
                continue;
            };
            let ids = corners.iter().map(|c| c.0).collect();
            let hints: Vec<f64> = corners.iter().map(|c| c.1).collect();
            let (piece, chart) = tag(i);
            part.push_poly(ids, Some(&hints), piece, chart);
        }
    }
}

fn seg_len(part: &Part, a: u32, b: u32) -> f64 {
    let (p, q) = (part.points[a as usize], part.points[b as usize]);
    (p[1] - q[1]).hypot(p[0].hypot(p[2]) - q[0].hypot(q[2]))
}

/// Each station's length along its ray (in the r–y plane), for the UVs.
pub fn ray_lengths(stations: &[(f64, f64)]) -> Vec<f64> {
    let mut out = Vec::with_capacity(stations.len());
    let mut s = 0.;
    for (i, p) in stations.iter().enumerate() {
        if i > 0 {
            let q = stations[i - 1];
            s += (p.0 - q.0).hypot(p.1 - q.1);
        }
        out.push(s);
    }
    out
}

/// Edges shorter than this (metres) are slivers where two builders meet,
/// such as the helix running out onto a flat end ring.
const TINY_EDGE: f64 = 1e-7;

/// Welds the two ends of every edge shorter than [`TINY_EDGE`], drops the
/// polygons that collapse to fewer than three points, and removes points
/// no polygon uses any more. Runs before the UVs are made.
pub fn collapse_tiny_edges(part: &mut Part) {
    let mut root: Vec<u32> = (0..part.points.len() as u32).collect();
    fn find(root: &mut [u32], mut v: u32) -> u32 {
        while root[v as usize] != v {
            root[v as usize] = root[root[v as usize] as usize];
            v = root[v as usize];
        }
        v
    }
    let mut welded = false;
    for poly in &part.polys {
        for e in 0..poly.len() {
            let (a, b) = (poly[e], poly[(e + 1) % poly.len()]);
            let (pa, pb) = (part.points[a as usize], part.points[b as usize]);
            let d2: f64 = (0..3).map(|k| (pa[k] - pb[k]).powi(2)).sum();
            if a != b && d2 < TINY_EDGE * TINY_EDGE {
                let (ra, rb) = (find(&mut root, a), find(&mut root, b));
                root[ra.max(rb) as usize] = ra.min(rb);
                welded = true;
            }
        }
    }
    if !welded {
        return;
    }
    let mut keep = Vec::with_capacity(part.polys.len());
    for (poly, hints) in part.polys.iter_mut().zip(part.poly_uvs.iter_mut()) {
        let mut out: Vec<u32> = Vec::with_capacity(poly.len());
        let mut out_hints = Vec::with_capacity(poly.len());
        for (&v, &h) in poly.iter().zip(hints.iter()) {
            let r = find(&mut root, v);
            if out.last() != Some(&r) {
                out.push(r);
                out_hints.push(h);
            }
        }
        while out.len() > 1 && out.first() == out.last() {
            out.pop();
            out_hints.pop();
        }
        keep.push(out.len() >= 3);
        *poly = out;
        *hints = out_hints;
    }
    retain_polys(part, &keep);
    drop_unused_points(part);
}

/// Keeps the polygons (and their per-polygon data) marked in `keep`.
pub fn retain_polys(part: &mut Part, keep: &[bool]) {
    fn retain<T>(list: &mut Vec<T>, keep: &[bool]) {
        let mut it = keep.iter();
        list.retain(|_| *it.next().unwrap_or(&true));
    }
    retain(&mut part.polys, keep);
    retain(&mut part.poly_uvs, keep);
    retain(&mut part.piece, keep);
    retain(&mut part.chart, keep);
}

/// Removes points no polygon uses, keeping the others in their order.
fn drop_unused_points(part: &mut Part) {
    let mut used = vec![false; part.points.len()];
    part.polys
        .iter()
        .flatten()
        .for_each(|&v| used[v as usize] = true);
    let mut new_id = vec![u32::MAX; part.points.len()];
    let mut next = 0;
    for (id, &u) in new_id.iter_mut().zip(&used) {
        if u {
            *id = next;
            next += 1;
        }
    }
    let mut i = 0;
    part.points.retain(|_| (used[i], i += 1).0);
    part.polys
        .iter_mut()
        .flatten()
        .for_each(|v| *v = new_id[*v as usize]);
}
