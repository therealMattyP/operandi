//! Displacement for renderers that can't do it themselves: a surface's
//! triangles split finely and their points moved (the Hydra renderers read
//! a render snapshot, which holds finished triangles).
//!
//! It follows what Cycles does with Operandi's own displaced surfaces, so
//! the renderers agree (pinned Cycles 3eb35f85, read 2026-12-27):
//! - the triangles are split without rounding them (`SUBDIVISION_LINEAR`
//!   in operandi_cycles.cpp `build_displaced`), to about a given size in
//!   the picture, at most a given number of halvings;
//! - each point moves once, by the height in the item's own space
//!   (`NODE_NORMAL_MAP_OBJECT`), along a normal blended across the
//!   triangle from the averaged normals at its corners before the split,
//!   even where the surface shades flat (`Mesh::add_vertex_normals`,
//!   `subd/interpolation.cpp`, `shader_setup_from_displace`). So a cube
//!   bulges and stays closed;
//! - a point's height is read with the texture coordinates of the first
//!   triangle using it, so a UV seam stays closed;
//! - the moved triangles shade by their own new normals.
use crate::Result;
use crate::shader_eval::{Expr, ImageLookup, ShadingPoint};
use glam::{DMat4, DVec2, DVec3, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::collections::HashMap;

mod height_pictures;
pub use height_pictures::{HeightPicture, HeightPictures};

/// A mesh as the renderers' hand-off holds it: shared points, and UVs,
/// normals and attributes per triangle corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CornerMesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// One per triangle: whether it shades smooth.
    pub smooth: Vec<u8>,
    /// Three per triangle; empty for none.
    pub normals: Vec<[f32; 3]>,
    /// Three per triangle; empty for none.
    pub uvs: Vec<[f32; 2]>,
    /// The attributes of one corner side by side; empty for none.
    pub attributes: Vec<[f32; 4]>,
}

/// How finely to split. `size` gives an edge's length in the picture, in
/// pixels, from its ends in the mesh's own space; it must give the same
/// for both directions, so that two triangles split a shared edge alike.
pub struct Dice<'a> {
    pub size: &'a (dyn Fn(DVec3, DVec3) -> f64 + Sync),
    /// Edges longer than this many pixels are halved.
    pub rate: f64,
    /// Most times an edge is halved.
    pub max_level: u32,
}

/// What a surface's height reads besides the point itself.
pub struct Heights<'a> {
    /// How far the surface moves along its normal, in the mesh's units.
    pub height: &'a Expr,
    pub pictures: &'a HeightPictures,
    /// The names of `CornerMesh::attributes`.
    pub attributes: &'a [String],
    /// The mesh's own space to the world.
    pub world: DMat4,
}

/// Whether the height has the same value at the same spot of every copy
/// of a mesh (points, UVs and attributes alike), wherever the copy is.
pub fn same_on_every_copy(height: &Expr) -> bool {
    !height.any(&|e| {
        matches!(
            e,
            Expr::Locator(_) | Expr::Normal(_) | Expr::DistanceTo(_) | Expr::LocatorIncidence(_)
        )
    })
}

/// Whether the height reads something only a renderer knows (the view,
/// what is around the point): it is left out of what is moved.
pub fn needs_a_renderer(height: &Expr) -> bool {
    height.any(&|e| matches!(e, Expr::Geometry(_) | Expr::Occlusion { .. }))
}

/// About how many triangles [`displace`] would make at `dice.rate`.
pub fn estimate(mesh: &CornerMesh, dice: &Dice) -> f64 {
    mesh.triangles
        .par_iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| point(&mesh.positions, i));
            // Halving stops between the rate and half of it, so an edge
            // becomes this many pieces; the splits of the two longest
            // edges multiply.
            let pieces = |p, q| {
                let halvings = ((dice.size)(p, q) / dice.rate).log2().ceil();
                halvings.clamp(0., f64::from(dice.max_level)).exp2()
            };
            let mut n = [pieces(a, b), pieces(b, c), pieces(c, a)];
            n.sort_by(f64::total_cmp);
            n[1] * n[2]
        })
        .sum()
}

/// `mesh` split as `dice` says, its points moved by `heights`.
pub fn displace(mesh: &CornerMesh, dice: &Dice, heights: &Heights) -> Result<CornerMesh> {
    let mut fine = Fine::new(mesh)?;
    for _ in 0..dice.max_level {
        if !fine.halve(dice) {
            break;
        }
    }
    let moved = moved_points(&fine, heights);
    Ok(fine.finish(moved))
}

fn point(positions: &[[f32; 3]], i: u32) -> DVec3 {
    Vec3::from_array(positions[i as usize]).as_dvec3()
}

/// A triangle's normal; zero when it has no area.
fn normal(points: &[DVec3], t: &[u32; 3]) -> DVec3 {
    let [a, b, c] = t.map(|i| points[i as usize]);
    (b - a).cross(c - a).normalize_or_zero()
}

/// Each point's normal: the average of its triangles', as Cycles
/// averages them (every triangle counts the same).
fn point_normals(points: &[DVec3], triangles: &[[u32; 3]]) -> Vec<DVec3> {
    let faces: Vec<DVec3> = triangles.par_iter().map(|t| normal(points, t)).collect();
    let mut out = vec![DVec3::ZERO; points.len()];
    for (t, n) in triangles.iter().zip(faces) {
        for &i in t {
            out[i as usize] += n;
        }
    }
    out.par_iter_mut().for_each(|n| *n = n.normalize_or_zero());
    out
}

/// The mesh while it is being split.
struct Fine {
    points: Vec<DVec3>,
    /// Which way each point moves: the source's averaged normals, blended
    /// and so not one long between them.
    normals: Vec<DVec3>,
    triangles: Vec<[u32; 3]>,
    smooth: Vec<u8>,
    /// Per corner, like the source's; empty for none.
    uvs: Vec<[f32; 2]>,
    attributes: Vec<[f32; 4]>,
    /// Attributes per corner.
    stride: usize,
}

/// A corner of a new triangle: one of the old triangle's (0..3), or the
/// middle of the edge from corner `k - 3` to the next (3..6).
type Pick = usize;

/// The triangles a triangle becomes, by which of its edges are halved
/// (bit k: the edge from corner k to the next).
const SPLITS: [&[[Pick; 3]]; 8] = [
    &[[0, 1, 2]],
    &[[0, 3, 2], [3, 1, 2]],
    &[[0, 1, 4], [0, 4, 2]],
    &[[3, 1, 4], [0, 3, 4], [0, 4, 2]],
    &[[0, 1, 5], [5, 1, 2]],
    &[[0, 3, 5], [3, 1, 2], [3, 2, 5]],
    &[[5, 4, 2], [0, 1, 4], [0, 4, 5]],
    &[[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]],
];

impl Fine {
    fn new(mesh: &CornerMesh) -> Result<Self> {
        let corners = mesh.triangles.len() * 3;
        let points = mesh.positions.len();
        if mesh
            .triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= points)
        {
            return Err("a triangle names a point past the end of its positions".into());
        }
        let stride = mesh.attributes.len().checked_div(corners).unwrap_or(0);
        let points: Vec<DVec3> = (0..points as u32)
            .map(|i| point(&mesh.positions, i))
            .collect();
        Ok(Self {
            normals: point_normals(&points, &mesh.triangles),
            points,
            triangles: mesh.triangles.clone(),
            smooth: if mesh.smooth.len() == mesh.triangles.len() {
                mesh.smooth.clone()
            } else {
                vec![1; mesh.triangles.len()]
            },
            uvs: if mesh.uvs.len() == corners {
                mesh.uvs.clone()
            } else {
                Vec::new()
            },
            attributes: mesh.attributes[..stride * corners].to_vec(),
            stride,
        })
    }

    /// Halves every edge longer than the rate; `false` when none was.
    fn halve(&mut self, dice: &Dice) -> bool {
        // Which edges of each triangle are too long.
        let points = &self.points;
        let long: Vec<u8> = self
            .triangles
            .par_iter()
            .map(|t| {
                let p = t.map(|i| points[i as usize]);
                (0..3)
                    .filter(|&k| (dice.size)(p[k], p[(k + 1) % 3]) > dice.rate)
                    .fold(0, |bits, k| bits | 1 << k)
            })
            .collect();
        if long.iter().all(|&bits| bits == 0) {
            return false;
        }
        let count: usize = long.iter().map(|&b| SPLITS[usize::from(b)].len()).sum();
        let mut next = Fine {
            points: std::mem::take(&mut self.points),
            normals: std::mem::take(&mut self.normals),
            triangles: Vec::with_capacity(count),
            smooth: Vec::with_capacity(count),
            uvs: Vec::with_capacity(if self.uvs.is_empty() { 0 } else { count * 3 }),
            attributes: Vec::with_capacity(count * 3 * self.stride),
            stride: self.stride,
        };
        // The point halving each edge, shared by the triangles on it.
        let mut middles: HashMap<(u32, u32), u32> = HashMap::with_capacity(count / 2);
        for (n, (t, &bits)) in self.triangles.iter().zip(&long).enumerate() {
            let mut at = [t[0], t[1], t[2], 0, 0, 0];
            for k in (0..3).filter(|k| bits & (1 << k) != 0) {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                at[3 + k] = *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let middle = (next.points[a as usize] + next.points[b as usize]) * 0.5;
                    next.points.push(middle);
                    let normal = (next.normals[a as usize] + next.normals[b as usize]) * 0.5;
                    next.normals.push(normal);
                    (next.points.len() - 1) as u32
                });
            }
            for split in SPLITS[usize::from(bits)] {
                next.triangles.push(split.map(|pick| at[pick]));
                next.smooth.push(self.smooth[n]);
                for &pick in split {
                    self.push_corner(n * 3, pick, &mut next);
                }
            }
        }
        *self = next;
        true
    }

    /// Appends to `next` the corner values at `pick` of the triangle whose
    /// first corner is `first`.
    fn push_corner(&self, first: usize, pick: Pick, next: &mut Fine) {
        let (a, b) = match pick {
            0..3 => (first + pick, first + pick),
            _ => (first + pick - 3, first + (pick - 2) % 3),
        };
        if !self.uvs.is_empty() {
            let [a, b] = [a, b].map(|c| Vec2::from_array(self.uvs[c]));
            next.uvs.push(((a + b) * 0.5).to_array());
        }
        for k in 0..self.stride {
            let [a, b] = [a, b].map(|c| Vec4::from_array(self.attributes[c * self.stride + k]));
            next.attributes.push(((a + b) * 0.5).to_array());
        }
    }

    /// The finished mesh, its points at `points`.
    fn finish(self, points: Vec<DVec3>) -> CornerMesh {
        let at_points = point_normals(&points, &self.triangles);
        let normals = self
            .triangles
            .par_iter()
            .zip(&self.smooth)
            .flat_map_iter(|(t, &smooth)| {
                let flat = normal(&points, t);
                t.map(|i| {
                    if smooth != 0 {
                        at_points[i as usize]
                    } else {
                        flat
                    }
                })
            })
            .map(|n| n.as_vec3().to_array())
            .collect();
        CornerMesh {
            positions: points.iter().map(|p| p.as_vec3().to_array()).collect(),
            triangles: self.triangles,
            smooth: self.smooth,
            normals,
            uvs: self.uvs,
            attributes: self.attributes,
        }
    }
}

/// Every point moved along its normal by the height there.
fn moved_points(fine: &Fine, heights: &Heights) -> Vec<DVec3> {
    // The first corner on each point: whose UVs and attributes it reads.
    let mut corner = vec![usize::MAX; fine.points.len()];
    for (c, &i) in fine.triangles.iter().flatten().enumerate() {
        let first = &mut corner[i as usize];
        *first = (*first).min(c);
    }
    let to_world_normal = glam::DMat3::from_mat4(heights.world).inverse().transpose();
    let sample = |l: &ImageLookup, uv: [f64; 2]| heights.pictures.sample(l, uv);
    (0..fine.points.len())
        .into_par_iter()
        .map(|i| {
            let (p, c) = (fine.points[i], corner[i]);
            if c == usize::MAX {
                return p; // no triangle uses it
            }
            // Where the corners' normals cancel out, the triangle's own.
            let mut n = fine.normals[i].normalize_or_zero();
            if n == DVec3::ZERO {
                n = normal(&fine.points, &fine.triangles[c / 3]);
            }
            let uv = fine.uvs.get(c).copied().unwrap_or_default();
            let at = ShadingPoint {
                position: heights.world.transform_point3(p).to_array(),
                uv: DVec2::new(f64::from(uv[0]), f64::from(uv[1])).to_array(),
                normal: (to_world_normal * n).normalize_or_zero().to_array(),
            };
            let attribute = |name: &str| {
                heights
                    .attributes
                    .iter()
                    .position(|a| a == name)
                    .and_then(|k| fine.attributes.get(c * fine.stride + k))
                    .map_or([0.; 4], |v| v.map(f64::from))
            };
            let height = heights
                .height
                .eval_with_attributes(&at, &sample, &attribute)[0];
            // As Cycles: a height that isn't a number moves nothing.
            if height.is_finite() {
                p + n * height
            } else {
                p
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "displaced_mesh_tests.rs"]
mod tests;
