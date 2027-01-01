//! Two parts of one liquid (flip_interface.rs, PHYS-Q73): with
//! Separation, light liquid stirred into heavy liquid unmixes into a
//! clean layer on top; without it, it stays mixed; Interface Tension
//! pulls a square of light liquid round; at one density neither changes
//! anything; a negative setting is refused.

use crate::flip_density_value_tests::layers_for;
use crate::flip_tests::{block_fill, liquid, run};
use crate::values::DENSITY;
use crate::*;

const FRAMES: i32 = 48;
/// Light and heavy liquid, kg/m³.
const LIGHT: f32 = 400.0;
const HEAVY: f32 = 1000.0;
const SPLIT: f32 = 0.5 * (LIGHT + HEAVY);

/// How many of the light particles lie below the heavy ones' share of
/// the depth: 0 when the light part is all on top.
fn misplaced(l: &FlipFrame) -> f32 {
    let rho = l.values.get(DENSITY).expect("densities");
    let mut ys: Vec<(f32, bool)> = (l.positions.iter().zip(rho))
        .map(|(p, &r)| (p[1], r < SPLIT))
        .collect();
    ys.sort_by(|a, b| a.0.total_cmp(&b.0));
    let heavy = ys.iter().filter(|(_, light)| !light).count();
    let light = ys.len() - heavy;
    let low = ys[..heavy].iter().filter(|(_, light)| *light).count();
    low as f32 / light.max(1) as f32
}

/// Light liquid under heavy, with `separation` seconds.
fn layers_apart(separation: f32) -> SimSetup {
    let mut setup = layers_for(LIGHT, HEAVY, FRAMES);
    setup.flips[0].separation = separation;
    setup
}

#[test]
fn separation_unmixes_light_liquid_into_a_clean_layer() {
    let mixed = misplaced(&liquid(&run(layers_apart(0.0), FRAMES), FRAMES));
    let apart = misplaced(&liquid(&run(layers_apart(0.1), FRAMES), FRAMES));
    // Rising through the heavy liquid stirs the two together; without
    // Separation a fifth of the light liquid is still down in the heavy.
    assert!(mixed > 0.15, "stays mixed without: {mixed}");
    assert!(apart < 0.05, "unmixes with: {apart}");
}

/// A tank full of liquid without gravity; a rule makes the particles in
/// a square prism 0.2 m across in its middle light.
fn square_in_tank(sigma: f32) -> SimSetup {
    let mut setup = layers_for(LIGHT, HEAVY, FRAMES);
    let desc = &mut setup.flips[0];
    desc.fills.clear();
    desc.fills.push(block_fill([0.0; 3], [1.0, 0.5, 0.25]));
    desc.gravity_scale = 0.0;
    desc.interface_tension = sigma;
    setup.rules[0].to =
        format!("if(abs(@x - 0.5) < {HALF} && abs(@y - 0.25) < {HALF}, {LIGHT}, {HEAVY})");
    setup
}
const HALF: f32 = 0.1;

/// The light particles' farthest distance from their middle (across X and
/// Y) over their mean distance: 1.5 for a circle, more for a square.
fn cornered(l: &FlipFrame) -> f32 {
    let rho = l.values.get(DENSITY).expect("densities");
    let pts: Vec<[f32; 3]> = (l.positions.iter().zip(rho))
        .filter(|(_, r)| **r < SPLIT)
        .map(|(p, _)| *p)
        .collect();
    let n = pts.len().max(1) as f32;
    let c = [0, 1].map(|a| pts.iter().map(|p| p[a]).sum::<f32>() / n);
    let r: Vec<f32> = (pts.iter())
        .map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt())
        .collect();
    let far = r.iter().copied().fold(0.0, f32::max);
    far / (r.iter().sum::<f32>() / n)
}

#[test]
fn interface_tension_pulls_a_square_of_light_liquid_round() {
    let still = run(square_in_tank(0.0), FRAMES);
    let tense = run(square_in_tank(0.5), FRAMES);
    let start = cornered(&liquid(&still, 1));
    let kept = cornered(&liquid(&still, FRAMES));
    let round = cornered(&liquid(&tense, FRAMES));
    assert!(
        (kept - start).abs() < 0.01,
        "no tension keeps it: {start} {kept}"
    );
    assert!(
        round < start - 0.04,
        "tension rounds it: {start} to {round}"
    );
}

#[test]
fn a_negative_interface_setting_is_refused() {
    for bad in [
        |d: &mut FlipDesc| d.interface_tension = -1.0,
        |d: &mut FlipDesc| d.separation = -1.0,
    ] {
        let mut setup = layers_apart(0.0);
        bad(&mut setup.flips[0]);
        assert!(Simulation::new(setup).is_err());
    }
}

#[test]
fn interface_tension_changes_nothing_at_one_density() {
    let plain = crate::flip_tests::dam();
    let mut tense = plain.clone();
    tense.interface_tension = 0.5;
    tense.separation = 0.1;
    let frames = 6;
    let a = liquid(
        &run(crate::flip_tests::scene(plain, frames), frames),
        frames,
    );
    let b = liquid(
        &run(crate::flip_tests::scene(tense, frames), frames),
        frames,
    );
    assert_eq!(a.positions, b.positions, "no extra steps, no drift");
}

/// Stirred light and heavy liquid that reseeds itself, with
/// `separation` seconds.
fn stirred(separation: f32) -> SimSetup {
    let mut setup = layers_apart(separation);
    setup.flips[0].reseed = true;
    setup.rules[0].to = format!("if(rand() < 0.5, {LIGHT}, {HEAVY})");
    setup
}

#[test]
fn separation_unmixes_a_stirred_liquid_and_keeps_its_particles() {
    let mixed = liquid(&run(stirred(0.0), FRAMES), FRAMES).clone();
    let apart = liquid(&run(stirred(0.1), FRAMES), FRAMES).clone();
    assert!(
        misplaced(&mixed) > 0.15,
        "stays mixed without: {}",
        misplaced(&mixed)
    );
    assert!(
        misplaced(&apart) < 0.05,
        "unmixes with: {}",
        misplaced(&apart)
    );
    // Sorting trades places, so reseeding finds nothing crowded to thin.
    let kept = apart.positions.len() as f32 / mixed.positions.len() as f32;
    assert!(kept > 0.98, "keeps its particles: {kept}");
}
