//! Turns Water forces into the physics crate's floating forces
//! (`operandi_physics::water_float`). Part of the adapter
//! (`physics_adapter.rs`), read at the solver's start frame.
//!
//! A Water force names an item with an Ocean op (physics_ocean.rs): the
//! sea it floats bodies on is that op's, at the item's world height. A
//! force without one floats them on flat water at its own height, flowing
//! at its Speed along its own Z axis (a lake, a river).
use std::collections::BTreeSet;

use glam::DVec3;
use operandi_physics as op;
use operandi_physics::solver_world::WorldDesc;
use operandi_physics::water_float::{FLOAT_KIND, FloatDesc, WaterRef};
use operandi_physics::water_wake::WakeDesc;

use crate::physics_adapter::SolverSetup;
use crate::physics_forces::{ForceType, PhysicsForce};
use crate::{Item, Result, Scene};

/// How many sample points a side each collider gets.
const SAMPLES: u32 = 6;

/// Adds a floating force for every enabled Water force that reaches one
/// of this solver's dynamic bodies or particle systems, and the oceans
/// they read.
pub(crate) fn add_floats(start: &Scene, out: &mut SolverSetup) {
    let dynamic: BTreeSet<u64> = (out.setup.bodies.iter())
        .filter(|b| b.kind == op::BodyKind::Dynamic)
        .map(|b| b.id.0)
        .collect();
    if dynamic.is_empty() && out.setup.particles.is_empty() {
        return;
    }
    for item in &start.items {
        let Some(f) = item
            .physics_force()
            .filter(|f| f.enabled && f.kind == ForceType::Water)
        else {
            continue;
        };
        let world = float_desc(start, item, f, &dynamic, out).and_then(|d| {
            d.map(|d| WorldDesc::new(FLOAT_KIND, item.id, &d).map_err(|e| e.to_string()))
                .transpose()
        });
        match world {
            Ok(Some(world)) => out.setup.worlds.push(world),
            Ok(None) => {}
            Err(e) => out.problems.push(format!("{}: {e}", item.name)),
        }
    }
}

fn float_desc(
    scene: &Scene,
    item: &Item,
    f: &PhysicsForce,
    dynamic: &BTreeSet<u64>,
    out: &SolverSetup,
) -> Result<Option<FloatDesc>> {
    let (bodies, systems) = if f.bodies.is_empty() {
        (None, None)
    } else {
        let mine: Vec<op::BodyId> = (f.bodies.iter())
            .flat_map(|b| out.replicas.get(b).cloned().unwrap_or_else(|| vec![*b]))
            .filter(|b| dynamic.contains(b))
            .map(op::BodyId)
            .collect();
        let systems: Vec<op::ParticleSystemId> = (out.setup.particles.iter())
            .map(|p| p.id)
            .filter(|p| f.bodies.contains(&p.0))
            .collect();
        if mine.is_empty() && systems.is_empty() {
            return Ok(None);
        }
        (Some(mine), (!systems.is_empty()).then_some(systems))
    };
    let water = match f.water {
        Some(id) => {
            let sea = scene.item(id).ok_or("its Water Surface item is missing")?;
            let desc =
                crate::physics::physics_ocean::ocean_of(scene, sea, id).ok_or_else(|| {
                    format!(
                        "{} has no Ocean op to float on (a Shallow Water floats its own bodies)",
                        sea.name
                    )
                })?;
            WaterRef::Ocean(Box::new(desc))
        }
        None => {
            let (_, rotation, position) =
                crate::physics_force_adapter::frame_parts(scene, item.id)?;
            let current = rotation * DVec3::Z * f.speed;
            WaterRef::Flat {
                height: position.y as f32,
                velocity: current.as_vec3().to_array(),
            }
        }
    };
    Ok(Some(FloatDesc {
        water,
        bodies,
        systems,
        density: f.water_density as f32,
        drag: f.water_drag as f32,
        strength: f.strength.max(0.0) as f32,
        samples: SAMPLES,
        wake: wake_desc(scene, item, f)?,
    }))
}

/// The force's wake, a square around the force item's place.
fn wake_desc(scene: &Scene, item: &Item, f: &PhysicsForce) -> Result<Option<WakeDesc>> {
    let Some(w) = &f.wake else {
        return Ok(None);
    };
    let (_, _, at) = crate::physics_force_adapter::frame_parts(scene, item.id)?;
    let desc = WakeDesc {
        center: [at.x as f32, at.z as f32],
        size: w.size as f32,
        cell: w.cell as f32,
        damping: w.damping as f32,
        strength: 1.0,
    };
    Ok(Some(desc))
}

/// Every Water force's wake in `sims` at `frame`, by force item (the
/// float world's id); none at or before a solver's start.
pub(crate) fn wakes_at<'a>(
    sims: impl Iterator<Item = &'a op::Simulation>,
    frame: i64,
) -> crate::physics::physics_shown::WaterWakes {
    use crate::physics::physics_shown::{WakeGrid, WaterWakes};
    use operandi_physics::water_wake::WAKE;
    let mut out = std::collections::BTreeMap::new();
    for sim in sims {
        let s = &sim.setup().settings;
        if frame <= i64::from(s.frame_start) {
            continue;
        }
        let at = frame.min(i64::from(s.frame_end)) as i32;
        let Some(view) = sim.frame(at) else {
            continue;
        };
        for w in view.state.worlds.iter().filter(|w| w.kind == FLOAT_KIND) {
            let Some(g) = w.grids.iter().find(|g| g.values.get(WAKE).is_some()) else {
                continue;
            };
            let heights = g.values.get(WAKE).unwrap_or_default().to_vec();
            out.insert(
                w.id,
                std::sync::Arc::new(WakeGrid {
                    origin: [f64::from(g.origin[0]), f64::from(g.origin[2])],
                    cell: f64::from(g.cell),
                    side: g.dims[0] as usize,
                    heights,
                }),
            );
        }
    }
    WaterWakes::new(out)
}
