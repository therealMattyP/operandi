//! Turns Particles and Particle Emitter items into the physics crate's
//! particle systems (physics stage 4, core side). Part of the adapter
//! (`physics_adapter.rs`): read at the solver's start frame, with
//! animated emitters sampled once per frame.
use std::collections::BTreeMap;

use glam::DVec3;
use operandi_physics as op;

use crate::physics_adapter::{SolverSetup, pose, scaled_mesh};
use crate::physics_force_adapter::frame_parts;
use crate::physics_particles::{EmitterShape, ParticleEmitter, ParticleSystem};
use crate::{Item, Result, Scene};

/// Adds every enabled Particles item of solver `solver_id` with the
/// emitters that feed it. `start` is the scene at the start frame;
/// `scene` the scene to animate emitters from.
pub(crate) fn add_particles(
    start: &Scene,
    scene: &Scene,
    solver_id: u64,
    out: &mut SolverSetup,
) -> Result<()> {
    let systems: Vec<&Item> = start
        .particle_systems()
        .filter(|i| i.particles().is_some_and(|s| s.enabled))
        .filter(|i| start.solver_of_particles(i) == Some(solver_id))
        .collect();
    if systems.is_empty() {
        return Ok(());
    }
    let ids: Vec<u64> = systems.iter().map(|i| i.id).collect();
    // Emitters whose frame follows an item: (emitter, item it follows).
    let mut animated: Vec<(u64, u64)> = Vec::new();
    for item in &systems {
        let s = item.particles().expect("filtered");
        let mut desc = system_desc(item.id, s);
        for e_item in start.particle_emitters() {
            if start.system_of_emitter(e_item) != Some(item.id) {
                continue;
            }
            let e = e_item.particle_emitter().expect("filtered");
            if !e.enabled {
                continue;
            }
            match emitter_desc(start, e_item, e, item.id, &ids, &out.setup.settings) {
                Ok((d, follows)) => {
                    desc.emitters.push(d);
                    animated.push((e_item.id, follows));
                }
                Err(err) => out.problems.push(format!("{}: {err}", e_item.name)),
            }
        }
        out.setup.particles.push(desc);
    }
    add_tracks(scene, out, &animated)
}

fn system_desc(id: u64, s: &ParticleSystem) -> op::ParticleSystemDesc {
    op::ParticleSystemDesc {
        id: op::ParticleSystemId(id),
        emitters: Vec::new(),
        radius: s.radius as f32,
        mass: s.mass as f32,
        drag: s.drag as f32,
        gravity_scale: s.gravity_scale as f32,
        collide: s.collide,
        bounce: s.bounce as f32,
        friction: s.friction as f32,
        roll: s.roll,
        die_on_hit: s.die_on_hit,
        max_particles: s.max_particles,
        prototypes: s.prototypes.max(1),
        seed: u64::from(s.seed),
    }
}

/// The crate's emitter for one item, and the item whose frame it
/// follows (itself, or its Surface mesh).
fn emitter_desc(
    scene: &Scene,
    item: &Item,
    e: &ParticleEmitter,
    system: u64,
    systems: &[u64],
    settings: &op::SolverSettings,
) -> Result<(op::EmitterDesc, u64)> {
    let mut follows = item.id;
    let (scale, rotation, position) = frame_parts(scene, item.id)?;
    let size = DVec3::from_array(e.extent) * scale;
    let mut frame = pose(position, rotation);
    let source = match e.shape {
        EmitterShape::Point => op::EmitterSource::Point,
        EmitterShape::Sphere => op::EmitterSource::Sphere {
            radius: size.x as f32,
        },
        EmitterShape::Box => op::EmitterSource::Box {
            half_extents: size.as_vec3().to_array(),
        },
        EmitterShape::Disc => op::EmitterSource::Disc {
            radius: size.x as f32,
        },
        EmitterShape::Surface => {
            let mesh_id = e.surface.ok_or("pick the mesh it emits from (Surface)")?;
            let mesh = scene
                .item(mesh_id)
                .filter(|i| i.is_mesh() && !i.is_particles())
                .ok_or("its Surface isn't a mesh item")?;
            let (scale, rotation, position) = frame_parts(scene, mesh_id)?;
            let (points, triangles) = scaled_mesh(mesh, scale);
            if triangles.is_empty() {
                return Err("its Surface mesh has no polygons".into());
            }
            frame = pose(position, rotation);
            follows = mesh_id;
            op::EmitterSource::Surface {
                triangles: triangles
                    .iter()
                    .map(|t| t.map(|v| points[v as usize]))
                    .collect(),
            }
        }
        EmitterShape::Impacts => op::EmitterSource::Impacts {
            min_impulse: e.min_impulse as f32,
        },
        EmitterShape::Breaks => op::EmitterSource::Breaks,
        EmitterShape::Hits | EmitterShape::Deaths => {
            let from = e.events_from.unwrap_or(system);
            if !systems.contains(&from) {
                return Err("its Event System isn't a Particles item of this solver".into());
            }
            let system = op::ParticleSystemId(from);
            if e.shape == EmitterShape::Hits {
                op::EmitterSource::ParticleHits { system }
            } else {
                op::EmitterSource::ParticleDeaths { system }
            }
        }
    };
    let frame_of = |f: Option<i64>, or: i32| -> Result<i32> {
        f.map_or(Ok(or), |f| {
            i32::try_from(f).map_err(|_| "its frame range is too large".to_string())
        })
    };
    let first = frame_of(e.start, settings.frame_start)?;
    let last = frame_of(e.end, settings.frame_end)?;
    if last < first {
        return Err("its start frame is after its end frame".into());
    }
    let mut d = op::EmitterDesc::new(op::EmitterId(item.id), frame, first, last);
    d.source = source;
    d.track_first_frame = settings.frame_start;
    d.rate = e.rate as f32;
    d.burst = e.burst;
    d.speed = e.speed as f32;
    d.speed_random = e.speed_random as f32;
    d.spread = e.spread.to_radians() as f32;
    d.inherit = e.inherit as f32;
    d.lifetime = e.lifetime as f32;
    d.lifetime_random = e.lifetime_random as f32;
    d.size = e.size as f32;
    d.size_random = e.size_random as f32;
    d.spin = e.spin as f32;
    d.random_rotation = e.random_rotation;
    Ok((d, follows))
}

/// Samples the items emitters follow once per frame and gives the ones
/// that move a track, and the ones whose keyed Emission Rate changes
/// (physics_emitter_channels.rs) a rate per frame. Nothing to do when the
/// scene has no animation.
fn add_tracks(scene: &Scene, out: &mut SolverSetup, animated: &[(u64, u64)]) -> Result<()> {
    if animated.is_empty() || scene.animation.channels.is_empty() {
        return Ok(());
    }
    let settings = &out.setup.settings;
    let rate = scene.time.rate;
    let mut items: Vec<u64> = animated.iter().map(|&(_, follows)| follows).collect();
    items.sort_unstable();
    items.dedup();
    let mut poses: BTreeMap<u64, Vec<op::Pose>> = BTreeMap::new();
    let mut rates: BTreeMap<u64, Vec<f32>> = BTreeMap::new();
    for frame in settings.frame_start..=settings.frame_end {
        let posed = crate::animation::evaluate_at(scene, rate.tick_of(frame.into()));
        for &id in &items {
            let (_, rotation, position) = frame_parts(&posed, id)?;
            poses.entry(id).or_default().push(pose(position, rotation));
        }
        for &(id, _) in animated {
            if let Some(e) = posed.item(id).and_then(|i| i.particle_emitter()) {
                rates.entry(id).or_default().push((e.rate as f32).max(0.0));
            }
        }
    }
    for system in &mut out.setup.particles {
        for emitter in &mut system.emitters {
            if let Some(r) = rates
                .remove(&emitter.id.0)
                .filter(|r| r.windows(2).any(|w| w[0] != w[1]))
            {
                emitter.rates = r;
            }
            let Some(&(_, follows)) = animated.iter().find(|(e, _)| *e == emitter.id.0) else {
                continue;
            };
            if let Some(track) = poses
                .get(&follows)
                .filter(|t| t.windows(2).any(|w| w[0] != w[1]))
            {
                emitter.track = track.clone();
            }
        }
    }
    Ok(())
}
