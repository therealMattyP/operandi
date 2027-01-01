//! Liquid of more than one density in one domain (flip_density.rs,
//! PHYS-Q66): light liquid under heavy liquid rises through it, every
//! particle at the liquid's own density changes nothing, and the liquid
//! stays in its tank; a particle's viscosity makes its part of the liquid
//! thick; a force in newtons moves light liquid faster than heavy.

use crate::flip_tests::dam;
use crate::flip_tests::{block_fill, liquid, run, scene, tank};
use crate::rules::{RuleDesc, RuleTarget};
use crate::values::{DENSITY, VISCOSITY};
use crate::*;

const FRAMES: i32 = 36;
/// Where the two layers meet at the start, metres up.
const LAYER: f32 = 0.15;

/// A tank 0.3 m deep in liquid; a rule gives the particles under
/// [`LAYER`] density `light` on the first frame, the rest `heavy`.
fn layers(light: f32, heavy: f32) -> SimSetup {
    layers_for(light, heavy, FRAMES)
}

/// [`layers`] over `frames` frames.
pub(crate) fn layers_for(light: f32, heavy: f32, frames: i32) -> SimSetup {
    let mut desc = tank();
    desc.fills
        .push(block_fill([0.0; 3], [1.0, 2.0 * LAYER, 0.25]));
    let id = desc.id;
    let mut setup = scene(desc, frames);
    setup.rules = vec![RuleDesc {
        every_substep: false,
        name: DENSITY.into(),
        target: RuleTarget::Liquid(id),
        when: format!("@{DENSITY} <= 0"),
        set: DENSITY.into(),
        to: format!("if(@y < {LAYER}, {light}, {heavy})"),
        points: Vec::new(),
        fields: Vec::new(),
    }];
    setup
}

/// The mean height of the particles lighter than `split`, and of the
/// others.
fn heights(l: &FlipFrame, split: f32) -> (f32, f32) {
    let rho = l.values.get(DENSITY).expect("densities");
    let (mut a, mut b) = ((0.0, 0), (0.0, 0));
    for (p, &r) in l.positions.iter().zip(rho) {
        let s = if r < split { &mut a } else { &mut b };
        s.0 += p[1];
        s.1 += 1;
    }
    (a.0 / a.1.max(1) as f32, b.0 / b.1.max(1) as f32)
}

#[test]
fn light_liquid_under_heavy_liquid_rises_through_it() {
    let sim = run(layers(400.0, 1000.0), FRAMES);
    let first = liquid(&sim, 2);
    let (light0, heavy0) = heights(&first, 700.0);
    assert!(light0 < heavy0, "light starts under: {light0} {heavy0}");
    let last = liquid(&sim, FRAMES);
    let (light, heavy) = heights(&last, 700.0);
    assert!(light > light0 + 0.03, "light rises: {light0} to {light}");
    assert!(heavy < heavy0 - 0.03, "heavy sinks: {heavy0} to {heavy}");
    let inside = |p: &[f32; 3]| (0..3).all(|a| p[a] >= -0.01 && p[a] <= [1.0, 0.5, 0.25][a] + 0.01);
    assert!(
        last.positions.iter().all(inside),
        "the liquid stays in its tank"
    );
    assert!(
        (last.len() as f32 - first.len() as f32).abs() < 0.05 * first.len() as f32,
        "keeps its volume: {} to {}",
        first.len(),
        last.len()
    );
}

#[test]
fn the_liquids_own_density_changes_nothing() {
    let own = crate::flip::WATER_DENSITY;
    let marked = run(layers(own, own), 8);
    let mut plain = layers(own, own);
    plain.rules.clear();
    let plain = run(plain, 8);
    assert_eq!(liquid(&marked, 8).positions, liquid(&plain, 8).positions);
}

/// A rule that sets `name` to `to` on every particle of liquid `id`.
fn set_all(id: FlipId, name: &str, to: &str) -> RuleDesc {
    RuleDesc {
        every_substep: false,
        name: name.into(),
        target: RuleTarget::Liquid(id),
        when: String::new(),
        set: name.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
    }
}

/// How far along X the dam's liquid has run on `frame`: the 95th
/// percentile of its particles.
fn front(sim: &Simulation, frame: i32) -> f32 {
    let mut x: Vec<f32> = liquid(sim, frame).positions.iter().map(|p| p[0]).collect();
    x.sort_by(f32::total_cmp);
    x[(x.len() * 95) / 100]
}

#[test]
fn a_particles_viscosity_makes_its_liquid_thick() {
    const AT: i32 = 12;
    let thin = run(scene(dam(), AT), AT);
    let mut setup = scene(dam(), AT);
    setup.rules.push(set_all(dam().id, VISCOSITY, "40"));
    let marked = run(setup, AT);
    let mut thick = dam();
    thick.viscosity = 40.0;
    let own = run(scene(thick, AT), AT);
    let (thin, marked, own) = (front(&thin, AT), front(&marked, AT), front(&own, AT));
    assert!(
        marked < thin - 0.05,
        "the thick dam runs slower: {marked} against {thin}"
    );
    assert!(
        (marked - own).abs() < 0.03,
        "as a liquid of that viscosity: {marked} {own}"
    );
}

#[test]
fn a_force_in_newtons_moves_light_liquid_faster() {
    let mut desc = tank();
    desc.fills
        .push(block_fill([0.1, 0.1, 0.05], [0.3, 0.3, 0.2]));
    desc.fills
        .push(block_fill([0.6, 0.1, 0.05], [0.8, 0.3, 0.2]));
    let id = desc.id;
    let mut setup = scene(desc, 6);
    setup.settings.gravity = [0.0; 3];
    setup
        .rules
        .push(set_all(id, DENSITY, "if(@x < 0.5, 500, 1000)"));
    setup.forces.push(ForceDesc {
        id: ForceId(1),
        kind: ForceKind::Directional,
        frame: Pose::at([0.0; 3]),
        // Newtons on a voxel's worth of water: 1 m/s² for water.
        strength: 1000.0 * crate::flip_tests::DX.powi(3),
        per_mass: false,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
        by_value: None,
    });
    let l = liquid(&run(setup, 6), 6);
    let (mut light, mut heavy) = ((0.0, 0), (0.0, 0));
    for (p, v) in l.positions.iter().zip(&l.velocities) {
        let s = if p[0] < 0.5 { &mut light } else { &mut heavy };
        s.0 += v[1];
        s.1 += 1;
    }
    let (light, heavy) = (light.0 / light.1 as f32, heavy.0 / heavy.1 as f32);
    let ratio = light / heavy;
    assert!(heavy > 0.05, "heavy moves: {heavy}");
    assert!(
        (ratio - 2.0).abs() < 0.4,
        "half as heavy, twice as fast: {light} {heavy}"
    );
}
