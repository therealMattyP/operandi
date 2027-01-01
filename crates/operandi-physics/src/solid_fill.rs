//! Fills a closed triangle surface with tetrahedra for a solid soft body
//! (`solid.rs`). Operandi's own code.
//!
//! Points on a regular grid `cell` apart that lie inside the surface (an
//! odd number of crossings along +X) and at least half a cell from it are
//! added to the surface's own points, and all of them are joined by a
//! Delaunay tetrahedralization (Bowyer 1981, Watson 1981: each point
//! carves out the tetrahedra whose circumsphere holds it and fans the
//! hole's faces to itself). Tetrahedra outside the surface (across a
//! concave part) and flat slivers are dropped. The surface's points stay
//! corners, so the mesh moves with the tetrahedra directly, without being
//! embedded. Grid points are jittered a little (for the tetrahedralization
//! only), because a regular grid has many points on one sphere.
//!
//! The same input gives the same tetrahedra on every machine: the jitter
//! comes from the point's index, and everything runs in order.

use std::collections::HashMap;

use crate::cloth::ClothDesc;
use crate::error::{PhysicsError, Result};
use crate::solid::SolidDesc;

/// Far more interior points than this would make a solid too slow to
/// simulate; the cell is too small for the body.
pub(crate) const MAX_INTERIOR: usize = 200_000;
/// Interior points keep at least this share of a cell from the surface:
/// nearer, the tetrahedra between them and the surface are slivers.
const SURFACE_GAP: f64 = 0.5;
/// Jitter of the points for the tetrahedralization, a share of the cell.
const JITTER: f64 = 1.0e-3;
/// Tetrahedra flatter than this (volume against a regular tetrahedron of
/// the same mean edge, 1 is regular) are dropped: their elasticity would
/// be all but infinitely stiff one way.
const MIN_QUALITY: f64 = 1.0e-3;
/// Steps a point-location walk may take before a search instead.
const WALK_STEPS: usize = 100_000;
const NONE: usize = usize::MAX;
/// The inside test's nudge in Y and Z, a share of the cell: irrational
/// ratios, so no mesh drawn on a grid lines up with it.
const NUDGE: (f64, f64) = (1.0e-6 * 0.618_033_988_7, 1.0e-6 * 0.414_213_562_4);

/// Fills the cloth `desc` with `solid`: its interior points appended to
/// the cloth's points and its tetrahedra made (or taken as set), a
/// cage's pins added to the cloth's.
pub(crate) fn fill_cloth(desc: &mut ClothDesc, solid: &mut SolidDesc) -> Result<()> {
    let id = desc.id.0;
    if solid.tets.is_empty() {
        if !crate::cloth_hold::closed(&desc.triangles) {
            return Err(PhysicsError::InvalidSetup(format!(
                "cloth {id}: a solid needs a closed mesh"
            )));
        }
        let made = if solid.cage {
            cage(&desc.points, &desc.triangles, solid.cell)
        } else {
            fill(&desc.points, &desc.triangles, solid.cell)
        };
        let mut made = made.map_err(|e| PhysicsError::InvalidSetup(format!("cloth {id}: {e}")))?;
        if solid.cage {
            made.pinned = cage_pins(&desc.points, &made, &desc.pinned);
        }
        solid.interior = made.interior;
        solid.tets = made.tets;
        // A cage holds more than the body: it weighs what the body would.
        solid.density *= made.mass_share;
        desc.pinned.extend(made.pinned);
        desc.pinned.sort_unstable();
        desc.pinned.dedup();
    }
    if solid.tets.is_empty() {
        return Err(PhysicsError::InvalidSetup(format!(
            "cloth {id}: the solid has no room for a tetrahedron"
        )));
    }
    desc.points.extend(std::mem::take(&mut solid.interior));
    Ok(())
}

/// What filling a surface gives: interior points after the surface's, and
/// tetrahedra over both.
pub(crate) struct Fill {
    pub interior: Vec<[f32; 3]>,
    pub tets: Vec<[u32; 4]>,
    /// The share of the tetrahedra's volume the body fills (1 for a fill,
    /// less for a cage), to keep the body's own weight.
    pub mass_share: f32,
    /// More points to pin: a cage's corners round pinned surface points.
    pub pinned: Vec<u32>,
}

/// Fills the closed surface `triangles` over `points` at about `cell`.
pub(crate) fn fill(
    points: &[[f32; 3]],
    triangles: &[[u32; 3]],
    cell: f32,
) -> std::result::Result<Fill, String> {
    let surface: Vec<D3> = points.iter().map(|p| D3::of(*p)).collect();
    let cell = f64::from(cell);
    let inside = Inside::new(&surface, triangles, cell);
    let interior = interior_points(&surface, &inside, cell)?;
    let all: Vec<D3> = surface.iter().chain(&interior).copied().collect();
    let jittered: Vec<D3> = (all.iter().enumerate())
        .map(|(i, p)| *p + jitter(i) * (JITTER * cell))
        .collect();
    let tets = delaunay(&jittered);
    let n = surface.len();
    let kept: Vec<[usize; 4]> = (tets.into_iter())
        .filter(|t| good_shape(&all, t))
        .filter(|t| t.iter().all(|&v| v >= n) || inside.contains(centroid(&all, t)))
        .collect();
    Ok(compact(n, &interior, kept))
}

/// A cage round the closed surface `triangles` over `points`: cubes
/// `cell` apart whose middle is inside it or within half a cube's
/// diagonal of it, each split into six tetrahedra along its main diagonal
/// (Kuhn's split, so neighbours share faces). The surface's points are in
/// no tetrahedron: they ride in the one holding them (`solid_tets.rs`).
/// `pinned` are the surface's pinned points: the corners of their cubes
/// are pinned too.
pub(crate) fn cage(
    points: &[[f32; 3]],
    triangles: &[[u32; 3]],
    cell: f32,
) -> std::result::Result<Fill, String> {
    let surface: Vec<D3> = points.iter().map(|p| D3::of(*p)).collect();
    let cell = f64::from(cell);
    let inside = Inside::new(&surface, triangles, cell);
    let (lo, hi) = bounds(&surface);
    // An even number of cubes each way: with every other one mirrored, the
    // cage of a symmetric body is then symmetric too.
    let count = |a: f64, b: f64| {
        let cubes = ((b - a) / cell).ceil().max(1.0) as i64 + 2;
        cubes + cubes % 2
    };
    let dims = [count(lo.x, hi.x), count(lo.y, hi.y), count(lo.z, hi.z)];
    if dims.iter().product::<i64>() > 8 * MAX_INTERIOR as i64 {
        return Err("the cage's cubes are too small for this body".into());
    }
    let span = |d: i64| d as f64 * cell;
    let start = D3::new(
        0.5 * (lo.x + hi.x - span(dims[0])),
        0.5 * (lo.y + hi.y - span(dims[1])),
        0.5 * (lo.z + hi.z - span(dims[2])),
    );
    let corner = |c: [i64; 3]| start + D3::new(c[0] as f64, c[1] as f64, c[2] as f64) * cell;
    let reach = 0.5 * 3f64.sqrt() * cell;
    let n = points.len();
    let mut index: HashMap<[i64; 3], u32> = HashMap::new();
    let mut interior = Vec::new();
    let mut tets = Vec::new();
    let mut node = |c: [i64; 3], interior: &mut Vec<[f32; 3]>| -> u32 {
        *index.entry(c).or_insert_with(|| {
            interior.push(corner(c).to_f32());
            (n + interior.len() - 1) as u32
        })
    };
    let mut cubes = 0usize;
    for k in 0..dims[2] {
        for j in 0..dims[1] {
            for i in 0..dims[0] {
                let mid = corner([i, j, k]) + D3::splat(0.5 * cell);
                if !inside.contains(mid) && inside.farther_than(mid, reach) {
                    continue;
                }
                cubes += 1;
                for path in KUHN {
                    // Every other cube is mirrored. With all diagonals
                    // the same way the body would give more to one side.
                    let odd = [i & 1, j & 1, k & 1];
                    let mut c = [i + odd[0], j + odd[1], k + odd[2]];
                    let mut tet = [node(c, &mut interior); 4];
                    for (step, &axis) in path.iter().enumerate() {
                        c[axis] += 1 - 2 * odd[axis];
                        tet[step + 1] = node(c, &mut interior);
                    }
                    tets.push(tet);
                }
            }
        }
    }
    if interior.len() > MAX_INTERIOR {
        return Err("the cage's cubes are too small for this body".into());
    }
    let body = signed_volume(&surface, triangles).abs();
    let caged = cubes as f64 * cell * cell * cell;
    let mass_share = if caged > 0.0 {
        (body / caged).min(1.0)
    } else {
        1.0
    };
    Ok(Fill {
        interior,
        tets,
        mass_share: mass_share as f32,
        pinned: Vec::new(),
    })
}

/// The six paths from one corner of a cube to the opposite one, one axis
/// at a time: Kuhn's six tetrahedra.
const KUHN: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

fn signed_volume(p: &[D3], triangles: &[[u32; 3]]) -> f64 {
    (triangles.iter())
        .map(|t| {
            let [a, b, c] = t.map(|v| p[v as usize]);
            a.dot(b.cross(c))
        })
        .sum::<f64>()
        / 6.0
}

/// The corners of the cage tetrahedra holding each pinned point (the
/// cage's nodes are pinned with them, so the body hangs where it is
/// pinned).
fn cage_pins(points: &[[f32; 3]], fill: &Fill, pinned: &[u32]) -> Vec<u32> {
    let all: Vec<D3> = (points.iter().chain(&fill.interior))
        .map(|p| D3::of(*p))
        .collect();
    let mut out = Vec::new();
    for &p in pinned {
        let q = all[p as usize];
        let holding = fill.tets.iter().find(|t| holds_point(&all, t, q));
        if let Some(t) = holding {
            out.extend_from_slice(t);
        }
    }
    out
}

/// Whether `q` is in tetrahedron `t` (on its faces counts).
fn holds_point(p: &[D3], t: &[u32; 4], q: D3) -> bool {
    let [a, b, c, d] = t.map(|v| p[v as usize]);
    let total = orient(a, b, c, d);
    let parts = [
        orient(q, b, c, d),
        orient(a, q, c, d),
        orient(a, b, q, d),
        orient(a, b, c, q),
    ];
    let eps = 1.0e-9 * total.abs();
    parts.iter().all(|&w| w * total.signum() >= -eps)
}

/// Keeps only the interior points some tetrahedron uses, renumbered.
fn compact(n: usize, interior: &[D3], tets: Vec<[usize; 4]>) -> Fill {
    let mut index = vec![NONE; interior.len()];
    let mut out = Vec::new();
    let mut renumber = |v: usize| -> u32 {
        if v < n {
            return v as u32;
        }
        if index[v - n] == NONE {
            index[v - n] = n + out.len();
            out.push(interior[v - n].to_f32());
        }
        index[v - n] as u32
    };
    let tets = (tets.iter()).map(|t| t.map(&mut renumber)).collect();
    Fill {
        interior: out,
        tets,
        mass_share: 1.0,
        pinned: Vec::new(),
    }
}

/// The grid points inside the surface and away from it.
fn interior_points(
    surface: &[D3],
    inside: &Inside,
    cell: f64,
) -> std::result::Result<Vec<D3>, String> {
    let (lo, hi) = bounds(surface);
    let count = |a: f64, b: f64| ((b - a) / cell).floor().max(0.0) as usize + 1;
    let dims = [count(lo.x, hi.x), count(lo.y, hi.y), count(lo.z, hi.z)];
    if dims.iter().product::<usize>() > 8 * MAX_INTERIOR {
        return Err("the tetrahedra are too small for this body".into());
    }
    // Centred in the box, so a symmetric body gets a symmetric grid.
    let span = |d: usize| (d - 1) as f64 * cell;
    let start = D3::new(
        0.5 * (lo.x + hi.x - span(dims[0])),
        0.5 * (lo.y + hi.y - span(dims[1])),
        0.5 * (lo.z + hi.z - span(dims[2])),
    );
    let mut out = Vec::new();
    for k in 0..dims[2] {
        for j in 0..dims[1] {
            for i in 0..dims[0] {
                let p = start + D3::new(i as f64, j as f64, k as f64) * cell;
                if inside.contains(p) && inside.farther_than(p, SURFACE_GAP * cell) {
                    out.push(p);
                }
            }
        }
    }
    if out.len() > MAX_INTERIOR {
        return Err("the tetrahedra are too small for this body".into());
    }
    Ok(out)
}

/// Whether a tetrahedron is solid enough to keep.
fn good_shape(p: &[D3], t: &[usize; 4]) -> bool {
    let [a, b, c, d] = t.map(|v| p[v]);
    let volume = (b - a).dot((c - a).cross(d - a)).abs() / 6.0;
    let edges = [b - a, c - a, d - a, c - b, d - b, d - c];
    let mean = edges.iter().map(|e| e.length()).sum::<f64>() / 6.0;
    // A regular tetrahedron of edge l has volume l³ / (6√2).
    let regular = mean.powi(3) / (6.0 * std::f64::consts::SQRT_2);
    regular > 0.0 && volume / regular >= MIN_QUALITY
}

fn centroid(p: &[D3], t: &[usize; 4]) -> D3 {
    (p[t[0]] + p[t[1]] + p[t[2]] + p[t[3]]) * 0.25
}

fn bounds(p: &[D3]) -> (D3, D3) {
    let mut lo = D3::splat(f64::INFINITY);
    let mut hi = D3::splat(f64::NEG_INFINITY);
    for q in p {
        lo = lo.min(*q);
        hi = hi.max(*q);
    }
    (lo, hi)
}

/// A small, fixed offset in the unit cube for point `i`.
fn jitter(i: usize) -> D3 {
    let h = |salt: u64| {
        let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt;
        x ^= x >> 31;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 29;
        (x >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    };
    D3::new(h(1), h(2), h(3))
}

/// Inside and near tests against a closed surface, with its triangles in
/// buckets: columns along X for the crossings, cells for distances.
struct Inside<'a> {
    p: &'a [D3],
    tris: &'a [[u32; 3]],
    lo: D3,
    cell: f64,
    columns: HashMap<(i64, i64), Vec<u32>>,
    cells: HashMap<(i64, i64, i64), Vec<u32>>,
}

impl<'a> Inside<'a> {
    fn new(p: &'a [D3], tris: &'a [[u32; 3]], cell: f64) -> Inside<'a> {
        let (lo, _) = bounds(p);
        let mut me = Inside {
            p,
            tris,
            lo,
            cell,
            columns: HashMap::new(),
            cells: HashMap::new(),
        };
        for (t, tri) in tris.iter().enumerate() {
            let (a, b) = bounds(&tri.map(|v| p[v as usize]));
            let (a, b) = (me.key(a), me.key(b));
            for z in a.2..=b.2 {
                for y in a.1..=b.1 {
                    me.columns.entry((y, z)).or_default().push(t as u32);
                    for x in a.0..=b.0 {
                        me.cells.entry((x, y, z)).or_default().push(t as u32);
                    }
                }
            }
        }
        me
    }

    fn key(&self, q: D3) -> (i64, i64, i64) {
        let k = |v: f64, o: f64| ((v - o) / self.cell).floor() as i64;
        (k(q.x, self.lo.x), k(q.y, self.lo.y), k(q.z, self.lo.z))
    }

    /// Whether `q` is inside: the surface crosses the ray from it along
    /// +X an odd number of times. The ray is nudged off `q` by a tiny,
    /// fixed amount in Y and Z, so it never runs exactly through a corner
    /// or an edge of a mesh on round numbers.
    fn contains(&self, q: D3) -> bool {
        let q = q + D3::new(0.0, NUDGE.0, NUDGE.1) * self.cell;
        let (_, y, z) = self.key(q);
        let Some(near) = self.columns.get(&(y, z)) else {
            return false;
        };
        let crossings = (near.iter())
            .filter(|&&t| self.crosses(q, self.tris[t as usize]))
            .count();
        crossings % 2 == 1
    }

    /// Whether the ray from `q` along +X passes through triangle `tri`.
    fn crosses(&self, q: D3, tri: [u32; 3]) -> bool {
        let [a, b, c] = tri.map(|v| self.p[v as usize] - q);
        // Signed areas in YZ of the ray's foot against each edge.
        let edge = |u: D3, v: D3| u.y * v.z - u.z * v.y;
        let (wa, wb, wc) = (edge(b, c), edge(c, a), edge(a, b));
        let all_pos = wa > 0.0 && wb > 0.0 && wc > 0.0;
        let all_neg = wa < 0.0 && wb < 0.0 && wc < 0.0;
        if !(all_pos || all_neg) {
            return false;
        }
        let x = (wa * a.x + wb * b.x + wc * c.x) / (wa + wb + wc);
        x > 0.0
    }

    /// Whether every triangle is more than `gap` from `q`.
    fn farther_than(&self, q: D3, gap: f64) -> bool {
        let reach = (gap / self.cell).ceil() as i64;
        let (x, y, z) = self.key(q);
        for dz in -reach..=reach {
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let Some(near) = self.cells.get(&(x + dx, y + dy, z + dz)) else {
                        continue;
                    };
                    for &t in near {
                        let [a, b, c] = self.tris[t as usize].map(|v| self.p[v as usize]);
                        if (closest_on_triangle(q, a, b, c) - q).length() <= gap {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

/// The point of triangle `abc` closest to `p` (Ericson, "Real-Time
/// Collision Detection", 5.1.5).
fn closest_on_triangle(p: D3, a: D3, b: D3, c: D3) -> D3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// One tetrahedron of the tetrahedralization: its corners, the one
/// across each face (face `k` is opposite corner `k`) and its
/// circumsphere.
#[derive(Clone)]
struct Tet {
    v: [usize; 4],
    nb: [usize; 4],
    centre: D3,
    radius2: f64,
    alive: bool,
}

/// The Delaunay tetrahedra of `p` (Bowyer-Watson), as point indices.
fn delaunay(p: &[D3]) -> Vec<[usize; 4]> {
    let n = p.len();
    let (lo, hi) = bounds(p);
    let mid = (lo + hi) * 0.5;
    let size = 10.0 * (hi - lo).length().max(1.0e-6);
    let mut pts = p.to_vec();
    for s in [
        D3::new(1.0, 1.0, 1.0),
        D3::new(-1.0, -1.0, 1.0),
        D3::new(-1.0, 1.0, -1.0),
        D3::new(1.0, -1.0, -1.0),
    ] {
        pts.push(mid + s * size);
    }
    let mut tets = vec![make_tet(&pts, [n, n + 1, n + 2, n + 3], [NONE; 4])];
    let mut last = 0;
    let mut stamp = vec![0usize; 1];
    for i in 0..n {
        let start = locate(&pts, &tets, last, pts[i]);
        last = insert(&pts, &mut tets, &mut stamp, start, i);
    }
    (tets.iter())
        .filter(|t| t.alive && t.v.iter().all(|&v| v < n))
        .map(|t| t.v)
        .collect()
}

/// A tetrahedron over `v` with positive volume (two corners swapped if
/// need be, with their faces' neighbours).
fn make_tet(p: &[D3], mut v: [usize; 4], mut nb: [usize; 4]) -> Tet {
    if orient(p[v[0]], p[v[1]], p[v[2]], p[v[3]]) < 0.0 {
        v.swap(0, 1);
        nb.swap(0, 1);
    }
    let (centre, radius2) = circumsphere(v.map(|i| p[i]));
    Tet {
        v,
        nb,
        centre,
        radius2,
        alive: true,
    }
}

/// The face opposite corner `k` of `t`.
fn face(t: &Tet, k: usize) -> [usize; 3] {
    let mut f = [0; 3];
    let mut m = 0;
    for (j, &v) in t.v.iter().enumerate() {
        if j != k {
            f[m] = v;
            m += 1;
        }
    }
    f
}

/// A tetrahedron whose circumsphere holds `q`: walks from `from` toward
/// `q` across the faces `q` is beyond, or searches when the walk loops.
fn locate(p: &[D3], tets: &[Tet], from: usize, q: D3) -> usize {
    let mut t = from;
    'walk: for step in 0..WALK_STEPS {
        let tet = &tets[t];
        for m in 0..4 {
            // Start at a different face each step, so the walk can't
            // circle on round-off.
            let k = (m + step) % 4;
            let f = face(tet, k).map(|i| p[i]);
            let own = orient(f[0], f[1], f[2], p[tet.v[k]]);
            let at = orient(f[0], f[1], f[2], q);
            if own * at < 0.0 && tet.nb[k] != NONE {
                t = tet.nb[k];
                continue 'walk;
            }
        }
        if holds(tet, q) {
            return t;
        }
        break;
    }
    (0..tets.len())
        .filter(|&i| tets[i].alive && holds(&tets[i], q))
        .min_by(|&a, &b| {
            let d = |i: usize| (tets[i].centre - q).length2() - tets[i].radius2;
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(from)
}

fn holds(t: &Tet, q: D3) -> bool {
    (t.centre - q).length2() < t.radius2
}

/// Inserts point `i` from tetrahedron `start` (whose circumsphere holds
/// it): carves the cavity and fans its faces to the point. Returns one
/// new tetrahedron.
fn insert(p: &[D3], tets: &mut Vec<Tet>, stamp: &mut Vec<usize>, start: usize, i: usize) -> usize {
    let q = p[i];
    let mark = i + 1;
    stamp.resize(tets.len(), 0);
    let mut cavity = vec![start];
    stamp[start] = mark;
    let mut k = 0;
    while k < cavity.len() {
        let t = cavity[k];
        k += 1;
        for &nb in &tets[t].nb {
            if nb != NONE && stamp[nb] != mark && holds(&tets[nb], q) {
                stamp[nb] = mark;
                cavity.push(nb);
            }
        }
    }
    // The cavity's faces: each with the tetrahedron outside it.
    let mut faces = Vec::new();
    for &t in &cavity {
        for k in 0..4 {
            let nb = tets[t].nb[k];
            if nb == NONE || stamp[nb] != mark {
                faces.push((face(&tets[t], k), nb, t));
            }
        }
        tets[t].alive = false;
    }
    let mut edges: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    let mut newest = start;
    for (f, outside, old) in faces {
        let id = tets.len();
        let tet = make_tet(p, [f[0], f[1], f[2], i], [NONE, NONE, NONE, outside]);
        tets.push(tet);
        stamp.push(0);
        newest = id;
        if outside != NONE
            && let Some(slot) = tets[outside].nb.iter().position(|&n| n == old)
        {
            tets[outside].nb[slot] = id;
        }
        // The three faces through the new point pair up by their edge.
        for k in 0..4 {
            let v = tets[id].v[k];
            if v == i {
                continue;
            }
            let others = face(&tets[id], k);
            let mut e: Vec<usize> = others.into_iter().filter(|&w| w != i).collect();
            e.sort_unstable();
            let key = (e[0], e[1]);
            match edges.remove(&key) {
                Some((other, slot)) => {
                    tets[id].nb[k] = other;
                    tets[other].nb[slot] = id;
                }
                None => {
                    edges.insert(key, (id, k));
                }
            }
        }
    }
    newest
}

/// Six times the signed volume of `abcd`.
fn orient(a: D3, b: D3, c: D3, d: D3) -> f64 {
    (b - a).dot((c - a).cross(d - a))
}

fn circumsphere(v: [D3; 4]) -> (D3, f64) {
    let [a, b, c, d] = v;
    let (b, c, d) = (b - a, c - a, d - a);
    let denom = 2.0 * b.dot(c.cross(d));
    if denom.abs() < 1.0e-300 {
        // Flat: a sphere that holds nothing, so it never joins a cavity.
        return (a, -1.0);
    }
    let o = (c.cross(d) * b.length2() + d.cross(b) * c.length2() + b.cross(c) * d.length2())
        * (1.0 / denom);
    (a + o, o.length2())
}

/// A point or direction in double precision.
#[derive(Clone, Copy, Debug, PartialEq)]
struct D3 {
    x: f64,
    y: f64,
    z: f64,
}

impl D3 {
    fn new(x: f64, y: f64, z: f64) -> D3 {
        D3 { x, y, z }
    }
    fn of(v: [f32; 3]) -> D3 {
        D3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]))
    }
    fn splat(v: f64) -> D3 {
        D3::new(v, v, v)
    }
    fn to_f32(self) -> [f32; 3] {
        [self.x as f32, self.y as f32, self.z as f32]
    }
    fn dot(self, o: D3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn cross(self, o: D3) -> D3 {
        D3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    fn length2(self) -> f64 {
        self.dot(self)
    }
    fn length(self) -> f64 {
        self.length2().sqrt()
    }
    fn min(self, o: D3) -> D3 {
        D3::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    fn max(self, o: D3) -> D3 {
        D3::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
}

impl std::ops::Add for D3 {
    type Output = D3;
    fn add(self, o: D3) -> D3 {
        D3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for D3 {
    type Output = D3;
    fn sub(self, o: D3) -> D3 {
        D3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl std::ops::Mul<f64> for D3 {
    type Output = D3;
    fn mul(self, s: f64) -> D3 {
        D3::new(self.x * s, self.y * s, self.z * s)
    }
}
