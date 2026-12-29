//! Alembic (.abc) through the Alembic library (BSD-3-Clause), in the
//! `operandi-alembic` crate.
//!
//! Read (#916): the file's transform hierarchy comes in as items with their
//! own local transforms, as glTF's node tree does (`gltf_scene.rs`), so
//! parts keep their centers and pivots and empty nodes (nulls, locators)
//! are kept:
//! - a transform node holding exactly one mesh and no other node (Alembic's
//!   `part` → `part_Shape` pair) becomes one mesh item, named after the
//!   node, with the mesh's points in its own space;
//! - any other transform node becomes a Group Locator, its meshes mesh
//!   items under it;
//! - transforms that ignore their parent become top-level items;
//! - only the top items turn to the scene's up axis.
//!
//! Each mesh is read at its first sample, the `uv` parameter as Texture and
//! the `N` parameter as the imported normal map (as OBJ `vn`, OI-14..20).
//! Written: one polygon mesh per visible item, world space, with Texture
//! UVs and a normal per corner (`surface_normals.rs`). Ogawa archives only; Alembic has no unit, so numbers are metres, Y
//! up. Animation, curves, points, cameras, face sets and materials are not
//! read or written.
use super::import_steps::{BUILDING_MESHES, CANCELED, CHECKING, Steps};
use super::{
    RawFace, RawMesh, WorldMesh, add_mesh_item, built_mesh, checked_scene, surface_normals,
};
use crate::{Result, Scene, Transform, item_shear};
use glam::{DMat3, DMat4, DQuat, DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The minimum scale allowed by `Scene::validate` is exclusive.
const MIN_ITEM_SCALE: f64 = 1e-8;
/// The scale to use on a flattened axis, above the scene's minimum.
const FLATTENED_SCALE: f64 = 1e-6;

/// The archive at `path` as a new scene; `turn` takes the file's axes to
/// the scene's.
pub(super) fn import(
    path: &Path,
    stem: &str,
    turn: DMat3,
    notes: &mut Vec<String>,
    steps: Steps,
) -> Result<Scene> {
    // In a helper process: a damaged file can crash the library.
    let archive = operandi_alembic::read_watched(path, &|| steps.canceled());
    if steps.canceled() {
        return Err(CANCELED.into());
    }
    let archive = archive.map_err(|e| format!("Invalid Alembic file: {e}"))?;
    steps.at(BUILDING_MESHES, "Building the meshes")?;
    let mut builder = Builder {
        scene: Scene::default(),
        turn: DMat4::from_mat3(turn),
        notes: BTreeSet::new(),
        untriangulated: 0,
        first: None,
        total: archive
            .meshes
            .iter()
            .map(|m| m.face_counts.len())
            .sum::<usize>()
            .max(1),
        built: 0,
        steps,
    };
    builder.build(archive, stem)?;
    notes.extend(std::mem::take(&mut builder.notes));
    checked_scene(
        builder.scene,
        builder.first.map(|(_, id)| id),
        notes,
        builder.untriangulated,
        steps,
    )
}

/// The scene being built from an archive.
struct Builder<'a> {
    scene: Scene,
    turn: DMat4,
    /// Report a transform limitation once even if many nodes share it.
    notes: BTreeSet<String>,
    untriangulated: usize,
    /// Archive index and item ID of the first surviving mesh, selected on Open.
    first: Option<(usize, u64)>,
    /// Polygons in the file, and built so far, for the progress bar.
    total: usize,
    built: usize,
    steps: Steps<'a>,
}

impl Builder<'_> {
    fn build(&mut self, archive: operandi_alembic::Archive, stem: &str) -> Result<()> {
        let operandi_alembic::Archive { nodes, meshes } = archive;
        // Each node's meshes, and how many nodes each node holds.
        let mut held: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (index, mesh) in meshes.into_iter().enumerate() {
            held.entry(mesh.node).or_default().push((index, mesh));
        }
        let mut child_nodes = vec![0usize; nodes.len()];
        for node in &nodes {
            if let Some(parent) = node.parent.filter(|_| node.inherits) {
                child_nodes[parent] += 1;
            }
        }
        for (index, mesh) in held.remove(&None).unwrap_or_default() {
            self.mesh_item(index, mesh, None, stem, self.turn)?;
        }
        let mut ids: Vec<u64> = Vec::with_capacity(nodes.len());
        for (i, node) in nodes.into_iter().enumerate() {
            if self.steps.canceled() {
                return Err(CANCELED.into());
            }
            if node.parent.is_some() && !node.inherits {
                self.notes.insert(
                    "Alembic transforms that ignore their parent were imported at the top level"
                        .into(),
                );
            }
            let parent = match node.parent.filter(|_| node.inherits) {
                Some(p) => Some(
                    *ids.get(p)
                        .ok_or("Alembic: a node comes before its parent")?,
                ),
                None => None,
            };
            let local = DMat4::from_cols_array(&node.matrix);
            let matrix = if parent.is_none() {
                self.turn * local
            } else {
                local
            };
            let mut mine = held.remove(&Some(i)).unwrap_or_default();
            // `part` → `part_Shape`: the node and its one mesh are one item.
            let merged = if child_nodes[i] == 0
                && mine.len() == 1
                && let Some((index, mut mesh)) = mine.pop()
            {
                mesh.name.clone_from(&node.name);
                self.mesh_item(index, mesh, parent, stem, matrix)?
            } else {
                None
            };
            let id = match merged {
                Some(id) => id,
                None => {
                    let id = self.scene.add_group_locator_named(Some(node.name))?;
                    self.place(id, parent, matrix)?;
                    id
                }
            };
            for (index, mesh) in mine {
                self.mesh_item(index, mesh, Some(id), stem, DMat4::IDENTITY)?;
            }
            ids.push(id);
        }
        Ok(())
    }

    /// `mesh` as a mesh item under `parent` at `matrix`, named after the
    /// mesh (`fallback` when it has no name); `None` when it has no
    /// polygons to keep.
    fn mesh_item(
        &mut self,
        index: usize,
        mesh: operandi_alembic::Mesh,
        parent: Option<u64>,
        fallback: &str,
        matrix: DMat4,
    ) -> Result<Option<u64>> {
        if self.steps.canceled() {
            return Err(CANCELED.into());
        }
        self.built += mesh.face_counts.len();
        let raw = raw_mesh(mesh, fallback)?;
        let name = raw.name.clone();
        let mut notes = Vec::new();
        let built = built_mesh(raw, &mut notes, &mut self.untriangulated)?;
        self.notes.extend(notes);
        let Some(built) = built else {
            return Ok(None);
        };
        let id = add_mesh_item(&mut self.scene, name, built, false)?;
        if self.first.is_none_or(|(first, _)| index < first) {
            self.first = Some((index, id));
        }
        self.place(id, parent, matrix)?;
        let done = self.built as f32 / self.total as f32;
        self.steps
            .within(BUILDING_MESHES, CHECKING, done, "Building the meshes")?;
        Ok(Some(id))
    }

    fn place(&mut self, id: u64, parent: Option<u64>, matrix: DMat4) -> Result<()> {
        let transform = item_transform(matrix, &mut self.notes)?;
        // The item was just added: look from the end, so a file of 100,000
        // parts doesn't search the whole list for each (huge-scene B1).
        if let Some(item) = self.scene.items.iter_mut().rev().find(|i| i.id == id) {
            item.parent = parent;
            item.transform = transform;
        }
        Ok(())
    }
}

fn item_transform(matrix: DMat4, notes: &mut BTreeSet<String>) -> Result<Transform> {
    if !matrix.is_finite() {
        return Err("Alembic: non-finite transform".into());
    }
    let linear = DMat3::from_mat4(matrix);
    let parts = item_shear::split(linear, DVec3::ONE)
        .filter(|parts| parts.scale.abs().min_element() > MIN_ITEM_SCALE)
        .unwrap_or_else(|| flattened_parts(linear, notes));
    Ok(Transform {
        translation: matrix.w_axis.truncate(),
        rotation: crate::scene::RotationOrder::Xyz
            .angles(DQuat::from_mat3(&parts.rotation).normalize()),
        scale: parts.scale,
        shear: parts.shear,
        ..Transform::default()
    })
}

/// Complete the rotation frame from the surviving axes. The projections
/// onto that frame keep the surviving scale and shear, even if a column
/// is wholly in the span of earlier columns.
fn flattened_parts(linear: DMat3, notes: &mut BTreeSet<String>) -> item_shear::Parts {
    let [a, b, c] = linear.to_cols_array_2d().map(DVec3::from_array);
    let x = a.try_normalize().unwrap_or_else(|| {
        let normal = b.cross(c);
        if normal.length() > MIN_ITEM_SCALE * b.length().max(c.length()) {
            normal.normalize()
        } else if let Some(axis) = b.try_normalize().or_else(|| c.try_normalize()) {
            axis.any_orthonormal_vector()
        } else {
            DVec3::X
        }
    });
    let y = b - x * x.dot(b);
    let y = if y.length() > MIN_ITEM_SCALE {
        y.normalize()
    } else {
        c.cross(x)
            .try_normalize()
            .unwrap_or_else(|| x.any_orthonormal_vector())
    };
    let z = x.cross(y).normalize();
    let y = z.cross(x);
    let scale = DVec3::new(x.dot(a), y.dot(b), z.dot(c));
    let flattened = scale.abs().cmple(DVec3::splat(MIN_ITEM_SCALE));
    if flattened.any() {
        notes.insert(format!(
            "Some Alembic transforms flattened an axis; they keep a scale of {FLATTENED_SCALE} on it"
        ));
    }
    let scale = DVec3::select(flattened, FLATTENED_SCALE * scale.signum(), scale);
    item_shear::Parts {
        rotation: DMat3::from_cols(x, y, z),
        scale,
        shear: DVec3::new(x.dot(b) / scale.y, x.dot(c) / scale.z, y.dot(c) / scale.z).map(|v| {
            if v.abs() < item_shear::NONE_BELOW {
                0.
            } else {
                v
            }
        }),
    }
}

/// One mesh read from the archive as a raw mesh in its own space.
fn raw_mesh(m: operandi_alembic::Mesh, fallback: &str) -> Result<RawMesh> {
    let mut raw = RawMesh {
        name: if m.name.is_empty() {
            fallback.to_owned()
        } else {
            m.name
        },
        points: m.points.iter().map(|p| DVec3::from_array(*p)).collect(),
        ..Default::default()
    };
    let mut at = 0usize;
    for &count in &m.face_counts {
        let n = usize::try_from(count).map_err(|_| "Alembic: negative polygon size")?;
        let corners = m
            .indices
            .get(at..at + n)
            .ok_or("Alembic: polygon sizes run past the index list")?;
        let mut vertices = Vec::with_capacity(n);
        for &i in corners {
            vertices.push(u32::try_from(i).map_err(|_| "Alembic: negative point index")?);
        }
        let uv = m.uvs.as_ref().map(|u| {
            u[at..at + n]
                .iter()
                .map(|t| DVec2::new(t[0] as f64, t[1] as f64))
                .collect()
        });
        // One per corner, in `faces` order (`RawMesh::corner_normals`).
        if let Some(normals) = &m.normals {
            raw.corner_normals.extend(
                normals[at..at + n]
                    .iter()
                    .map(|v| crate::CornerNormal::new(DVec3::from_array(v.map(f64::from)))),
            );
        }
        raw.faces.push(RawFace {
            vertices,
            uv,
            ..Default::default()
        });
        at += n;
    }
    Ok(raw)
}

pub(super) fn write(path: &Path, meshes: &[WorldMesh], notes: &mut Vec<String>) -> Result<()> {
    let mut names = std::collections::BTreeSet::new();
    let mut lines = 0;
    let mut out = Vec::new();
    for m in meshes {
        lines += m.polyline.iter().filter(|&&p| p).count();
        let faces: Vec<usize> = m.surface_faces().collect();
        if faces.is_empty() {
            continue;
        }
        // Alembic children need unique, non-empty names without slashes.
        let base = m.name.replace('/', "_");
        let base = if base.trim().is_empty() {
            "Mesh".to_owned()
        } else {
            base
        };
        let mut name = base.clone();
        let mut n = 2;
        while !names.insert(name.clone()) {
            name = format!("{base} {n}");
            n += 1;
        }
        let normals = surface_normals::written(m);
        let mut mesh = operandi_alembic::Mesh {
            name,
            points: m.mesh.vertices.iter().map(|p| p.to_array()).collect(),
            uvs: m.uvs.as_ref().map(|_| Vec::new()),
            normals: normals.as_ref().map(|_| Vec::new()),
            ..Default::default()
        };
        for f in faces {
            let face = &m.mesh.faces[f];
            mesh.face_counts.push(face.vertices.len() as i32);
            mesh.indices.extend(face.vertices.iter().map(|&v| v as i32));
            if let (Some(to), Some(from)) = (&mut mesh.normals, &normals) {
                to.extend(from[f].iter().map(|n| n.as_vec3().to_array()));
            }
            if let Some(uvs) = &mut mesh.uvs {
                for c in 0..face.vertices.len() {
                    let t = m
                        .uvs
                        .as_ref()
                        .and_then(|u| u.get(f))
                        .and_then(|u| u.get(c).copied().flatten())
                        .unwrap_or(DVec2::ZERO);
                    uvs.push([t.x as f32, t.y as f32]);
                }
            }
        }
        out.push(mesh);
    }
    if lines > 0 {
        notes.push(format!(
            "{lines} polyline(s) skipped: Alembic export writes polygons only"
        ));
    }
    operandi_alembic::write(path, &[], &out).map_err(|e| format!("Cannot write Alembic: {e}"))
}
