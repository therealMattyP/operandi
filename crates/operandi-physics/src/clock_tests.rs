//! Slow motion (clock.rs): every solver steps simulated time, not frame
//! time. A run at a quarter of the speed over 24 frames covers the same
//! simulated quarter second as a real-time run over 6, so things fall,
//! fly and rise about as far; and a scale that changes from frame to
//! frame resumes exactly from a checkpoint.

use std::sync::atomic::AtomicBool;

use crate::clock::{Clock, MAX_TIME_SCALE, MIN_TIME_SCALE};
use crate::test_scenes::*;
use crate::*;

/// Frames of the slow run, and its scale: a quarter second at 24 fps.
const SLOW_FRAMES: i32 = 24;
const SLOW: f32 = 0.25;
/// Frames of the real-time run that cover the same simulated time.
const REAL_FRAMES: i32 = 6;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn empty(frames: i32) -> SimSetup {
    SimSetup {
        settings: settings(frames),
        bodies: Vec::new(),
        colliders: Vec::new(),
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        shape_hook_key: None,
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

/// How far a free fall gets in `seconds`.
fn fall(seconds: f32) -> f32 {
    0.5 * -EARTH_GRAVITY[1] * seconds * seconds
}

/// Runs `make` slowly over [`SLOW_FRAMES`] and in real time over
/// [`REAL_FRAMES`] and returns what `measure` reads at the end of each,
/// and of a real-time run over [`SLOW_FRAMES`]. `make` gets the frame
/// count and the time scale of the run.
fn slow_and_real(
    make: impl Fn(i32, f32) -> SimSetup,
    measure: impl Fn(&Simulation, i32) -> f32,
) -> (f32, f32, f32) {
    // From the start frame 1, `n` steps end at frame `n + 1`.
    let (slow_end, real_end) = (SLOW_FRAMES + 1, REAL_FRAMES + 1);
    let mut slow = make(slow_end, SLOW);
    slow.settings.time_scale = vec![SLOW];
    let slow = measure(&run(slow, slow_end), slow_end);
    let real = measure(&run(make(real_end, 1.0), real_end), real_end);
    let long = measure(&run(make(slow_end, 1.0), slow_end), slow_end);
    (slow, real, long)
}

/// The slow run matches the real-time run of the same simulated time
/// within `share` of what it measures, and is far from the real-time run
/// of the same frames.
fn assert_slowed(what: &str, (slow, real, long): (f32, f32, f32), share: f32) {
    assert!(
        (slow - real).abs() <= share * real.abs(),
        "{what}: slow motion gave {slow}, real time over the same simulated time {real}"
    );
    assert!(
        slow.abs() < 0.5 * long.abs(),
        "{what}: slow motion gave {slow}, as far as real time over the same frames ({long})"
    );
}

#[test]
fn a_steady_clock_adds_up_frames_as_before() {
    let mut s = settings(48);
    let real = Clock::new(&s);
    let frame_seconds = 1.0 / 24.0_f32;
    assert_eq!(real.step_seconds(10) as f32, frame_seconds);
    assert_eq!(
        real.elapsed(10, 0.5),
        (10 - 1 - s.frame_start) as f32 * frame_seconds + 0.5 * frame_seconds
    );
    assert_eq!(real.time(10), 10.0 * frame_seconds);
    s.time_scale = vec![0.5];
    let slow = Clock::new(&s);
    assert_eq!(slow.step_seconds(10), real.step_seconds(10) * 0.5);
    assert_eq!(slow.elapsed(10, 1.0), 9.0 * 0.5 * frame_seconds);
}

#[test]
fn a_changing_clock_sums_its_steps_and_holds_the_last() {
    let mut s = settings(48);
    // Steps into frames 2, 3, 4 at 1, 0.5, 0.25; after that 0.25 holds.
    s.time_scale = vec![1.0, 0.5, 0.25];
    let c = Clock::new(&s);
    let f = 1.0 / 24.0;
    let close = |a: f64, b: f64| (a - b).abs() < 1e-7;
    assert!(close(c.step_seconds(2), f));
    assert!(close(c.step_seconds(4), 0.25 * f));
    assert!(close(c.step_seconds(40), 0.25 * f), "the last scale holds");
    assert!(close(f64::from(c.elapsed(3, 1.0)), 1.5 * f));
    assert!(close(f64::from(c.elapsed(4, 0.5)), 1.625 * f));
    assert!(close(f64::from(c.elapsed(6, 1.0)), (1.75 + 0.5) * f));
    assert!(close(c.seconds_between(0.0, 2.0), 1.5 * f));
    assert!(close(c.seconds_between(1.0, 5.0), (0.5 + 0.25 * 3.0) * f));
}

#[test]
fn the_time_scale_is_checked_and_left_out_of_the_hash_while_empty() {
    let setup = falling_cubes(1, 10);
    let json = serde_json::to_string(&setup.settings).unwrap();
    assert!(!json.contains("time_scale"), "an empty scale isn't written");
    let mut slow = setup.clone();
    slow.settings.time_scale = vec![0.5];
    assert_ne!(slow.setup_hash(), setup.setup_hash());
    for bad in [
        0.0,
        -1.0,
        f32::NAN,
        MIN_TIME_SCALE / 2.0,
        MAX_TIME_SCALE * 2.0,
    ] {
        let mut s = setup.clone();
        s.settings.time_scale = vec![1.0, bad];
        assert!(s.validate().is_err(), "a scale of {bad} is refused");
    }
}

both_solvers! {
    fn a_body_falls_by_simulated_time() {
        let make = |frames, _| {
            let mut s = empty(frames);
            let mut ball = body(1, BodyKind::Dynamic, [0.0, 10.0, 0.0]);
            ball.may_sleep = false;
            s.bodies.push(ball);
            s.colliders.push(collider(BodyId(1), ColliderShape::Sphere { radius: 0.1 }));
            s
        };
        let drop = |sim: &Simulation, frame: i32| {
            10.0 - sim.frame(frame).unwrap().state.bodies[0].pose.position[1]
        };
        let measured = slow_and_real(make, drop);
        assert_slowed("body", measured, 0.05);
        let seconds = SLOW_FRAMES as f32 / 24.0 * SLOW;
        assert!((measured.0 - fall(seconds)).abs() < 0.1 * fall(seconds));
    }
}

#[test]
fn particles_fly_by_simulated_time() {
    let make = |frames, _| {
        let mut s = empty(frames);
        // A burst in the first step (into frame 2).
        let mut e = EmitterDesc::new(EmitterId(2), Pose::at([0.0, 10.0, 0.0]), 2, 2);
        e.rate = 0.0;
        e.burst = 1;
        e.speed = 0.0;
        e.speed_random = 0.0;
        e.spread = 0.0;
        let mut system = ParticleSystemDesc::new(ParticleSystemId(1));
        system.emitters.push(e);
        s.particles.push(system);
        s
    };
    let drop = |sim: &Simulation, frame: i32| {
        let p = &sim.frame(frame).unwrap().state.particles[0];
        10.0 - p.positions[0][1]
    };
    assert_slowed("particle", slow_and_real(make, drop), 0.1);
}

#[test]
fn cloth_falls_by_simulated_time() {
    let make = |frames, _| {
        let (points, triangles) = crate::cloth_tests::grid(4, 0.5, [0.0, 10.0, 0.0], false);
        let mut s = empty(frames);
        s.cloths.push(ClothDesc::new(ClothId(1), points, triangles));
        s
    };
    let drop = |sim: &Simulation, frame: i32| {
        let c = &sim.frame(frame).unwrap().state.cloths[0];
        10.0 - c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32
    };
    assert_slowed("cloth", slow_and_real(make, drop), 0.1);
}

#[test]
fn sand_falls_by_simulated_time() {
    let make = |frames, _| {
        let points = crate::mpm_tests::block([-0.1, 0.9, -0.05], [0.1, 1.1, 0.05]);
        crate::mpm_tests::scene(crate::mpm_tests::slab(MpmMaterial::sand(), points), frames)
    };
    let drop = |sim: &Simulation, frame: i32| {
        let m = crate::mpm_tests::points(sim, frame);
        1.0 - m.positions.iter().map(|p| p[1]).sum::<f32>() / m.positions.len() as f32
    };
    assert_slowed("sand", slow_and_real(make, drop), 0.1);
}

#[test]
fn liquid_falls_by_simulated_time() {
    // A tank 2 m tall, so the real-time run over all the frames falls
    // further than the slow one before it meets the floor.
    let make = |frames, _| {
        let dx = crate::flip_tests::DX;
        let mut desc = FlipDesc::new(FlipId(1), [0.0; 3], [0.5, 2.0, 0.25], dx);
        desc.fills.push(crate::flip_tests::block_fill(
            [0.15, 1.6, 0.0],
            [0.35, 1.75, 0.25],
        ));
        crate::flip_tests::scene(desc, frames)
    };
    let drop = |sim: &Simulation, frame: i32| {
        let l = crate::flip_tests::liquid(sim, frame);
        1.675 - l.positions.iter().map(|p| p[1]).sum::<f32>() / l.positions.len() as f32
    };
    assert_slowed("liquid", slow_and_real(make, drop), 0.1);
}

#[test]
fn smoke_rises_by_simulated_time() {
    // Real time takes as many steps a frame as slow motion takes in the
    // same simulated time, so both march the air alike.
    let make = |frames, scale: f32| {
        let mut desc = crate::smoke_tests::domain(crate::smoke_tests::hot_source());
        desc.substeps = (scale / SLOW).round() as u32;
        crate::smoke_tests::scene(desc, frames)
    };
    // The height of the smoke's centre of density above the source.
    let rise = |sim: &Simulation, frame: i32| {
        let s = crate::smoke_tests::smoke(sim, frame);
        let (mut mass, mut moment) = (0.0, 0.0);
        for (at, density) in s.voxels(SmokeChannel::Density) {
            mass += density;
            moment += density * s.voxel_centre(at)[1];
        }
        moment / mass - 0.2
    };
    assert_slowed("smoke", slow_and_real(make, rise), 0.2);
}

both_solvers! {
    fn a_changing_scale_resumes_exactly() {
        let frames = 40;
        let ramp: Vec<f32> = (0..frames).map(|i| 1.0 - 0.9 * (i as f32 / frames as f32)).collect();
        let make = |gravity: f32| {
            let mut s = falling_cubes(4, frames);
            s.settings.time_scale = ramp.clone();
            s.settings.gravity = [0.0, gravity, 0.0];
            s
        };
        let pose = |sim: &Simulation| {
            let state = sim.frame(frames).unwrap().state;
            state.bodies.iter().map(|b| b.pose).collect::<Vec<_>>()
        };
        let straight = run(make(-9.81), frames);
        let mut sim = run(make(-9.81), frames);
        // Another gravity from frame 25 makes the frames after it stale;
        // going back re-steps them from the checkpoint at frame 21.
        sim.update_setup(make(-5.0), 25).unwrap();
        sim.advance_to(frames, &AtomicBool::new(false), |_| {}).unwrap();
        sim.update_setup(make(-9.81), 25).unwrap();
        sim.advance_to(frames, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(pose(&sim), pose(&straight));
    }
}

#[test]
fn an_emitter_pours_by_simulated_time_while_the_scale_changes() {
    let frames = 25;
    // Eases from real time to a tenth over the first 12 steps, then holds.
    let ramp: Vec<f32> = (0..12).map(|i| 1.0 - 0.9 * i as f32 / 11.0).collect();
    let mut desc = crate::flip_tests::tank();
    let mut e = FlipEmitter::new(
        FlipEmitterShape::Sphere { radius: 0.05 },
        Pose::at([0.5, 0.25, 0.125]),
    );
    e.rate = 0.002;
    desc.emitters.push(e);
    let mut setup = crate::flip_tests::scene(desc, frames);
    setup.settings.time_scale = ramp.clone();
    let poured = crate::flip_tests::liquid(&run(setup.clone(), frames), frames).volume();
    let clock = Clock::new(&setup.settings);
    let seconds = f64::from(clock.elapsed(frames, 1.0));
    let expected = 0.002 * seconds;
    assert!(
        (poured - expected).abs() < 0.05 * expected,
        "poured {poured} m³ in {seconds} simulated seconds, expected {expected}"
    );
    // Real time over the same frames pours far more.
    setup.settings.time_scale.clear();
    let real = crate::flip_tests::liquid(&run(setup, frames), frames).volume();
    assert!(
        real > 3.0 * poured,
        "real time poured {real}, slow motion {poured}"
    );
}
