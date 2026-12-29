//! The surface Grow Strands grows from (meshop_strand_grow.rs): its
//! polygons as triangles picked by area, the smooth normal and UV at a
//! root, and the values a weight map or an image gives there.
use crate::Mesh;
use crate::background_constraint::Background;
use crate::meshops::meshop_image_values::ImageValues;
use glam::{DVec2, DVec3};

/// Shorter than this a vector has no direction.
pub(crate) const TINY: f64 = 1.0e-12;

/// A triangle to grow from: its points, where they are among its
/// polygon's corners, and its share of the area so far.
pub(crate) struct Tri {
    pub face: usize,
    pub corners: [u32; 3],
    pub at: [usize; 3],
    pub upto: f64,
}

/// A place on the surface: where, the smooth normal, the triangle and
/// the weights of its corners.
pub(crate) struct Root {
    pub place: DVec3,
    pub normal: DVec3,
    pub tri: usize,
    pub w: [f64; 3],
}

/// Each point's weight in `mesh`'s weight map `name`; `None` without one.
pub(crate) fn point_values(mesh: &Mesh, name: &str) -> Option<Vec<f64>> {
    let map = mesh.attributes.typed_maps.get(name.trim())?;
    let fallback = if map.zero_default { 0.0 } else { 1.0 };
    let at = |v: u32| map.points.get(&v).and_then(|w| w.first().copied());
    Some(
        (0..mesh.vertices.len() as u32)
            .map(|v| at(v).unwrap_or(fallback).max(0.0))
            .collect(),
    )
}

/// The selected polygons as triangles (fans), with the area (times the
/// density's average at the corners) up to each.
pub(crate) fn triangles(mesh: &Mesh, faces: &[usize], density: Option<&[f64]>) -> Vec<Tri> {
    let mut out = Vec::new();
    let mut upto = 0.0;
    for &f in faces {
        if f >= mesh.faces.len() || mesh.is_polyline(f) {
            continue;
        }
        let v = &mesh.faces[f].vertices;
        if v.len() < 3 {
            continue;
        }
        for k in 1..v.len() - 1 {
            let corners = [v[0], v[k], v[k + 1]];
            let [a, b, c] = corners.map(|i| mesh.vertices[i as usize]);
            let dense = density.map_or(1.0, |d| {
                corners.iter().map(|&i| d[i as usize]).sum::<f64>() / 3.0
            });
            let area = 0.5 * (b - a).cross(c - a).length() * dense;
            if area > TINY {
                upto += area;
                out.push(Tri {
                    face: f,
                    corners,
                    at: [0, k, k + 1],
                    upto,
                });
            }
        }
    }
    out
}

/// Each point's normal from the polygons around it, by area.
pub(crate) fn smooth_normals(mesh: &Mesh, faces: &[usize]) -> Vec<DVec3> {
    let mut n = vec![DVec3::ZERO; mesh.vertices.len()];
    for &f in faces {
        if f >= mesh.faces.len() || mesh.is_polyline(f) {
            continue;
        }
        let v = &mesh.faces[f].vertices;
        if v.len() < 3 {
            continue;
        }
        for pair in v[1..].windows(2) {
            let (a, b, c) = (v[0], pair[0], pair[1]);
            let [pa, pb, pc] = [a, b, c].map(|i| mesh.vertices[i as usize]);
            let w = (pb - pa).cross(pc - pa);
            for i in [a, b, c] {
                n[i as usize] += w;
            }
        }
    }
    n
}

/// A place on `tris[k]` from two random numbers 0 to 1.
pub(crate) fn root_on(
    mesh: &Mesh,
    normals: &[DVec3],
    (tris, k): (&[Tri], usize),
    (mut s, mut t): (f64, f64),
) -> Root {
    if s + t > 1.0 {
        (s, t) = (1.0 - s, 1.0 - t);
    }
    let w = [1.0 - s - t, s, t];
    let [a, b, c] = tris[k].corners.map(|i| i as usize);
    let p = mesh.vertices[a] * w[0] + mesh.vertices[b] * w[1] + mesh.vertices[c] * w[2];
    let flat = (mesh.vertices[b] - mesh.vertices[a]).cross(mesh.vertices[c] - mesh.vertices[a]);
    let n = normals[a] * w[0] + normals[b] * w[1] + normals[c] * w[2];
    let n = if n.length() > TINY { n } else { flat };
    Root {
        place: p,
        normal: n.normalize_or(DVec3::Y),
        tri: k,
        w,
    }
}

/// The value `values` (one per point) has at `root`.
pub(crate) fn value_at(values: &[f64], tri: &Tri, root: &Root) -> f64 {
    let [a, b, c] = tri.corners.map(|i| values[i as usize]);
    a * root.w[0] + b * root.w[1] + c * root.w[2]
}

/// The share of strands kept at `root`: the density there over the
/// triangle's highest (1 without a density map).
pub(crate) fn kept_share(density: Option<&[f64]>, tri: &Tri, root: &Root) -> f64 {
    density.map_or(1.0, |d| {
        let most = tri
            .corners
            .iter()
            .map(|&i| d[i as usize])
            .fold(0.0, f64::max);
        if most > TINY {
            value_at(d, tri, root) / most
        } else {
            0.0
        }
    })
}

/// The UV map `name` of `mesh` (the first one when `name` is empty), if
/// it has one.
pub(crate) fn uv_map<'a>(mesh: &'a Mesh, name: &str) -> Option<&'a [Vec<Option<DVec2>>]> {
    let name = name.trim();
    let map = if name.is_empty() {
        mesh.uv_maps.values().next()
    } else {
        mesh.uv_maps.get(name)
    };
    map.map(Vec::as_slice)
}

/// The UV at `root` in `uvs` (polygon by polygon, corner by corner);
/// `None` where a corner has none.
pub(crate) fn uv_at(uvs: &[Vec<Option<DVec2>>], tri: &Tri, root: &Root) -> Option<DVec2> {
    let corners = uvs.get(tri.face)?;
    let [a, b, c] = tri.at.map(|i| corners.get(i).copied().flatten());
    Some(a? * root.w[0] + b? * root.w[1] + c? * root.w[2])
}

/// An image's brightness at `root`, over its brightest (0 where `root`
/// has no UV).
pub(crate) fn image_share(
    image: &ImageValues,
    uvs: Option<&[Vec<Option<DVec2>>]>,
    tri: &Tri,
    root: &Root,
) -> f64 {
    let Some(uv) = uvs.and_then(|uvs| uv_at(uvs, tri, root)) else {
        return 0.0;
    };
    if image.most() <= TINY {
        return 0.0;
    }
    (image.at(uv.x, uv.y) / image.most()).clamp(0.0, 1.0)
}

/// The surface's triangles in a box tree, for the nearest place on it to
/// a point however far off, so a combed strand can follow its curve.
pub(crate) struct NearSurface {
    tris: Vec<Tri>,
    /// Smooth normals of the points.
    normals: Vec<DVec3>,
    tree: Background,
}

impl NearSurface {
    /// All of `mesh`'s polygons.
    pub(crate) fn new(mesh: &Mesh) -> NearSurface {
        let every: Vec<usize> = (0..mesh.faces.len()).collect();
        let tris = triangles(mesh, &every, None);
        let corners = tris.iter().map(|t| t.corners).collect();
        NearSurface {
            tree: Background::of_triangles(mesh.vertices.to_vec(), corners),
            normals: smooth_normals(mesh, &every),
            tris,
        }
    }

    /// The nearest place on the surface to `p` and the smooth normal
    /// there; `None` for a surface without polygons.
    pub(crate) fn nearest(&self, mesh: &Mesh, p: DVec3) -> Option<(DVec3, DVec3)> {
        let (k, q) = self.tree.nearest_triangle(p)?;
        let ids = self.tris[k].corners;
        let [a, b, c] = ids.map(|i| mesh.vertices[i as usize]);
        let w = weights_at([a, b, c], q);
        let [na, nb, nc] = ids.map(|i| self.normals[i as usize]);
        let n = na * w[0] + nb * w[1] + nc * w[2];
        let flat = (b - a).cross(c - a);
        let n = if n.length() > TINY { n } else { flat };
        Some((q, n.normalize_or(DVec3::Y)))
    }
}

/// The weights of a triangle's corners at `p`, a point on it.
fn weights_at([a, b, c]: [DVec3; 3], p: DVec3) -> [f64; 3] {
    let (v0, v1, v2) = (b - a, c - a, p - a);
    let (d00, d01, d11) = (v0.dot(v0), v0.dot(v1), v1.dot(v1));
    let (d20, d21) = (v2.dot(v0), v2.dot(v1));
    let den = d00 * d11 - d01 * d01;
    if den.abs() <= TINY {
        return [1.0, 0.0, 0.0];
    }
    let v = (d11 * d20 - d01 * d21) / den;
    let w = (d00 * d21 - d01 * d20) / den;
    [1.0 - v - w, v, w]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_polygon_among_small_ones_is_found_from_anywhere_near_it() {
        // A finely divided ball over a floor of one 10 m polygon.
        let mut mesh = crate::preset::matcap::sphere(48, 24, "").unwrap();
        let first = mesh.vertices.len() as u32;
        let corners = [[-5.0, -5.0], [-5.0, 5.0], [5.0, 5.0], [5.0, -5.0]];
        for [x, z] in corners {
            mesh.vertices.push(DVec3::new(x, -0.6, z));
        }
        crate::vertex_commands::append_face(&mut mesh, (first..first + 4).collect(), None);
        let near = NearSurface::new(&mesh);
        for p in [
            DVec3::new(4.5, -0.5, 4.5),
            DVec3::new(-4.0, 3.0, 2.0),
            DVec3::new(0.0, 30.0, 0.1),
        ] {
            let nearest = (near.tris.iter())
                .map(|t| {
                    let [a, b, c] = t.corners.map(|i| mesh.vertices[i as usize]);
                    crate::background_constraint::closest_on_triangle(p, a, b, c).distance(p)
                })
                .fold(f64::MAX, f64::min);
            let (place, _) = near.nearest(&mesh, p).unwrap();
            assert!((place.distance(p) - nearest).abs() < 1e-9, "{p}");
        }
    }
}
