//! Particles (stage 4): emission, motion, collisions, life, events,
//! determinism, resume and the cache file, on both solvers (the bodies
//! particles bounce off come from either).

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 100;
const OTHER_SYSTEM: u64 = 101;
const EMITTER: u64 = 200;
/// One second at 24 frames per second.
const SECOND: i32 = 25;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn particles(sim: &Simulation, frame: i32, system: u64) -> ParticleFrame {
    sim.frame(frame)
        .unwrap()
        .state
        .particles
        .iter()
        .find(|p| p.system.0 == system)
        .unwrap()
        .clone()
}

/// A ground, and a system of one point emitter at `at`.
fn scene(at: Vec3, frames: i32, emitter: impl FnOnce(&mut EmitterDesc)) -> SimSetup {
    let (ground_body, ground_collider) = ground();
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at(at), 2, frames);
    emitter(&mut e);
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(e);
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

/// One particle that starts still at `at` (a burst of one, no rate).
fn one_particle(at: Vec3, frames: i32) -> SimSetup {
    scene(at, frames, |e| {
        e.rate = 0.0;
        e.burst = 1;
        e.speed = 0.0;
        e.lifetime = 0.0;
    })
}

both_solvers! {
    fn a_rate_emits_that_many_a_second_with_ids_in_order() {
        let setup = scene([0.0, 2.0, 0.0], SECOND, |e| {
            e.rate = 48.0;
            e.lifetime = 0.0;
        });
        let sim = run(setup, SECOND);
        let p = particles(&sim, SECOND, SYSTEM);
        // Emits during the steps into frames 2..=25: one second.
        assert_eq!(p.len(), 48);
        assert_eq!(p.ids, (0..48).collect::<Vec<u64>>());
        assert_eq!(p.next_id, 48);
        assert!(particles(&sim, 1, SYSTEM).is_empty(), "nothing at the start frame");
    }

    fn a_particle_falls_under_gravity_and_rests_on_the_ground() {
        let mut setup = one_particle([0.0, 5.0, 0.0], 3 * SECOND);
        setup.particles[0].drag = 0.0;
        setup.particles[0].bounce = 0.0;
        let sim = run(setup, 3 * SECOND);
        // Born in the step into frame 2: half a second later it fell about
        // g t² / 2.
        let y = particles(&sim, 14, SYSTEM).positions[0][1];
        let t = 13.0 / 24.0;
        let expected = 5.0 - 0.5 * 9.81 * t * t;
        assert!((y - expected).abs() < 0.1, "{y} vs {expected}");
        let rest = particles(&sim, 3 * SECOND, SYSTEM);
        let r = 0.05;
        assert!((rest.positions[0][1] - r).abs() < 0.01, "{:?}", rest.positions[0]);
        assert!(rest.velocities[0][1].abs() < 0.1, "{:?}", rest.velocities[0]);
        assert!((2..=3 * SECOND).any(|f| !particles(&sim, f, SYSTEM).hits.is_empty()));
    }

    fn a_fast_small_particle_does_not_pass_a_thin_plate() {
        // A 2 cm plate high above the ground; a 1 cm particle dropped from
        // 3 m moves about 30 cm a frame when it gets there.
        let mut setup = one_particle([0.0, 4.0, 0.0], 2 * SECOND);
        setup.particles[0].radius = 0.005;
        setup.particles[0].bounce = 0.0;
        setup.particles[0].drag = 0.0;
        let id = 7;
        setup.bodies.push(body(id, BodyKind::Static, [0.0, 1.0, 0.0]));
        let plate = ColliderShape::Box {
            half_extents: [1.0, 0.01, 1.0],
        };
        setup.colliders.push(collider(BodyId(id), plate));
        let sim = run(setup, 2 * SECOND);
        let rest = particles(&sim, 2 * SECOND, SYSTEM);
        let y = rest.positions[0][1];
        assert!((y - 1.015).abs() < 0.01, "it lies at {y}, not on the plate");
    }

    fn a_bouncy_particle_comes_back_up() {
        let mut setup = one_particle([0.0, 2.0, 0.0], 2 * SECOND);
        setup.particles[0].drag = 0.0;
        setup.particles[0].bounce = 0.8;
        let sim = run(setup, 2 * SECOND);
        let ys: Vec<f32> = (2..=2 * SECOND)
            .map(|f| particles(&sim, f, SYSTEM).positions[0][1])
            .collect();
        let bottom = ys.iter().position(|&y| y < 0.1).unwrap();
        let peak = ys[bottom..].iter().cloned().fold(0.0, f32::max);
        // About 0.8² of the drop.
        assert!(peak > 0.9 && peak < 1.6, "came back to {peak}");
    }

    fn a_rolling_particle_spins_on_the_ground() {
        let mut setup = one_particle([0.0, 0.05, 0.0], SECOND);
        // Shoot it sideways along X with the emitter turned: Y to +X.
        let turn = std::f32::consts::FRAC_PI_4;
        setup.particles[0].emitters[0].frame.rotation = [0.0, 0.0, -turn.sin(), turn.cos()];
        setup.particles[0].emitters[0].speed = 2.0;
        setup.particles[0].emitters[0].speed_random = 0.0;
        setup.particles[0].drag = 0.0;
        setup.particles[0].emitters[0].spread = 0.0;
        let sim = run(setup, SECOND);
        let p = particles(&sim, 12, SYSTEM);
        // Friction turns sliding into rolling at 5/7 of the speed, then
        // rolling resistance slows it (about 1 m/s² at Friction 0.5).
        let v = p.velocities[0][0];
        assert!((p.positions[0][1] - 0.05).abs() < 0.005, "on the floor: {:?}", p.positions[0]);
        assert!(v > 0.7 && v < 2.0 * 5.0 / 7.0 - 0.2, "{:?}", p.velocities[0]);
        let later = particles(&sim, SECOND, SYSTEM).velocities[0][0];
        assert!(later < v - 0.2, "it slows down: {v} -> {later}");
        // Rolling along +X on a floor with normal +Y turns about -Z.
        assert!((p.spins[0][2] + v / 0.05).abs() < 2.0, "{:?}", p.spins[0]);
    }

    fn particles_die_at_the_end_of_their_life_and_feed_a_death_emitter() {
        let mut setup = scene([0.0, 3.0, 0.0], SECOND, |e| {
            e.rate = 24.0;
            e.lifetime = 0.25;
            e.lifetime_random = 0.0;
        });
        let mut sparks = ParticleSystemDesc::new(ParticleSystemId(OTHER_SYSTEM));
        let mut on_death = EmitterDesc::new(EmitterId(EMITTER + 1), Pose::IDENTITY, 2, SECOND);
        on_death.source = EmitterSource::ParticleDeaths {
            system: ParticleSystemId(SYSTEM),
        };
        on_death.rate = 2.0;
        on_death.lifetime = 0.0;
        sparks.emitters.push(on_death);
        setup.particles.push(sparks);
        let sim = run(setup, SECOND);
        let p = particles(&sim, SECOND, SYSTEM);
        assert!(p.ages.iter().all(|&a| a < 0.25 + 1.0e-4), "{:?}", p.ages);
        assert!(p.len() <= 7, "about six alive at once: {}", p.len());
        let deaths: usize = (2..=SECOND).map(|f| particles(&sim, f, SYSTEM).deaths.len()).sum();
        let sparks = particles(&sim, SECOND, OTHER_SYSTEM);
        // Two per death, except the deaths of the last step (emitted next).
        let last = particles(&sim, SECOND, SYSTEM).deaths.len();
        assert_eq!(sparks.len(), 2 * (deaths - last));
    }

    fn a_rigid_impact_emits_particles_where_it_hit() {
        let mut setup = scene([0.0, 0.0, 0.0], SECOND, |e| {
            e.source = EmitterSource::Impacts { min_impulse: 1.0 };
            e.rate = 5.0;
            e.speed = 0.0;
            e.lifetime = 0.0;
        });
        let cube = body(10, BodyKind::Dynamic, [0.0, 1.5, 0.0]);
        let shape = ColliderShape::Box { half_extents: [0.5; 3] };
        setup.colliders.push(collider(BodyId(10), shape));
        setup.bodies.push(cube);
        let sim = run(setup, SECOND);
        let p = particles(&sim, SECOND, SYSTEM);
        assert!(p.len() >= 5, "one impact, five particles: {}", p.len());
        assert!(p.positions.iter().all(|q| q[1] < 0.6), "near the ground: {:?}", p.positions);
    }

    fn forces_push_particles_and_a_body_list_can_name_a_system() {
        let mut setup = one_particle([0.0, 2.0, 0.0], SECOND);
        setup.settings.gravity = [0.0; 3];
        setup.particles[0].drag = 0.0;
        let push = ForceDesc {
        by_value: None,
            id: ForceId(300),
            kind: ForceKind::Directional,
            frame: Pose {
                position: [0.0; 3],
                // Y to +X.
                rotation: [0.0, 0.0, -std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2],
            },
            strength: 2.0,
            per_mass: true,
            falloff: None,
            bodies: Some(vec![BodyId(SYSTEM)]),
            track: None,
            surface: None,
        };
        setup.forces.push(push.clone());
        let sim = run(setup.clone(), SECOND);
        let v = particles(&sim, SECOND, SYSTEM).velocities[0];
        // 2 m/s² from its birth at the start of the step into frame 2.
        assert!((v[0] - 2.0).abs() < 0.01, "{v:?}");
        // Named for another system only, it leaves this one alone.
        setup.forces[0].bodies = Some(vec![GROUND_ID]);
        let sim = run(setup, SECOND);
        assert!(particles(&sim, SECOND, SYSTEM).velocities[0][0].abs() < 1.0e-6);
    }

    fn the_same_setup_gives_the_same_particles_and_a_resume_matches() {
        let setup = scene([0.0, 1.0, 0.0], 2 * SECOND, |e| {
            e.rate = 100.0;
            e.spread = 1.0;
            e.speed_random = 0.5;
            e.size_random = 0.5;
            e.spin = 5.0;
            e.random_rotation = true;
        });
        let straight = run(setup.clone(), 2 * SECOND);
        let again = run(setup.clone(), 2 * SECOND);
        // Stop half way, save, load and carry on from the checkpoint.
        let mut half = Simulation::new(setup.clone()).unwrap();
        half.advance_to(SECOND, &AtomicBool::new(false), |_| {}).unwrap();
        let path = scratch("particles-resume").join("p.opsim");
        half.save(&path, 1).unwrap();
        let mut loaded = Simulation::load(&path, 1, setup).unwrap();
        loaded.advance_to(2 * SECOND, &AtomicBool::new(false), |_| {}).unwrap();
        for f in [SECOND, SECOND + 7, 2 * SECOND] {
            let a = particles(&straight, f, SYSTEM);
            assert_eq!(a, particles(&again, f, SYSTEM), "frame {f}");
            assert_eq!(a, particles(&loaded, f, SYSTEM), "frame {f} after a resume");
        }
    }
}

#[test]
fn a_particle_keeps_its_look_whatever_the_others_do() {
    use_method(SolverMethod::Rapier);
    let make = |lifetime: f32, prototypes: u32| {
        let mut s = scene([0.0, 1.0, 0.0], SECOND, |e| {
            e.lifetime = lifetime;
            e.lifetime_random = 0.0;
            e.size_random = 0.8;
        });
        s.particles[0].prototypes = prototypes;
        s.particles[0].collide = false;
        run(s, SECOND)
    };
    let long = make(0.0, 4);
    let short = make(0.2, 4);
    let a = particles(&long, SECOND, SYSTEM);
    let b = particles(&short, SECOND, SYSTEM);
    for (i, id) in b.ids.iter().enumerate() {
        let j = a.ids.iter().position(|x| x == id).unwrap();
        assert_eq!(a.prototypes[j], b.prototypes[i], "particle {id}");
        assert_eq!(a.scales[j], b.scales[i], "particle {id}");
    }
    assert!(a.prototypes.iter().all(|&p| p < 4));
    assert!(
        (0..4).all(|k| a.prototypes.contains(&k)),
        "{:?}",
        a.prototypes
    );
}

#[test]
fn shape_and_surface_emitters_put_particles_on_their_shape() {
    use_method(SolverMethod::Rapier);
    let check = |source: EmitterSource, test: &dyn Fn(Vec3) -> bool| {
        let mut s = scene([0.0, 5.0, 0.0], 3, |e| {
            e.source = source;
            e.rate = 0.0;
            e.burst = 200;
            e.speed = 0.0;
        });
        s.settings.gravity = [0.0; 3];
        s.particles[0].collide = false;
        let sim = run(s, 2);
        let p = particles(&sim, 2, SYSTEM);
        assert_eq!(p.len(), 200);
        for q in &p.positions {
            assert!(test([q[0], q[1] - 5.0, q[2]]), "{q:?}");
        }
    };
    check(EmitterSource::Sphere { radius: 1.0 }, &|p| {
        (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() <= 1.0 + 1.0e-4
    });
    check(
        EmitterSource::Box {
            half_extents: [1.0, 0.5, 0.25],
        },
        &|p| p[0].abs() <= 1.0 && p[1].abs() <= 0.5 && p[2].abs() <= 0.25,
    );
    check(EmitterSource::Disc { radius: 2.0 }, &|p| {
        p[1].abs() < 1.0e-5 && (p[0] * p[0] + p[2] * p[2]).sqrt() <= 2.0 + 1.0e-4
    });
    let triangles = vec![[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]];
    check(EmitterSource::Surface { triangles }, &|p| {
        p[1].abs() < 1.0e-5 && p[0] >= -1.0e-5 && p[2] >= -1.0e-5 && p[0] + p[2] <= 1.0 + 1.0e-5
    });
}

#[test]
fn a_full_system_stops_emitting() {
    use_method(SolverMethod::Rapier);
    let mut s = scene([0.0, 1.0, 0.0], SECOND, |e| {
        e.rate = 1000.0;
        e.lifetime = 0.0;
    });
    s.particles[0].max_particles = 30;
    let sim = run(s, SECOND);
    assert_eq!(particles(&sim, SECOND, SYSTEM).len(), 30);
}

#[test]
fn bad_particle_setups_are_refused() {
    use_method(SolverMethod::Rapier);
    let refused = |change: &dyn Fn(&mut SimSetup)| {
        let mut s = one_particle([0.0; 3], 5);
        change(&mut s);
        assert!(Simulation::new(s).is_err(), "should be refused");
    };
    refused(&|s| s.particles[0].radius = 0.0);
    refused(&|s| s.particles[0].prototypes = 0);
    refused(&|s| s.particles[0].emitters[0].spread = 4.0);
    refused(&|s| s.particles[0].emitters[0].end = 0);
    refused(&|s| {
        s.particles[0].emitters[0].source = EmitterSource::ParticleHits {
            system: ParticleSystemId(999),
        }
    });
    refused(&|s| s.particles[0].id = ParticleSystemId(GROUND_ID.0));
    refused(&|s| {
        let again = s.particles[0].clone();
        s.particles.push(again);
    });
}

#[test]
fn a_setup_without_particles_keeps_its_hash() {
    use_method(SolverMethod::Rapier);
    let mut s = one_particle([0.0; 3], 5);
    s.particles.clear();
    let json = serde_json::to_string(&s).unwrap();
    assert!(!json.contains("particles"), "{json}");
}

#[test]
fn particles_go_to_usd_as_points() {
    use_method(SolverMethod::Rapier);
    let sim = run(one_particle([0.0, 1.0, 0.0], 5), 5);
    let usda = sim.to_usda();
    assert!(usda.contains("def Points \"particles_100\""), "{usda}");
    for name in [
        "points",
        "ids",
        "widths",
        "velocities",
        "primvars:prototype",
    ] {
        assert!(usda.contains(&format!("{name}.timeSamples")), "{name}");
    }
    // Frame 1 has none; frame 2 has the one particle of width 0.1.
    assert!(
        usda.contains("1: [],") && usda.contains("2: [0.1],"),
        "{usda}"
    );
}
