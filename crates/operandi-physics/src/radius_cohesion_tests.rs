//! `radius` on particles and `cohesion` on sand (PHYS-Q44): a particle
//! takes its radius as its size, and sand with cohesion holds a steeper
//! bank than sand without, like soil.

use std::sync::atomic::AtomicBool;

use crate::mpm_tests::{assert_finite, column, points, run, scene, slab, spread, top};
use crate::rules::{RuleDesc, RuleTarget};
use crate::test_scenes::*;
use crate::values::{COHESION, RADIUS};
use crate::*;

#[test]
fn a_particle_takes_its_radius_as_its_size_and_rests_on_it() {
    let (ground, ground_collider) = ground();
    let mut e = EmitterDesc::new(EmitterId(200), Pose::at([0.0, 1.0, 0.0]), 2, 40);
    e.rate = 0.0;
    e.burst = 1;
    e.speed = 0.0;
    e.lifetime = 0.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(100));
    system.emitters.push(e);
    let mut setup = falling_cubes(0, 40);
    setup.bodies = vec![ground];
    setup.colliders = vec![ground_collider];
    setup.particles = vec![system.clone()];
    setup.rules = vec![RuleDesc {
        name: "grow".into(),
        target: RuleTarget::Particles(system.id),
        when: String::new(),
        set: RADIUS.into(),
        to: "0.2".into(),
        points: Vec::new(),
        fields: Vec::new(),
        every_substep: false,
    }];
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(40, &AtomicBool::new(false), |_| {}).unwrap();
    let p = &sim.frame(40).unwrap().state.particles[0];
    assert!(
        (p.scales[0] * system.radius - 0.2).abs() < 1e-5,
        "{:?}",
        p.scales
    );
    let y = p.positions[0][1];
    assert!((y - 0.2).abs() < 0.03, "rests on its 0.2 m radius: {y}");
}

#[test]
fn sand_with_cohesion_holds_a_steeper_bank() {
    let frames = 24;
    let settle = |values: Vec<(String, f32)>| {
        let mut desc = slab(MpmMaterial::sand(), column());
        desc.values = values;
        let sim = run(scene(desc, frames), frames);
        let end = points(&sim, frames);
        assert_finite(&end);
        let (left, right) = spread(&end);
        (top(&end), right - left)
    };
    let (dry_top, dry_width) = settle(Vec::new());
    let (wet_top, wet_width) = settle(vec![(COHESION.into(), 2000.0)]);
    assert!(wet_top > dry_top + 0.05, "{wet_top} vs {dry_top}");
    assert!(wet_width < dry_width, "{wet_width} vs {dry_width}");
}
