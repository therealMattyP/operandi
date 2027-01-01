//! What World items (physics_world.rs) show where a frame is simulated:
//! their worlds' meshes in place of the item's mesh, and values a world
//! gives a linked item as weight maps on that item's own mesh. Their
//! points go with the other simulated points (physics_runtime.rs
//! `continua_at`). A world whose frame has neither leaves its item
//! showing its own mesh.
use std::collections::BTreeMap;
use std::sync::Arc;

use glam::DVec3;
use operandi_physics as op;

use crate::{Face, Mesh, Scene, Shared};

/// One mesh a world shows: on its own item (world space points and
/// triangles), or values on another item's mesh.
pub(crate) struct WorldMesh {
    /// The item it shows on.
    pub item: u64,
    pub mesh: op::solver_world::Mesh,
}

/// Every world's meshes in `frames`, by the item each shows on. A world
/// item's own mesh comes from its first mesh without an item.
pub(crate) fn world_meshes(frames: &[op::solver_world::WorldFrame]) -> Vec<WorldMesh> {
    let mut out = Vec::new();
    for w in frames {
        let own = w
            .meshes
            .iter()
            .find(|m| m.item.is_none() && !m.positions.is_empty());
        if let Some(m) = own {
            out.push(WorldMesh {
                item: w.id,
                mesh: m.clone(),
            });
        }
        for m in w.meshes.iter().filter(|m| m.item.is_some()) {
            out.push(WorldMesh {
                item: m.item.expect("filtered"),
                mesh: m.clone(),
            });
        }
    }
    out
}

/// The meshes `shown` makes of `scene`'s items, by item: a world's own
/// mesh brought into its item's space, or an item's mesh with a world's
/// values as weight maps (one value a point, in its point order; a list
/// of another length is left out). Values of several worlds on one item
/// all go on it.
pub(crate) fn shown_meshes(scene: &Scene, shown: Vec<WorldMesh>) -> BTreeMap<u64, Arc<Mesh>> {
    let mut out: BTreeMap<u64, Mesh> = BTreeMap::new();
    for WorldMesh { item, mesh } in shown {
        let Some(it) = scene.item(item) else {
            continue;
        };
        let target = out.entry(item).or_insert_with(|| match mesh.item {
            Some(_) => (*it.mesh).clone(),
            None => Mesh::default(),
        });
        if mesh.item.is_none() {
            let Ok(world) = scene.world_matrix(item) else {
                continue;
            };
            *target = own_mesh(&mesh, world.inverse(), it);
        }
        put_values(target, &mesh.values);
    }
    out.into_iter().map(|(id, m)| (id, Arc::new(m))).collect()
}

/// A world's own mesh in its item's space, with the item's first
/// material.
fn own_mesh(
    mesh: &op::solver_world::Mesh,
    to_item: glam::DMat4,
    item: &crate::scene::Item,
) -> Mesh {
    let first = item.mesh.faces.first();
    let material = first.map_or_else(|| "Default".into(), |f| f.material.to_string());
    let smooth = first.is_some_and(|f| f.smooth);
    Mesh {
        vertices: (mesh.positions.iter())
            .map(|p| to_item.transform_point3(DVec3::from_array(p.map(f64::from))))
            .collect(),
        faces: Shared::new(
            (mesh.triangles.iter())
                .map(|t| Face {
                    vertices: t.to_vec(),
                    uv: None,
                    material: material.as_str().into(),
                    smooth,
                    part: None,
                    material_label: None,
                })
                .collect(),
        ),
        ..Default::default()
    }
}

/// `values` as weight maps on `mesh`, when each has a value a point.
fn put_values(mesh: &mut Mesh, values: &op::values::Values) {
    let n = mesh.vertices.len();
    for c in values.channels.iter().filter(|c| c.data.len() == n) {
        let weights = (c.data.iter().enumerate())
            .map(|(i, &v)| (i as u32, f64::from(v)))
            .collect();
        mesh.attributes
            .point_weights
            .insert(c.name.clone(), weights);
    }
}
