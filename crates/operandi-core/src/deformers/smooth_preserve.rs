//! Smooth's Preserve Volume (SPV-01..12, measured 2026-12-23): smoothed
//! points go back onto the surface the mesh had at the start. Nothing is
//! scaled.
use crate::{Mesh, background_constraint::Background, geometry::polygon_maths::signed_area};
use glam::{DVec2, DVec3, Vec3Swizzles};

/// The first iterations that are each followed by a correction. After these
/// only the last one is (SPV-04).
const CORRECTED_ITERATIONS: u32 = 10;

/// The surface a run started from, and the line each point slides along.
pub(crate) struct StartSurface {
    surface: Background,
    /// The free points, each with its unit normal on the start mesh.
    lines: Vec<(usize, DVec3)>,
}

impl StartSurface {
    /// Every polygon of `mesh` counts, selected or not (SPV-01, SPV-06).
    pub(crate) fn new(mesh: &Mesh, free: &[usize]) -> Self {
        let mut sums = vec![DVec3::ZERO; mesh.vertices.len()];
        let mut triangles = Vec::with_capacity(mesh.faces.len() * 2);
        for f in 0..mesh.faces.len() {
            if mesh.is_polyline(f) {
                continue;
            }
            let v = &mesh.faces[f].vertices;
            let normal = first_corner_normal(mesh, v);
            for &p in v {
                sums[p as usize] += normal;
            }
            if !cut(&mesh.vertices, v, normal, &mut triangles) {
                // A crossing or flat outline: the split it is drawn with, or
                // no surface at all.
                let drawn = mesh.surface_triangles(f).unwrap_or_default();
                triangles.extend(drawn.iter().map(|t| t.map(|k| v[k])));
            }
        }
        let lines = free
            .iter()
            .filter_map(|&v| Some((v, sums[v].try_normalize()?)))
            .collect();
        Self {
            surface: Background::of_triangles(mesh.vertices.clone(), triangles),
            lines,
        }
    }

    /// Whether a correction follows `iteration` (from 0) of `iterations`.
    pub(crate) fn corrects_after(iteration: u32, iterations: u32) -> bool {
        iteration < CORRECTED_ITERATIONS || iteration + 1 == iterations
    }

    /// Slides every free point along its line to the nearest spot on the
    /// start surface (SPV-03). A point whose line misses it stays (SPV-05).
    pub(crate) fn correct(&self, points: &mut [DVec3]) {
        for &(v, line) in &self.lines {
            if let Some(spot) = self.surface.nearest_on_line(points[v], line) {
                points[v] = spot;
            }
        }
    }
}

/// A polygon's unit normal at its first corner, from the edges to its second
/// and last corners (SPV-02). At an inward first corner it points the other
/// way, as measured.
pub(crate) fn first_corner_normal(mesh: &Mesh, corners: &[u32]) -> DVec3 {
    let (Some(&a), Some(&b), Some(&last)) = (corners.first(), corners.get(1), corners.last())
    else {
        return DVec3::ZERO;
    };
    let at = |v: u32| mesh.vertices[v as usize];
    (at(b) - at(a)).cross(at(last) - at(a)).normalize_or_zero()
}

/// Cuts the polygon `corners` into triangles, added to `out` (SPV-12): seen
/// flat along the world axis its `normal` is longest on, always the first
/// corner from corner 1 that can come off. `false` leaves `out` as it was:
/// no corner could.
fn cut(points: &[DVec3], corners: &[u32], normal: DVec3, out: &mut Vec<[u32; 3]>) -> bool {
    if let [a, b, c] = *corners {
        out.push([a, b, c]);
        return true;
    }
    let size = normal.abs();
    let flat = |v: u32| {
        let p = points[v as usize];
        if size.x >= size.y && size.x >= size.z {
            p.yz()
        } else if size.y >= size.z {
            p.zx()
        } else {
            p.xy()
        }
    };
    let mut left: Vec<(u32, DVec2)> = corners.iter().map(|&v| (v, flat(v))).collect();
    let outline: Vec<DVec2> = left.iter().map(|&(_, p)| p).collect();
    let way = signed_area(&outline).signum();
    let before = out.len();
    while left.len() > 3 {
        let n = left.len();
        let around = |i: usize| [(i + n - 1) % n, i, (i + 1) % n];
        let comes_off = |&i: &usize| {
            let ids = around(i);
            let [a, b, c] = ids.map(|k| left[k].1);
            (b - a).perp_dot(c - b) * way > 0.
                && !(0..n).any(|k| !ids.contains(&k) && holds([a, b, c], way, left[k].1))
        };
        let Some(i) = (0..n).find(comes_off) else {
            out.truncate(before);
            return false;
        };
        out.push(around(i).map(|k| left[k].0));
        left.remove(i);
    }
    if let [a, b, c] = left[..] {
        out.push([a.0, b.0, c.0]);
    }
    true
}

/// Whether the triangle, whose corners run the way of `way`, holds `p`,
/// also on its edge.
fn holds([a, b, c]: [DVec2; 3], way: f64, p: DVec2) -> bool {
    [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(s, e)| (e - s).perp_dot(p - s) * way >= 0.)
}

#[cfg(test)]
#[path = "smooth_preserve_tests.rs"]
mod tests;
