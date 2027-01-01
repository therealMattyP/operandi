//! Turns cloth items into the physics crate's cloth (physics stage 6,
//! core side). Part of the adapter (`physics_adapter.rs`): read at the
//! solver's start frame, with the item's own animation sampled once per
//! frame for its pinned points.
use std::collections::BTreeMap;

use operandi_physics as op;

use crate::physics_adapter::{SolverSetup, pose};
use crate::physics_cloth::{ClothSettings, pinned_points, weighted_points};
use crate::physics_force_adapter::frame_parts;
use crate::{Item, Result, Scene};

/// Adds every enabled cloth of solver `solver_id`. `start` is the scene
/// at the start frame; `scene` the scene to animate pins from.
pub(crate) fn add_cloths(
    start: &Scene,
    scene: &Scene,
    solver_id: u64,
    out: &mut SolverSetup,
) -> Result<()> {
    let mut moving = Vec::new();
    for item in start.cloths() {
        let c = item.cloth().expect("filtered");
        if !c.enabled || start.solver_of_cloth(item) != Some(solver_id) {
            continue;
        }
        let frames = (out.setup.settings.frame_start, out.setup.settings.frame_end);
        let ridden = cloth_desc(start, item, c, &out.setup.settings).and_then(|mut d| {
            if let Some(surface) = c.ride_on {
                crate::physics_cloth_surface::add_surface_track(scene, &mut d, surface, frames)?;
            }
            Ok(d)
        });
        match ridden {
            Ok(desc) => {
                if !desc.pinned.is_empty() && desc.surface.is_none() {
                    moving.push(item.id);
                }
                out.setup.cloths.push(desc);
            }
            Err(e) => out.problems.push(format!("{}: {e}", item.name)),
        }
    }
    add_pin_tracks(scene, out, &moving)
}

fn cloth_desc(
    scene: &Scene,
    item: &Item,
    c: &ClothSettings,
    settings: &op::SolverSettings,
) -> Result<op::ClothDesc> {
    let world = scene.world_matrix(item.id)?;
    let mesh = &item.mesh;
    let points: Vec<op::Vec3> = mesh
        .vertices
        .iter()
        .map(|p| world.transform_point3(*p).as_vec3().to_array())
        .collect();
    if !points.iter().flatten().all(|v| v.is_finite()) {
        return Err("a point isn't finite".into());
    }
    let mut triangles = Vec::new();
    // Polylines and two-point polygons are ropes; each span once.
    let mut lines = std::collections::BTreeSet::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        if mesh.is_polyline(f) || face.vertices.len() == 2 {
            for (a, b) in mesh.element_spans(f) {
                if a != b {
                    lines.insert([a.min(b), a.max(b)]);
                }
            }
            continue;
        }
        if face.vertices.len() < 3 {
            continue;
        }
        let first = face.vertices[0];
        for pair in face.vertices[1..].windows(2) {
            if first != pair[0] && pair[0] != pair[1] && first != pair[1] {
                triangles.push([first, pair[0], pair[1]]);
            }
        }
    }
    if triangles.is_empty() && lines.is_empty() {
        return Err("a cloth needs polygons or lines".into());
    }
    let (_, rotation, position) = frame_parts(scene, item.id)?;
    let mut d = op::ClothDesc::new(op::ClothId(item.id), points, triangles);
    d.attachments = (c.attachments.iter())
        .map(|a| op::ClothAttachment {
            body: op::BodyId(a.body),
            points: weighted_points(mesh, &a.map),
        })
        .filter(|a| !a.points.is_empty())
        .collect();
    // An attached point rides on its body, not on the item.
    let held: std::collections::BTreeSet<u32> = d
        .attachments
        .iter()
        .flat_map(|a| a.points.iter().copied())
        .collect();
    d.pinned = pinned_points(mesh)
        .into_iter()
        .filter(|p| !held.contains(p))
        .collect();
    d.frame = pose(position, rotation);
    d.track_first_frame = settings.frame_start;
    d.mass_per_area = c.mass_per_area as f32;
    d.stretch_compliance = c.stretch as f32;
    d.bend_compliance = c.bend as f32;
    d.strain_limit = (c.strain_limit > 0.0).then_some(c.strain_limit as f32);
    d.tethers = c.tethers;
    d.pressure = (c.pressure > 0.0).then_some(c.pressure as f32);
    d.drag_normal = c.drag as f32;
    d.drag_tangent = c.drag_along as f32;
    d.damping = c.damping as f32;
    d.gravity_scale = c.gravity_scale as f32;
    d.collide = c.collide;
    d.thickness = c.thickness as f32;
    d.friction = c.friction as f32;
    d.self_collide = c.self_collide;
    d.push_bodies = c.push_bodies;
    d.meet_cloths = Some(c.meet_cloths);
    d.substeps = c.substeps;
    d.lines = lines.into_iter().collect();
    d.mass_per_length = c.mass_per_length as f32;
    d.shape_stiffness = c.shape as f32;
    d.solver = match c.method {
        crate::physics_cloth::ClothMethod::Xpbd => op::ClothSolver::Xpbd,
        crate::physics_cloth::ClothMethod::Vbd => op::ClothSolver::Vbd { passes: c.passes },
    };
    d.values = crate::physics_values::to_physics(&c.values);
    let guides = weighted_points(mesh, crate::meshop_strand_grow::GUIDES_MAP);
    d.strands = crate::physics_strands::StrandEdit::to_physics(&c.strands, c.bend, guides);
    if c.solid.on {
        let solid = op::SolidDesc {
            cell: c.solid.tet_size as f32,
            density: c.solid.density as f32,
            stiffness: c.solid.stiffness as f32,
            poisson: c.solid.poisson as f32,
            cage: c.solid.cage,
            ..op::SolidDesc::new(c.solid.tet_size as f32)
        };
        d.extensions.push(solid.extension());
    }
    d.start_velocity = c.velocity.as_vec3().to_array();
    Ok(d)
}

/// Samples each pinned cloth's item once per frame and gives the ones
/// that move a track. Nothing to do when the scene has no animation.
fn add_pin_tracks(scene: &Scene, out: &mut SolverSetup, items: &[u64]) -> Result<()> {
    if items.is_empty() || scene.animation.channels.is_empty() {
        return Ok(());
    }
    let settings = &out.setup.settings;
    let rate = scene.time.rate;
    let mut poses: BTreeMap<u64, Vec<op::Pose>> = BTreeMap::new();
    for frame in settings.frame_start..=settings.frame_end {
        let posed = crate::animation::evaluate_at(scene, rate.tick_of(frame.into()));
        for &id in items {
            let (_, rotation, position) = frame_parts(&posed, id)?;
            poses.entry(id).or_default().push(pose(position, rotation));
        }
    }
    for cloth in &mut out.setup.cloths {
        if let Some(track) = poses
            .get(&cloth.id.0)
            .filter(|t| t.windows(2).any(|w| w[0] != w[1]))
        {
            cloth.track = track.clone();
        }
    }
    Ok(())
}
