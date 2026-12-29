//! Turns Dynamics Force items and body goals into the physics crate's
//! forces and goals (physics stage 3, core side). Part of the adapter
//! (`physics_adapter.rs`): read at the solver's start frame, with
//! animated force and goal items sampled once per frame.
use std::collections::{BTreeMap, BTreeSet};

use glam::{DQuat, DVec3};
use operandi_physics as op;

use crate::physics_adapter::{SolverSetup, pose, world_parts};
use crate::physics_forces::{FalloffCurve, FalloffKind, ForceType, PhysicsForce};
use crate::physics_items::BodyRole;
use crate::{Item, Result, Scene};

/// Adds every enabled force that reaches a dynamic body or particle
/// system of this solver, and the goals of its dynamic bodies. `start` is the scene at the start
/// frame; `scene` the scene to animate tracks from.
pub(crate) fn add_forces_and_goals(
    start: &Scene,
    scene: &Scene,
    out: &mut SolverSetup,
) -> Result<()> {
    let dynamic: Vec<u64> = out
        .setup
        .bodies
        .iter()
        .filter(|b| b.kind == op::BodyKind::Dynamic)
        .map(|b| b.id.0)
        .collect();
    // What forces may push: dynamic bodies, particle systems, cloth,
    // Material Bodies, liquid, whitewater and smoke (each solver applies
    // them).
    let mut pushed = dynamic.clone();
    pushed.extend(out.setup.particles.iter().map(|p| p.id.0));
    pushed.extend(out.setup.cloths.iter().map(|c| c.id.0));
    pushed.extend(out.setup.mpms.iter().map(|m| m.id.0));
    pushed.extend(out.setup.flips.iter().map(|f| f.id.0));
    pushed.extend(out.setup.whitewaters.iter().map(|w| w.id.0));
    pushed.extend(out.setup.smokes.iter().map(|s| s.id.0));
    if pushed.is_empty() {
        return Ok(());
    }
    // Looked up once per listed body: a set, as an Instancer's copies
    // can be thousands of bodies.
    let pushed: BTreeSet<u64> = pushed.into_iter().collect();
    let replicas = out.replicas.clone();
    let mut animated = Vec::new();
    let mut goal_items = Vec::new();
    for item in &start.items {
        let Some(f) = item.physics_force() else {
            continue;
        };
        // Water forces float bodies (physics_water_adapter.rs).
        if !f.enabled || f.kind == ForceType::Water {
            continue;
        }
        match force_desc(
            start,
            item,
            f,
            (&pushed, &replicas),
            (&out.setup.smokes, &out.setup.flips),
        ) {
            Ok(Some(desc)) => {
                out.setup.forces.push(desc);
                animated.push(item.id);
            }
            Ok(None) => {}
            Err(e) => out.problems.push(format!("{}: {e}", item.name)),
        }
    }
    for item in &start.items {
        let Some(body) = item.physics_body() else {
            continue;
        };
        let Some(goal) = body.goal else {
            continue;
        };
        if body.role != BodyRole::Dynamic || !dynamic.contains(&item.id) {
            continue;
        }
        if goal == item.id {
            out.problems
                .push(format!("{}: a body can't be its own goal", item.name));
            continue;
        }
        let Ok((_, rotation, position)) = world_parts(start, goal) else {
            out.problems
                .push(format!("{}: its goal item is missing", item.name));
            continue;
        };
        out.setup.goals.push(op::GoalDesc {
            body: op::BodyId(item.id),
            first_frame: out.setup.settings.frame_start,
            poses: vec![pose(position, rotation)],
            stiffness: body.goal_stiffness as f32,
            damping: body.goal_damping as f32,
            angular_stiffness: if body.goal_turn {
                body.goal_stiffness as f32
            } else {
                0.0
            },
            angular_damping: if body.goal_turn {
                body.goal_damping as f32
            } else {
                0.0
            },
        });
        animated.push(goal);
        goal_items.push((item.id, goal));
    }
    add_tracks(scene, out, &animated, &goal_items)
}

/// The crate's force for one item; `None` when it reaches none of this
/// solver's dynamic bodies and particle systems (`pushed`). A Smoke Flow
/// force reads one of the solver's smoke domains or liquids.
fn force_desc(
    scene: &Scene,
    item: &Item,
    f: &PhysicsForce,
    (pushed, replicas): (&BTreeSet<u64>, &BTreeMap<u64, Vec<u64>>),
    smokes: Simulated,
) -> Result<Option<op::ForceDesc>> {
    let bodies = if f.bodies.is_empty() {
        None
    } else {
        // An Instancer in the list stands for its copies' bodies.
        let mine: Vec<op::BodyId> = f
            .bodies
            .iter()
            .flat_map(|b| match replicas.get(b) {
                Some(copies) => copies.clone(),
                None => vec![*b],
            })
            .filter(|b| pushed.contains(b))
            .map(op::BodyId)
            .collect();
        if mine.is_empty() {
            return Ok(None);
        }
        Some(mine)
    };
    let (scale, rotation, position) = frame_parts(scene, item.id)?;
    let surface = match f.kind {
        ForceType::Surface => Some(surface(scene, f, rotation, position)?),
        _ => None,
    };
    Ok(Some(op::ForceDesc {
        id: op::ForceId(item.id),
        kind: kind(scene, f, smokes)?,
        frame: pose(position, rotation),
        strength: f.strength as f32,
        per_mass: f.per_mass,
        falloff: falloff(f, scale),
        bodies,
        track: None,
        surface,
        by_value: f.by_value.clone(),
    }))
}

/// A Surface force's mesh at the start frame, in the force item's space
/// (its place and turn; the mesh rides the force item if that moves).
fn surface(
    scene: &Scene,
    f: &PhysicsForce,
    rotation: DQuat,
    position: DVec3,
) -> Result<op::ForceSurface> {
    let mesh = f
        .surface
        .and_then(|id| scene.item(id))
        .filter(|i| i.is_mesh())
        .ok_or("a Surface force needs a mesh in Surface")?;
    let shape = crate::physics_continua_adapter::world_triangles(scene, mesh)
        .map_err(|_| format!("{} has no polygons to pull to", mesh.name))?;
    let unturn = rotation.inverse();
    let points = (shape.points.iter())
        .map(|p| {
            let local = unturn * (DVec3::from_array(p.map(f64::from)) - position);
            local.as_vec3().to_array()
        })
        .collect();
    Ok(op::ForceSurface {
        points,
        triangles: shape.triangles,
    })
}

/// A Smoke Flow force's kind: the Smoke Domain whose air it reads, or the
/// liquid whose flow it reads (liquid_field.rs), which must be one this
/// solver simulates.
fn flow(scene: &Scene, f: &PhysicsForce, (smokes, flips): Simulated) -> Result<op::ForceKind> {
    let id = f
        .domain
        .ok_or("a Flow force needs a Smoke Domain or a liquid in Flow Source")?;
    let name = scene
        .item(id)
        .map_or("its Smoke Domain", |i| i.name.as_str());
    if smokes.iter().any(|s| s.id.0 == id) {
        return Ok(op::ForceKind::Flow {
            domain: op::SmokeId(id),
        });
    }
    if flips.iter().any(|l| l.id.0 == id) {
        return Ok(op::ForceKind::LiquidFlow {
            liquid: op::FlipId(id),
        });
    }
    Err(format!(
        "{name} isn't a Smoke Domain this solver simulates, nor a liquid"
    ))
}

/// The smoke domains and liquids of the solver a force reads.
type Simulated<'a> = (&'a [op::SmokeDesc], &'a [op::FlipDesc]);

/// An item's world scale, turn and place; a force item may be flat.
pub(crate) fn frame_parts(scene: &Scene, id: u64) -> Result<(DVec3, DQuat, DVec3)> {
    let (scale, rotation, position) = scene.world_matrix(id)?.to_scale_rotation_translation();
    if !position.is_finite() {
        return Err("its place isn't finite".into());
    }
    let rotation = if rotation.is_finite() && rotation.length() > 0.5 {
        rotation.normalize()
    } else {
        DQuat::IDENTITY
    };
    Ok((scale.abs(), rotation, position))
}

fn kind(scene: &Scene, f: &PhysicsForce, smokes: Simulated) -> Result<op::ForceKind> {
    Ok(match f.kind {
        ForceType::Directional => op::ForceKind::Directional,
        ForceType::Wind => op::ForceKind::Wind {
            speed: f.speed as f32,
        },
        ForceType::Radial => op::ForceKind::Radial,
        ForceType::Newton => op::ForceKind::Newton {
            softening: f.softening as f32,
        },
        ForceType::Drag => op::ForceKind::Drag {
            angular: f.spin_drag as f32,
        },
        ForceType::Vortex => op::ForceKind::Vortex {
            inward: f.inward as f32,
        },
        ForceType::Turbulence => op::ForceKind::Turbulence {
            frequency: f.frequency as f32,
            octaves: f.octaves,
            seed: u64::from(f.seed),
            speed: f.speed as f32,
        },
        ForceType::Surface => op::ForceKind::Surface {
            softening: f.softening as f32,
        },
        ForceType::Flow => flow(scene, f, smokes)?,
        ForceType::Water => return Err("a Water force floats bodies; it isn't a push".into()),
    })
}

/// The falloff in world size: the item's scale stretches it.
fn falloff(f: &PhysicsForce, scale: DVec3) -> Option<op::ForceFalloff> {
    let size = DVec3::from_array(f.falloff_size) * scale;
    let tiny = |v: f64| (v as f32).max(1.0e-6);
    let region = match f.falloff {
        FalloffKind::None => return None,
        FalloffKind::Sphere => op::FalloffRegion::Sphere {
            radius: tiny(size.x),
        },
        FalloffKind::Box => op::FalloffRegion::Box {
            half_extents: [tiny(size.x), tiny(size.y), tiny(size.z)],
        },
        FalloffKind::Cylinder => op::FalloffRegion::Cylinder {
            radius: tiny(size.x),
            half_height: tiny(size.y),
        },
        FalloffKind::Linear => op::FalloffRegion::Linear {
            length: tiny(size.y),
        },
    };
    Some(op::ForceFalloff {
        region,
        curve: match f.curve {
            FalloffCurve::Linear => op::FalloffCurve::Linear,
            FalloffCurve::EaseIn => op::FalloffCurve::EaseIn,
            FalloffCurve::EaseOut => op::FalloffCurve::EaseOut,
            FalloffCurve::Smooth => op::FalloffCurve::Smooth,
        },
        invert: f.invert,
    })
}

/// Samples animated force and goal items once per frame and gives the
/// ones that move, or whose keyed strength changes, a track. Nothing to
/// do when the scene has no animation.
fn add_tracks(
    scene: &Scene,
    out: &mut SolverSetup,
    items: &[u64],
    goal_items: &[(u64, u64)],
) -> Result<()> {
    if items.is_empty() || scene.animation.channels.is_empty() {
        return Ok(());
    }
    let settings = &out.setup.settings;
    let rate = scene.time.rate;
    let mut poses: BTreeMap<u64, Vec<op::Pose>> = BTreeMap::new();
    let mut strengths: BTreeMap<u64, Vec<f32>> = BTreeMap::new();
    for frame in settings.frame_start..=settings.frame_end {
        let posed = crate::animation::evaluate_at(scene, rate.tick_of(frame.into()));
        for &id in items {
            let (_, rotation, position) = frame_parts(&posed, id)?;
            poses.entry(id).or_default().push(pose(position, rotation));
        }
        // A keyed Strength channel (physics_channels.rs) is read per frame.
        for force in &out.setup.forces {
            let strength = posed
                .item(force.id.0)
                .and_then(|i| i.physics_force())
                .map_or(force.strength, |f| f.strength as f32);
            strengths.entry(force.id.0).or_default().push(strength);
        }
    }
    let first = settings.frame_start;
    for force in &mut out.setup.forces {
        let frames = poses.get(&force.id.0).filter(|t| moves(t));
        let strengths = strengths.remove(&force.id.0).filter(|s| varies(s));
        if frames.is_some() || strengths.is_some() {
            force.track = Some(op::ForceTrack {
                first_frame: first,
                frames: frames.cloned().unwrap_or_default(),
                strengths: strengths.unwrap_or_default(),
            });
        }
    }
    for goal in &mut out.setup.goals {
        let item = goal_items.iter().find(|(body, _)| *body == goal.body.0);
        if let Some(track) = item
            .and_then(|(_, item)| poses.get(item))
            .filter(|t| moves(t))
        {
            goal.poses = track.clone();
        }
    }
    Ok(())
}

fn moves(track: &[op::Pose]) -> bool {
    track.windows(2).any(|w| w[0] != w[1])
}

fn varies(strengths: &[f32]) -> bool {
    strengths.windows(2).any(|w| w[0] != w[1])
}
