//! Turns Smoke Domains and smoke sources (physics_smoke.rs) into the
//! physics crate's smoke domains (stage 9). Part of the adapter
//! (`physics_adapter.rs`): read at the solver's start frame, with each
//! animated source's item sampled once per frame.
use operandi_physics as op;

use crate::physics_adapter::{SolverSetup, pose};
use crate::physics_force_adapter::frame_parts;
use crate::physics_smoke::{BurnMode, SmokeDomain, SmokeSource};
use crate::{Item, Result, Scene};

const _: () = assert!(
    crate::physics_smoke::MAX_EXPANSION as f32 == op::MAX_SMOKE_EXPANSION,
    "the setting's expansion limit is the solver's"
);

const _: () = assert!(
    crate::physics_smoke::MAX_FLAME_LIFE as f32 == op::MAX_FLAME_LIFE,
    "the setting's flame life limit is the solver's"
);

const _: () = assert!(
    crate::physics_smoke::MAX_FLAME_SPEED as f32 == op::MAX_FLAME_SPEED,
    "the setting's flame speed limit is the solver's"
);

/// Adds every enabled Smoke Domain of solver `solver_id`, with the sources
/// that feed it. `start` is the scene at the start frame; `scene` the
/// scene to animate sources from.
pub(crate) fn add_smokes(
    start: &Scene,
    scene: &Scene,
    solver_id: u64,
    out: &mut SolverSetup,
) -> Result<()> {
    let settings = out.setup.settings.clone();
    for item in start.smoke_domains() {
        let d = item.smoke_domain().expect("filtered");
        if !d.enabled || start.solver_of_smoke(item) != Some(solver_id) {
            continue;
        }
        let mut desc = match domain_desc(start, item, d) {
            Ok(desc) => desc,
            Err(e) => {
                out.problems.push(format!("{}: {e}", item.name));
                continue;
            }
        };
        let mut burns = false;
        for source_item in start.smoke_sources() {
            let s = source_item.smoke_source().expect("filtered");
            let feeds = match s.domain {
                Some(id) => id == item.id,
                None => true,
            };
            if !s.enabled || !feeds {
                continue;
            }
            let made = source_desc(start, scene, source_item, s, d, &settings)
                .and_then(|src| follow(start, &out.setup, s, src));
            match made {
                Ok(src) => {
                    burns |= src.fuel > 0.0;
                    desc.sources.push(src);
                }
                Err(e) => out.problems.push(format!("{}: {e}", source_item.name)),
            }
        }
        if burns {
            desc.fire = Some(op::FireSettings {
                ignition_temperature: d.ignition as f32,
                burn_rate: d.burn_rate as f32,
                heat: d.flame_heat as f32,
                smoke: d.flame_smoke as f32,
                expansion: d.expansion as f32,
                burn: match d.burn_mode {
                    BurnMode::Fixed => op::BurnMode::Fixed,
                    BurnMode::Proportional => op::BurnMode::Proportional,
                },
                rich_limit: d.rich_limit as f32,
                flame_life: d.flame_life as f32,
                flame_speed: d.flame_speed as f32,
            });
        }
        out.setup.smokes.push(desc);
    }
    Ok(())
}

fn domain_desc(scene: &Scene, item: &Item, d: &SmokeDomain) -> Result<op::SmokeDesc> {
    let (scale, _, position) = frame_parts(scene, item.id)?;
    let d = &d.scaled(scale);
    let (lo, hi) = d.box_at(position);
    let mut desc = op::SmokeDesc::new(
        op::SmokeId(item.id),
        lo.as_vec3().to_array(),
        hi.as_vec3().to_array(),
        d.voxel_size as f32,
    );
    desc.heat_lift = d.buoyancy as f32;
    desc.density_weight = d.weight as f32;
    desc.density_dissipation = d.fade as f32;
    desc.temperature_dissipation = d.cooling as f32;
    desc.vorticity = d.swirl as f32;
    desc.collide = d.collide;
    // −X, +X, −Y, +Y, −Z, +Z.
    desc.closed_walls[2] = d.closed_floor;
    desc.grow = d.grow;
    desc.substeps = d.substeps;
    desc.cfl = d.cfl as f32;
    if desc.dims().is_none() {
        return Err(
            "the domain has too many voxels (at most 2048³); use a larger Voxel Size".into(),
        );
    }
    desc.max_substeps = d.max_substeps.max(d.substeps);
    Ok(desc)
}

fn source_desc(
    start: &Scene,
    scene: &Scene,
    item: &Item,
    s: &SmokeSource,
    d: &SmokeDomain,
    settings: &op::SolverSettings,
) -> Result<op::SmokeSource> {
    let (scale, rotation, position) = frame_parts(start, item.id)?;
    let shape = if item.is_mesh() && !item.mesh.faces.is_empty() {
        let mesh = &item.mesh;
        let at = |v: u32| (mesh.vertices[v as usize] * scale).as_vec3().to_array();
        let mut triangles = Vec::new();
        for face in mesh.faces.iter() {
            if face.vertices.len() < 3 {
                continue;
            }
            let first = face.vertices[0];
            for pair in face.vertices[1..].windows(2) {
                triangles.push([at(first), at(pair[0]), at(pair[1])]);
            }
        }
        op::SmokeShape::Surface {
            triangles,
            // A shell thinner than a voxel misses voxel centres.
            thickness: s.thickness.max(d.voxel_size * 0.75) as f32,
        }
    } else {
        op::SmokeShape::Sphere {
            radius: (s.radius * scale.max_element()) as f32,
        }
    };
    let mut src = op::SmokeSource::new(shape, pose(position, rotation));
    src.density = s.density as f32;
    src.temperature = s.temperature as f32;
    src.fuel = s.fuel as f32;
    src.velocity = s.velocity.as_vec3().to_array();
    src.start = s.start.unwrap_or(i32::MIN);
    src.end = s.end.unwrap_or(i32::MAX);
    if let Some(track) = track(scene, item.id, settings)? {
        src.track = track;
        src.track_first_frame = settings.frame_start;
    }
    Ok(src)
}

/// Points `src` at what `s` emits from, as the setup steps it: the item
/// must be simulated by the same solver.
fn follow(
    start: &Scene,
    setup: &op::SimSetup,
    s: &SmokeSource,
    mut src: op::SmokeSource,
) -> Result<op::SmokeSource> {
    let Some(id) = s.emit_from else {
        return Ok(src);
    };
    let radius = s.radius as f32;
    let from = if setup.particles.iter().any(|p| p.id.0 == id) {
        op::SmokeFrom::Particles {
            system: op::ParticleSystemId(id),
            radius,
        }
    } else if setup.mpms.iter().any(|m| m.id.0 == id) {
        op::SmokeFrom::Material {
            mpm: op::MpmId(id),
            radius,
        }
    } else if setup.flips.iter().any(|f| f.id.0 == id) {
        op::SmokeFrom::Liquid {
            flip: op::FlipId(id),
            radius,
        }
    } else if setup.whitewaters.iter().any(|w| w.id.0 == id) {
        op::SmokeFrom::Whitewater {
            whitewater: op::WhitewaterId(id),
            radius,
        }
    } else if setup.cloths.iter().any(|c| c.id.0 == id) {
        op::SmokeFrom::Cloth {
            cloth: op::ClothId(id),
            thickness: s.thickness as f32,
        }
    } else if setup.bodies.iter().any(|b| b.id.0 == id) {
        // It rides the body from where it is at the start.
        src.track.clear();
        op::SmokeFrom::Body {
            body: op::BodyId(id),
        }
    } else {
        let name = start
            .item(id)
            .map_or("an item that's gone", |i| i.name.as_str());
        return Err(format!(
            "Emit From: {name} isn't simulated by this source's solver"
        ));
    };
    src.from = Some(from);
    src.inherit = s.inherit as f32;
    src.by_value = s.emit_from.and(s.by_value.clone());
    Ok(src)
}

/// The item's pose per frame, when it moves; `None` when it holds still.
fn track(scene: &Scene, id: u64, settings: &op::SolverSettings) -> Result<Option<Vec<op::Pose>>> {
    if scene.animation.channels.is_empty() {
        return Ok(None);
    }
    let rate = scene.time.rate;
    let mut poses = Vec::new();
    for frame in settings.frame_start..=settings.frame_end {
        let posed = crate::animation::evaluate_at(scene, rate.tick_of(frame.into()));
        let (_, rotation, position) = frame_parts(&posed, id)?;
        poses.push(pose(position, rotation));
    }
    let moves = poses.windows(2).any(|w| w[0] != w[1]);
    Ok(moves.then_some(poses))
}
