//! Water for particles (water_particles.rs): a floating force lifts light
//! particles to the surface and lets heavy ones sink, its current carries
//! them, and a Water Crests emitter gives off particles only where the
//! sea foams, on its surface, the same way each run.

use std::sync::atomic::AtomicBool;

use crate::ocean::OceanDesc;
use crate::solver_world::WorldDesc;
use crate::test_scenes::*;
use crate::water_float::{FLOAT_KIND, FloatDesc, WaterRef};
use crate::*;

const SYSTEM: u64 = 100;
const EMITTER: u64 = 200;
/// The flat water's height: well above the ground at 0.
const LEVEL: f32 = 2.0;

fn base(frames: i32, emitter: EmitterDesc, radius: f32, density: f32) -> SimSetup {
    let (ground_body, ground_collider) = ground();
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.radius = radius;
    system.mass = density * 4.0 / 3.0 * std::f32::consts::PI * radius.powi(3);
    system.drag = 0.0;
    system.emitters.push(emitter);
    SimSetup {
        settings: settings(frames),
        bodies: vec![ground_body],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: vec![system],
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

/// A burst of a few still particles at `at`.
fn dropped(at: Vec3, frames: i32) -> EmitterDesc {
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at(at), 2, frames);
    e.rate = 0.0;
    e.burst = 5;
    e.speed = 0.0;
    e.lifetime = 0.0;
    e
}

fn with_water(mut setup: SimSetup, float: FloatDesc) -> SimSetup {
    let world = WorldDesc::new(FLOAT_KIND, 1, &float).unwrap();
    setup.worlds.push(world);
    setup
}

fn flat(velocity: Vec3) -> FloatDesc {
    FloatDesc {
        water: WaterRef::Flat {
            height: LEVEL,
            velocity,
        },
        drag: 2.0,
        ..FloatDesc::default()
    }
}

fn run(setup: SimSetup) -> Simulation {
    let end = setup.settings.frame_end;
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(end, &AtomicBool::new(false), |_| {})
        .unwrap();
    sim
}

fn particles(sim: &Simulation, frame: i32) -> ParticleFrame {
    let state = sim.frame(frame).unwrap().state;
    state
        .particles
        .iter()
        .find(|p| p.system.0 == SYSTEM)
        .unwrap()
        .clone()
}

fn storm() -> OceanDesc {
    OceanDesc {
        level: LEVEL,
        size: 40.0,
        resolution: 64,
        cascades: 1,
        wind_speed: 18.0,
        chop: 1.4,
        foam: crate::ocean::OceanFoam {
            threshold: 0.9,
            ..Default::default()
        },
        ..OceanDesc::default()
    }
}

#[test]
fn light_particles_float_and_heavy_ones_sink() {
    let frames = 96;
    let foam = base(frames, dropped([0.0, 3.0, 0.0], frames), 0.05, 300.0);
    let sim = run(with_water(foam, flat([0.0; 3])));
    let p = particles(&sim, frames);
    assert_eq!(p.len(), 5);
    for y in p.positions.iter().map(|x| x[1]) {
        // Three tenths as dense as water: about a fifth of it under.
        assert!((y - LEVEL).abs() < 0.06, "floats at the surface: {y}");
    }
    let stone = base(frames, dropped([0.0, 3.0, 0.0], frames), 0.05, 3000.0);
    let sim = run(with_water(stone, flat([0.0; 3])));
    let p = particles(&sim, frames);
    for y in p.positions.iter().map(|x| x[1]) {
        assert!(y < 0.2, "sinks to the ground: {y}");
    }
}

#[test]
fn a_current_carries_floating_particles_and_dry_ones_stay() {
    let frames = 72;
    let setup = base(frames, dropped([0.0, LEVEL, 0.0], frames), 0.05, 300.0);
    let sim = run(with_water(setup, flat([1.0, 0.0, 0.0])));
    let x = particles(&sim, frames).positions[0][0];
    // About 2.9 s at nearly 1 m/s.
    assert!(x > 2.0 && x < 3.2, "drifts with the current: {x}");
    // Above the water nothing reaches them.
    let high = base(frames, dropped([0.0, 3.0, 0.0], 4), 0.05, 300.0);
    let mut high = with_water(high, flat([1.0, 0.0, 0.0]));
    high.particles[0].gravity_scale = 0.0;
    let sim = run(high);
    let p = particles(&sim, frames);
    assert!(p.positions.iter().all(|x| x[0] == 0.0 && x[1] == 3.0));
}

#[test]
fn a_body_list_reaches_only_the_systems_it_names() {
    let frames = 48;
    let setup = base(frames, dropped([0.0, 3.0, 0.0], frames), 0.05, 300.0);
    let none = FloatDesc {
        bodies: Some(Vec::new()),
        ..flat([0.0; 3])
    };
    let sim = run(with_water(setup.clone(), none));
    let y = particles(&sim, frames).positions[0][1];
    assert!(y < 0.2, "not named: falls through the water, {y}");
    let named = FloatDesc {
        bodies: Some(Vec::new()),
        systems: Some(vec![ParticleSystemId(SYSTEM)]),
        ..flat([0.0; 3])
    };
    let sim = run(with_water(setup, named));
    let y = particles(&sim, frames).positions[0][1];
    assert!((y - LEVEL).abs() < 0.1, "named: floats, {y}");
}

fn crests(water: WaterRef, threshold: f32, frames: i32) -> SimSetup {
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at([0.0, 0.0, 0.0]), 2, frames);
    e.source = EmitterSource::Water {
        water,
        half_extents: [15.0, 15.0],
        threshold,
    };
    e.rate = 40_000.0;
    e.speed = 2.0;
    e.inherit = 1.0;
    e.lifetime = 0.0;
    let mut setup = base(frames, e, 0.02, 200.0);
    setup.particles[0].max_particles = 100_000;
    setup.particles[0].gravity_scale = 0.0;
    setup.particles[0].collide = false;
    setup
}

#[test]
fn crests_emit_only_where_the_sea_foams_and_on_its_surface() {
    let calm = crests(
        WaterRef::Flat {
            height: LEVEL,
            velocity: [0.0; 3],
        },
        0.2,
        12,
    );
    assert_eq!(
        particles(&run(calm), 12).len(),
        0,
        "calm water has no crests"
    );
    let frames = 4;
    let sim = run(crests(WaterRef::Ocean(Box::new(storm())), 0.2, frames));
    let first = particles(&sim, 2);
    let n = first.len();
    // 40 000 a second over the square, a substep's worth, times the share
    // that foams: some, but far fewer than if all of it foamed.
    assert!(n > 0, "a storm has crests");
    assert!(n < 40_000 / 24, "only where it foams: {n}");
    let tile = crate::ocean::Ocean::new(&storm()).unwrap();
    let fps = 1.0 / 24.0;
    let near = |t: f32| tile.tile_at(t);
    let (a, b) = (near(fps), near(2.0 * fps));
    for (x, v) in first.positions.iter().zip(&first.velocities) {
        // Born this frame and moved at most a frame at its speed.
        let lo = a
            .water_at(x[0], x[2])
            .height
            .min(b.water_at(x[0], x[2]).height);
        let hi = a
            .water_at(x[0], x[2])
            .height
            .max(b.water_at(x[0], x[2]).height);
        let reach = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * fps + 0.3;
        assert!(
            x[1] > lo - reach && x[1] < hi + reach,
            "starts on the sea: {} not in {lo}..{hi}",
            x[1]
        );
    }
    let higher = run(crests(WaterRef::Ocean(Box::new(storm())), 0.7, frames));
    assert!(
        particles(&higher, 2).len() < n,
        "a higher threshold emits less"
    );
    let again = run(crests(WaterRef::Ocean(Box::new(storm())), 0.2, frames));
    assert_eq!(
        particles(&again, frames).positions,
        particles(&sim, frames).positions
    );
}

#[test]
fn bad_crest_emitters_are_refused() {
    let water = WaterRef::Flat {
        height: 0.0,
        velocity: [0.0; 3],
    };
    for threshold in [-0.1, 1.0, f32::NAN] {
        let setup = crests(water.clone(), threshold, 4);
        assert!(Simulation::new(setup).is_err(), "threshold {threshold}");
    }
    let bad_sea = OceanDesc {
        resolution: 100,
        ..OceanDesc::default()
    };
    let setup = crests(WaterRef::Ocean(Box::new(bad_sea)), 0.2, 4);
    assert!(Simulation::new(setup).is_err());
}
