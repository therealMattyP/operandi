//! Turns Whitewater items (physics_whitewater.rs) into the physics
//! crate's whitewaters. Part of the adapter (`physics_adapter.rs`), after
//! the material bodies: a whitewater goes to the solver that simulates
//! its liquid.
use operandi_physics as op;

use crate::Scene;
use crate::physics::physics_whitewater::Whitewater;
use crate::physics_adapter::SolverSetup;

/// Adds every enabled whitewater whose liquid is in `out` (the liquids of
/// one solver, added before), from `start`, the scene at the start frame.
/// A whitewater without such a liquid is left out; its panel says why
/// (`Scene::whitewater_problem`).
pub(crate) fn add_whitewaters(start: &Scene, out: &mut SolverSetup) {
    for item in start.whitewaters() {
        let Some(liquid) = start.whitewater_liquid(item) else {
            continue;
        };
        let liquid = op::FlipId(liquid.id);
        if !out.setup.flips.iter().any(|f| f.id == liquid) {
            continue;
        }
        let w = item.whitewater().expect("filtered");
        out.setup.whitewaters.push(desc(item.id, liquid, w));
    }
}

fn desc(id: u64, liquid: op::FlipId, w: &Whitewater) -> op::WhitewaterDesc {
    let pair = |r: [f64; 2]| r.map(|v| v as f32);
    op::WhitewaterDesc {
        id: op::WhitewaterId(id),
        liquid,
        trapped_air_rate: w.trapped_air_rate as f32,
        wave_crest_rate: w.wave_crest_rate as f32,
        trapped_air_range: pair(w.trapped_air_range),
        wave_crest_range: pair(w.wave_crest_range),
        speed_range: pair(w.speed_range),
        foam_lifetime: pair(w.foam_lifetime),
        buoyancy: w.buoyancy as f32,
        bubble_drag: w.bubble_drag as f32,
        spray_drag: w.spray_drag as f32,
        max_particles: w.max_particles,
        seed: u64::from(w.seed),
        size: w.size as f32,
        size_random: w.size_random as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new Whitewater item is the solver's own default, so the panel
    /// and the solver's documentation say the same numbers.
    #[test]
    fn a_new_whitewater_has_the_solver_s_defaults() {
        let made = desc(7, op::FlipId(3), &Whitewater::default());
        let own = op::WhitewaterDesc {
            id: op::WhitewaterId(7),
            liquid: op::FlipId(3),
            ..op::WhitewaterDesc::default()
        };
        assert_eq!(made, own);
        assert_eq!(
            crate::physics::physics_whitewater::PARTICLE_LIMIT,
            op::MAX_WHITEWATER_PARTICLES
        );
    }
}
