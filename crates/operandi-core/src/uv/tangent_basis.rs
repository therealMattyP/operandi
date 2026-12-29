//! Tangent basis maps (SPEC-RARE-VMAPS v0.2, RVM-01..04): each polygon
//! corner's tangent frame for one UV map, by the published MikkTSpace
//! method (Morten S. Mikkelsen, 2008; the `bevy_mikktspace` crate).
//!
//! - A corner holds six numbers: the tangent's xyz, then the bitangent's.
//!   Points hold none.
//! - The map takes the UV map's name; making it again rewrites it.
//! - Triangles and quads get values, other polygons none.
//! - The normals are the smooth shading normals, vertex normal maps
//!   included. The spec measured that smooth ones are used, not exactly
//!   which (RVM-Q06): `normals` below is the one place that chooses.
//! - The map doesn't follow later edits; make it again after them.
use crate::shading::{SmoothingSettings, mesh_corner_normals};
use crate::{Command, Editor, Mesh, Result, TypedMap};
use bevy_mikktspace::{Geometry, TangentSpace, generate_tangents};
use glam::{DVec2, DVec3, Vec3};
use std::collections::BTreeMap;

/// The typed map kind of a tangent basis.
pub const TANGENT_BASIS: &str = "tangent_basis6";

/// The tangent MikkTSpace gives a corner it can't work one out for, such
/// as on a polygon with no UVs.
const NO_UV_TANGENT: DVec3 = DVec3::X;

type Corners = Vec<Vec<Option<Vec<f64>>>>;

/// The triangles and quads of a mesh, as MikkTSpace reads them.
struct Surface<'a> {
    mesh: &'a Mesh,
    /// The mesh's polygon index of each face handed over.
    faces: Vec<usize>,
    uvs: &'a [Vec<Option<DVec2>>],
    normals: Vec<Vec<DVec3>>,
    out: Corners,
}

impl Geometry for Surface<'_> {
    fn num_faces(&self) -> usize {
        self.faces.len()
    }
    fn num_vertices_of_face(&self, face: usize) -> usize {
        self.mesh.faces[self.faces[face]].vertices.len()
    }
    fn position(&self, face: usize, vert: usize) -> [f32; 3] {
        let v = self.mesh.faces[self.faces[face]].vertices[vert];
        self.mesh.vertices[v as usize].as_vec3().to_array()
    }
    fn normal(&self, face: usize, vert: usize) -> [f32; 3] {
        self.normals[self.faces[face]][vert].as_vec3().to_array()
    }
    fn tex_coord(&self, face: usize, vert: usize) -> [f32; 2] {
        let row = self.uvs.get(self.faces[face]);
        row.and_then(|r| r.get(vert).copied().flatten())
            .unwrap_or_default()
            .as_vec2()
            .to_array()
    }
    fn set_tangent(&mut self, space: Option<TangentSpace>, face: usize, vert: usize) {
        let face = self.faces[face];
        let normal = self.normals[face][vert];
        let (tangent, sign) = match space.map(|s| s.tangent_encoded()) {
            Some([x, y, z, sign]) => (Vec3::new(x, y, z).as_dvec3(), f64::from(sign)),
            None => (NO_UV_TANGENT, 1.),
        };
        let bitangent = normal.cross(tangent).normalize_or_zero() * sign;
        if bitangent != DVec3::ZERO {
            let numbers = tangent.to_array().into_iter().chain(bitangent.to_array());
            self.out[face][vert] = Some(numbers.collect());
        }
    }
}

/// The tangent basis map of `mesh` for UV map `uv`.
pub fn tangent_basis(mesh: &Mesh, uv: &str, smoothing: &SmoothingSettings) -> Result<TypedMap> {
    let uvs = mesh
        .uv_maps
        .get(uv)
        .ok_or_else(|| format!("No UV map \u{201c}{uv}\u{201d}"))?;
    let mut surface = Surface {
        mesh,
        faces: (0..mesh.faces.len())
            .filter(|&f| !mesh.is_polyline(f) && matches!(mesh.faces[f].vertices.len(), 3 | 4))
            .collect(),
        uvs,
        normals: mesh_corner_normals(mesh, smoothing),
        out: mesh
            .faces
            .iter()
            .map(|f| vec![None; f.vertices.len()])
            .collect(),
    };
    if !surface.faces.is_empty() {
        generate_tangents(&mut surface)
            .map_err(|e| format!("Can't work out the tangents of \u{201c}{uv}\u{201d}: {e:?}"))?;
    }
    Ok(TypedMap {
        kind: TANGENT_BASIS.into(),
        dimension: 6,
        zero_default: false,
        points: BTreeMap::new(),
        corners: surface.out,
    })
}

impl Editor {
    /// `Command::CreateTangentBasis` (RVM-02): one map per name in `uvs`,
    /// or per UV map when it is empty, on every active mesh. One undo step.
    pub(crate) fn create_tangent_basis(&mut self, uvs: &[String]) -> Result<()> {
        self.require_idle()?;
        let smoothing = self.scene.smoothing.clone();
        let mut made = Vec::new();
        for id in self.scene.active_meshes_not_hidden() {
            let Some(item) = self.scene.item(id) else {
                continue;
            };
            let mesh = &item.mesh;
            for name in mesh.uv_maps.keys() {
                if !uvs.is_empty() && !uvs.contains(name) {
                    continue;
                }
                let taken = mesh.attributes.typed_maps.get(name);
                if let Some(other) = taken.filter(|m| m.kind != TANGENT_BASIS) {
                    return Err(format!(
                        "\u{201c}{name}\u{201d} is already the name of a {} map",
                        other.kind
                    ));
                }
                made.push((id, name.clone(), tangent_basis(mesh, name, &smoothing)?));
            }
        }
        if made.is_empty() {
            return Err("No active mesh has that UV map; make one first".into());
        }
        let before = self.scene.clone();
        for (id, name, map) in made {
            let item = self.scene.item_mut(id).ok_or("A mesh went away")?;
            item.mesh.attributes.typed_maps.insert(name, map);
        }
        self.record("Create Tangent Basis".into(), before);
        Ok(())
    }
}

/// The script line `operandi.tangentBasis.create [uvMap]`, `None` for any
/// other.
pub(crate) fn script_command(
    name: &str,
    a: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<Command>> {
    if name != "operandi.tangentBasis.create" {
        return Ok(None);
    }
    let uv = crate::command_exec::opt_str(a, "uvMap")?;
    Ok(Some(Command::CreateTangentBasis {
        uvs: uv.into_iter().map(str::to_owned).collect(),
    }))
}
