//! What a Shatter piece's triangles keep from the polygon they were cut
//! from: material, smoothing, part tag, material label and every UV (the
//! polygon's own and each UV map's, read at the cut triangle's corners).
//! Faces on a cut get the inside material and nothing else ("keep the
//! door open": new polygons keep their source's data, docs/CODE_REVIEW.md).
use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec2, DVec3};

use crate::{Face, Mesh};

/// One triangle's face data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub material: String,
    pub smooth: bool,
    pub part: Option<String>,
    pub material_label: Option<String>,
    /// The polygon's own UVs at the three corners.
    pub uv: Option<[DVec2; 3]>,
    /// Per UV map, the UV at each corner (`None` where the map has none).
    pub uv_maps: Vec<(String, [Option<DVec2>; 3])>,
}

impl Look {
    /// Face `f` of triangulated `mesh` (three corners).
    pub(crate) fn of_face(mesh: &Mesh, f: usize) -> Look {
        let face = &mesh.faces[f];
        let three = |c: &[Option<DVec2>]| [0, 1, 2].map(|k| c.get(k).copied().flatten());
        Look {
            material: face.material.to_string(),
            smooth: face.smooth,
            part: face.part.map(Into::into),
            material_label: face.material_label.map(Into::into),
            uv: face
                .uv
                .as_ref()
                .filter(|uv| uv.len() == 3)
                .map(|uv| [uv[0], uv[1], uv[2]]),
            uv_maps: mesh
                .uv_maps
                .iter()
                .map(|(name, faces)| {
                    let corners = faces.get(f).map_or([None; 3], |c| three(c));
                    (name.clone(), corners)
                })
                .collect(),
        }
    }

    /// The face data of a cut: the inside material, no UVs.
    pub(crate) fn inside() -> Look {
        Look {
            material: super::physics_shatter::INSIDE_MATERIAL.to_string(),
            ..Look::default()
        }
    }

    /// This look on the part of source triangle `source` whose corners
    /// are `at`: every UV read where those corners sit in the source.
    pub(crate) fn on(&self, source: &[DVec3; 3], at: [DVec3; 3]) -> Look {
        let weights = at.map(|p| barycentric(source, p));
        let blend = |uv: [DVec2; 3]| weights.map(|w| uv[0] * w[0] + uv[1] * w[1] + uv[2] * w[2]);
        Look {
            uv: self.uv.map(blend),
            uv_maps: (self.uv_maps.iter())
                .map(|(name, corners)| {
                    let read = match corners {
                        [Some(a), Some(b), Some(c)] => blend([*a, *b, *c]).map(Some),
                        _ => [None; 3],
                    };
                    (name.clone(), read)
                })
                .collect(),
            ..self.clone()
        }
    }
}

/// `p`'s weights on the corners of triangle `t` (projected onto its plane).
fn barycentric(t: &[DVec3; 3], p: DVec3) -> [f64; 3] {
    let (e1, e2, d) = (t[1] - t[0], t[2] - t[0], p - t[0]);
    let (d11, d12, d22) = (e1.dot(e1), e1.dot(e2), e2.dot(e2));
    let (d1, d2) = (d.dot(e1), d.dot(e2));
    let det = d11 * d22 - d12 * d12;
    if det.abs() <= f64::EPSILON * d11 * d22 {
        return [1.0, 0.0, 0.0]; // a sliver: the first corner's
    }
    let v = (d22 * d1 - d12 * d2) / det;
    let w = (d11 * d2 - d12 * d1) / det;
    [1.0 - v - w, v, w]
}

/// Per UV map, per polygon, per corner: `Mesh::uv_maps`'s layout.
type UvMaps = BTreeMap<String, Vec<Vec<Option<DVec2>>>>;

/// The polygons and UV maps of triangles `tris` with their looks.
pub(crate) fn faces_of(tris: &[([u32; 3], Look)]) -> (Vec<Face>, UvMaps) {
    let names: BTreeSet<&String> = tris
        .iter()
        .flat_map(|(_, look)| look.uv_maps.iter().map(|(n, _)| n))
        .collect();
    let mut maps: UvMaps = names
        .into_iter()
        .map(|n| (n.clone(), Vec::with_capacity(tris.len())))
        .collect();
    let faces = tris
        .iter()
        .map(|(t, look)| {
            for (name, corners) in &mut maps {
                let mine = look.uv_maps.iter().find(|(n, _)| n == name);
                corners.push(mine.map_or(vec![None; 3], |(_, c)| c.to_vec()));
            }
            Face {
                vertices: t.to_vec(),
                uv: look.uv.map(|uv| uv.to_vec()),
                material: look.material.as_str().into(),
                smooth: look.smooth,
                part: look.part.as_deref().map(Into::into),
                material_label: look.material_label.as_deref().map(Into::into),
            }
        })
        .collect();
    (faces, maps)
}
