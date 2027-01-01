//! Turns World items (physics_world.rs) into the physics crate's worlds
//! (`WorldDesc`, operandi-physics solver_world.rs). Part of the adapter
//! (`physics_adapter.rs`), after the bodies: a link to a body of the same
//! solver carries its body id, so the world can follow it.
use std::collections::BTreeMap;

use glam::DMat4;
use op::solver_world::{ItemDesc, ItemPlace, Link, Mesh, WorldDesc};
use operandi_physics as op;
use serde_json::Value;

use crate::Result;
use crate::physics::physics_world::WorldItem;
use crate::physics::physics_world_kinds::WorldKind;
use crate::physics_adapter::SolverSetup;
use crate::scene::{Item, Scene};

/// Adds every enabled World item of a kind this build has that runs in
/// `solver`, from `start`, the scene at the start frame. One that can't be
/// set up is left out and named in the solver's problems.
/// `scene` is the scene unposed, for the links' motion over the run.
pub(crate) fn add_worlds(start: &Scene, scene: &Scene, solver: u64, out: &mut SolverSetup) {
    let worlds: Vec<(&Item, &WorldItem, &WorldKind)> = (start.world_items())
        .filter(|item| start.solver_of_world(item) == Some(solver))
        .filter_map(|item| Some((item, item.world_item()?, start.world_kind(item)?)))
        .collect();
    let moving: Vec<u64> = (worlds.iter())
        .flat_map(|(_, w, _)| w.links.iter().copied())
        .filter(|id| !out.setup.bodies.iter().any(|b| b.id.0 == *id))
        .collect();
    let tracks = match link_tracks(scene, &out.setup.settings, &moving) {
        Ok(tracks) => tracks,
        Err(e) => {
            out.problems
                .push(format!("a simulation's linked items: {e}"));
            BTreeMap::new()
        }
    };
    for (item, w, kind) in worlds {
        match world_desc(start, item, w, kind, out, &tracks) {
            Ok(desc) => out.setup.worlds.push(desc),
            Err(e) => out.problems.push(format!("{}: {e}", item.name)),
        }
    }
}

/// The world pose of each of `items` at every frame of the run, for the
/// ones that move; nothing when the scene has no animation.
fn link_tracks(
    scene: &Scene,
    settings: &op::SolverSettings,
    items: &[u64],
) -> Result<BTreeMap<u64, Vec<op::Pose>>> {
    let mut poses: BTreeMap<u64, Vec<op::Pose>> = BTreeMap::new();
    if scene.animation.channels.is_empty() || items.is_empty() {
        return Ok(poses);
    }
    let rate = scene.time.rate;
    for frame in settings.frame_start..=settings.frame_end {
        let posed = crate::animation::evaluate_at(scene, rate.tick_of(frame.into()));
        for &id in items {
            let (_, rotation, position) = crate::physics_adapter::world_parts(&posed, id)?;
            let pose = crate::physics_adapter::pose(position, rotation);
            poses.entry(id).or_default().push(pose);
        }
    }
    poses.retain(|_, track| track.windows(2).any(|w| w[0] != w[1]));
    Ok(poses)
}

fn world_desc(
    scene: &Scene,
    item: &Item,
    w: &WorldItem,
    kind: &WorldKind,
    out: &SolverSetup,
    tracks: &BTreeMap<u64, Vec<op::Pose>>,
) -> Result<WorldDesc> {
    let world = scene.world_matrix(item.id)?;
    let links = (w.links.iter())
        .map(|&id| link(scene, id, out, tracks))
        .collect::<Result<Vec<_>>>()?;
    let extra = match kind.extra {
        Some(extra) => extra(scene, item)?,
        None => Value::Null,
    };
    let desc = ItemDesc {
        settings: w.settings.clone(),
        item: place(item, world),
        mesh: kind.takes_mesh.then(|| mesh_of(item, world)),
        links,
        extra,
    };
    WorldDesc::new(kind.kind, item.id, &desc).map_err(|e| e.to_string())
}

/// Where `item` is: its world matrix and its mesh's world bounds.
fn place(item: &Item, world: DMat4) -> ItemPlace {
    let mut bounds = [[0.0f32; 3]; 2];
    let points = item
        .mesh
        .vertices
        .iter()
        .map(|p| world.transform_point3(*p));
    let mut seen = false;
    for p in points {
        let p = p.as_vec3().to_array();
        for k in 0..3 {
            if !seen || p[k] < bounds[0][k] {
                bounds[0][k] = p[k];
            }
            if !seen || p[k] > bounds[1][k] {
                bounds[1][k] = p[k];
            }
        }
        seen = true;
    }
    ItemPlace {
        matrix: world.to_cols_array(),
        bounds,
    }
}

/// A linked item: its body in this setup, when it is one, and its mesh in
/// that body's frame (scaled as its collider is), else world space.
fn link(
    scene: &Scene,
    id: u64,
    out: &SolverSetup,
    tracks: &BTreeMap<u64, Vec<op::Pose>>,
) -> Result<Link> {
    let item = scene
        .item(id)
        .ok_or_else(|| format!("item {id} it reads is gone"))?;
    let body = (out.setup.bodies.iter())
        .find(|b| b.id.0 == id)
        .map(|b| b.id);
    let to = match body {
        Some(_) => {
            let (scale, _, _) = crate::physics_force_adapter::frame_parts(scene, id)?;
            DMat4::from_scale(scale)
        }
        None => scene.world_matrix(id)?,
    };
    let mesh = (item.is_mesh() && !item.mesh.vertices.is_empty()).then(|| mesh_of(item, to));
    Ok(Link {
        item: id,
        body,
        first_frame: out.setup.settings.frame_start,
        poses: match tracks.get(&id) {
            Some(track) => track.clone(),
            None => {
                let (_, rotation, position) = crate::physics_adapter::world_parts(scene, id)?;
                vec![crate::physics_adapter::pose(position, rotation)]
            }
        },
        mesh,
    })
}

/// `item`'s mesh moved by `to`: points, triangles (fans of its polygons)
/// and its weight maps, one value per point (0 where a point has none).
fn mesh_of(item: &Item, to: DMat4) -> Mesh {
    let mesh = &item.mesh;
    let positions = (mesh.vertices.iter())
        .map(|p| to.transform_point3(*p).as_vec3().to_array())
        .collect();
    let mut triangles = Vec::new();
    let mut uvs = Vec::new();
    // Texture coordinates only when every face has one per corner.
    let with_uvs =
        (mesh.faces.iter()).all(|f| f.uv.as_ref().is_some_and(|uv| uv.len() == f.vertices.len()));
    for face in &mesh.faces {
        let Some((&first, rest)) = face.vertices.split_first() else {
            continue;
        };
        for (k, pair) in rest.windows(2).enumerate() {
            triangles.push([first, pair[0], pair[1]]);
            if let Some(uv) = face.uv.as_ref().filter(|_| with_uvs) {
                for c in [0, k + 1, k + 2] {
                    uvs.push(uv[c].as_vec2().to_array());
                }
            }
        }
    }
    let n = mesh.vertices.len();
    let mut values = op::values::Values::default();
    for (name, map) in &mesh.attributes.typed_maps {
        if !map.kind.starts_with("weight") || map.dimension != 1 {
            continue;
        }
        let mut data = vec![0.0f32; n];
        for (&v, w) in &map.points {
            if let (Some(slot), Some(&w)) = (data.get_mut(v as usize), w.first()) {
                *slot = w as f32;
            }
        }
        values.channels.push(op::values::Channel {
            name: name.clone(),
            data,
        });
    }
    for (name, weights) in &mesh.attributes.point_weights {
        if values.get(name).is_some() {
            continue;
        }
        let mut data = vec![0.0f32; n];
        for (&v, &w) in weights {
            if let Some(slot) = data.get_mut(v as usize) {
                *slot = w as f32;
            }
        }
        values.channels.push(op::values::Channel {
            name: name.clone(),
            data,
        });
    }
    Mesh {
        item: None,
        positions,
        triangles,
        values,
        uvs,
    }
}
