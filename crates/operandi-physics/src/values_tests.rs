//! Simulation values on particles (values.rs): what emitters give,
//! `stick` that holds a particle on a moving body, `sleep` that keeps it
//! still, `remove` that takes it out, runs that stay exact, and cache files
//! from before values.

use std::sync::atomic::AtomicBool;

use crate::opsim::{PARTICLES_FORMAT, PARTICLES_FORMAT_NO_VALUES, particle_frames};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::values::{Channel, REMOVE, SLEEP, STICK, STUCK, Values};
use crate::*;

const SYSTEM: u64 = 100;
const EMITTER: u64 = 200;
const PLATFORM: u64 = 3;
/// One second at 24 frames per second.
const SECOND: i32 = 24;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn particles(sim: &Simulation, frame: i32) -> ParticleFrame {
    sim.frame(frame).unwrap().state.particles[0].clone()
}

/// The platform's place at `frame`: it slides along +x at 0.5 m/s.
fn platform_at(frame: i32) -> Vec3 {
    [0.5 * (frame - 1) as f32 / SECOND as f32, 0.0, 0.0]
}

/// A kinematic slab 1 m wide whose top is at y = 0.05, sliding along x,
/// and a burst of `count` particles dropped onto it from y = 0.3, each
/// with `values`.
fn scene(count: u32, values: &[(&str, f32)], frames: i32) -> SimSetup {
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at([0.0, 0.3, 0.0]), 2, frames);
    e.source = EmitterSource::Box {
        half_extents: [0.2, 0.0, 0.2],
    };
    e.rate = 0.0;
    e.burst = count;
    e.speed = 0.0;
    e.lifetime = 0.0;
    e.values = values.iter().map(|(n, v)| (n.to_string(), *v)).collect();
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.radius = 0.02;
    system.bounce = 0.5;
    system.emitters.push(e);
    let mut setup = falling_cubes(0, frames);
    setup.bodies.clear();
    setup.colliders.clear();
    setup
        .bodies
        .push(body(PLATFORM, BodyKind::Kinematic, platform_at(1)));
    setup.colliders.push(collider(
        BodyId(PLATFORM),
        ColliderShape::Box {
            half_extents: [0.5, 0.05, 0.5],
        },
    ));
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(PLATFORM),
        first_frame: 1,
        poses: (1..=frames).map(|f| Pose::at(platform_at(f))).collect(),
    });
    setup.particles.push(system);
    setup
}

#[test]
fn values_keep_their_elements_in_order() {
    let mut v = Values::default();
    v.push(0, &[("heat".into(), 2.0)]);
    v.push(1, &[]);
    v.push(2, &[(STICK.into(), 1.0)]);
    assert_eq!(v.get("heat"), Some(&[2.0, 0.0, 0.0][..]));
    assert_eq!(v.get(STICK), Some(&[0.0, 0.0, 1.0][..]));
    assert_eq!(v.value(SLEEP, 1), 0.0, "a name nobody has is its default");
    assert!(v.is_consistent(3));
    v.retain(&[true, false, true]);
    assert_eq!(v.get("heat"), Some(&[2.0, 0.0][..]));
    assert_eq!(v.get(STICK), Some(&[0.0, 1.0][..]));
    v.set("heat", 1, 2, 5.0);
    assert_eq!(v.value("heat", 1), 5.0);
    assert!(!v.is_consistent(3));
    let twice = Values {
        channels: vec![
            Channel {
                name: "a".into(),
                data: vec![0.0],
            },
            Channel {
                name: "a".into(),
                data: vec![0.0],
            },
        ],
    };
    assert!(!twice.is_consistent(1));
}

#[test]
fn emitted_particles_carry_their_emitters_values() {
    let sim = run(scene(5, &[("heat", 3.0)], 3), 3);
    let p = particles(&sim, 3);
    assert_eq!(p.len(), 5);
    assert_eq!(p.values.get("heat"), Some(&[3.0; 5][..]));
}

#[test]
fn sticky_particles_ride_the_moving_body_where_they_landed() {
    let frames = SECOND;
    let sim = run(scene(20, &[(STICK, 1.0)], frames), frames);
    let landed = particles(&sim, 12);
    let end = particles(&sim, frames);
    assert_eq!(end.len(), 20);
    assert!(end.values.get(STUCK).unwrap().iter().all(|&s| s > 0.0));
    // From frame 12 to the end the platform moved 0.25 m along x, and so
    // did every particle, exactly; none bounced or slid.
    let moved = platform_at(frames)[0] - platform_at(12)[0];
    for (a, b) in landed.positions.iter().zip(&end.positions) {
        assert!((b[0] - a[0] - moved).abs() < 1e-4, "{a:?} -> {b:?}");
        assert!((b[1] - a[1]).abs() < 1e-4 && (b[2] - a[2]).abs() < 1e-4);
    }
    for v in &end.velocities {
        assert!((v[0] - 0.5).abs() < 1e-3 && v[1].abs() < 1e-3, "{v:?}");
    }
    // Without stick they aren't held (that they bounce is
    // `half_sticky_particles_bounce_less`); at rest, friction and rolling
    // resistance let them ride along too.
    let loose = particles(&run(scene(20, &[], frames), frames), frames);
    assert!(loose.values.get(STUCK).is_none());
}

#[test]
fn half_sticky_particles_bounce_less() {
    let highest_after_landing = |stick: f32| {
        let sim = run(scene(10, &[(STICK, stick)], 14), 14);
        (8..=14)
            .map(|f| {
                particles(&sim, f)
                    .positions
                    .iter()
                    .map(|x| x[1])
                    .fold(0.0, f32::max)
            })
            .fold(0.0, f32::max)
    };
    let (none, half) = (highest_after_landing(0.0), highest_after_landing(0.5));
    assert!(half < none - 0.005, "{none} {half}");
}

#[test]
fn sleeping_particles_stay_where_they_were_made() {
    let sim = run(scene(5, &[(SLEEP, 1.0)], 10), 10);
    let made = particles(&sim, 2);
    let end = particles(&sim, 10);
    assert_eq!(made.positions, end.positions);
    assert!(end.velocities.iter().all(|v| *v == [0.0; 3]));
}

#[test]
fn removed_particles_are_gone() {
    let sim = run(scene(5, &[(REMOVE, 1.0)], 4), 4);
    assert_eq!(particles(&sim, 4).len(), 0);
    let kept = run(scene(5, &[(REMOVE, 0.0)], 4), 4);
    assert_eq!(particles(&kept, 4).len(), 5);
}

#[test]
fn bad_value_names_are_refused() {
    for (name, v) in [
        ("", 1.0),
        ("a b", 1.0),
        (STUCK, 1.0),
        ("stuckX", 0.0),
        ("heat", f32::NAN),
    ] {
        let err = Simulation::new(scene(1, &[(name, v)], 4))
            .err()
            .expect(name);
        assert!(err.to_string().contains("value"), "{err}");
    }
    let mut twice = scene(1, &[("heat", 1.0)], 4);
    twice.particles[0].emitters[0]
        .values
        .push(("heat".into(), 2.0));
    assert!(Simulation::new(twice).is_err());
}

#[test]
fn sticky_runs_resume_bit_for_bit_and_files_keep_the_values() {
    let straight = run(scene(10, &[(STICK, 1.0), ("heat", 2.0)], 16), 16);
    let dir = scratch("values-resume");
    let path = dir.join("values.opsim");
    run(scene(10, &[(STICK, 1.0), ("heat", 2.0)], 16), 9)
        .save(&path, 1)
        .unwrap();
    let mut loaded =
        Simulation::load(&path, 1, scene(10, &[(STICK, 1.0), ("heat", 2.0)], 16)).unwrap();
    assert_eq!(particles(&loaded, 9), particles(&straight, 9));
    loaded
        .advance_to(16, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in 1..=16 {
        assert_eq!(particles(&loaded, f), particles(&straight, f), "frame {f}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn particle_frames_from_before_values_read_without_them() {
    let mut frame = ParticleFrame {
        system: ParticleSystemId(SYSTEM),
        ids: vec![4],
        positions: vec![[1.0, 2.0, 3.0]],
        velocities: vec![[0.0; 3]],
        orientations: vec![[0.0, 0.0, 0.0, 1.0]],
        spins: vec![[0.0; 3]],
        scales: vec![1.0],
        ages: vec![0.5],
        lifetimes: vec![0.0],
        prototypes: vec![0],
        next_id: 5,
        ..ParticleFrame::default()
    };
    let old = (
        frame.system,
        frame.ids.clone(),
        frame.positions.clone(),
        frame.velocities.clone(),
        frame.orientations.clone(),
        frame.spins.clone(),
        frame.scales.clone(),
        frame.ages.clone(),
        frame.lifetimes.clone(),
        frame.prototypes.clone(),
        frame.next_id,
        frame.carry.clone(),
        frame.hits.clone(),
        frame.deaths.clone(),
    );
    let body = postcard::to_stdvec(&vec![(7i32, vec![old])]).unwrap();
    let read = particle_frames(PARTICLES_FORMAT_NO_VALUES, &body).unwrap();
    assert_eq!(read, vec![(7, vec![frame.clone()])]);
    frame.values.push(0, &[("heat".into(), 1.0)]);
    let body = postcard::to_stdvec(&vec![(7i32, vec![frame.clone()])]).unwrap();
    let read = particle_frames(PARTICLES_FORMAT, &body).unwrap();
    assert_eq!(read, vec![(7, vec![frame])]);
}

mod material {
    //! `sleep` on material points.
    use super::*;
    use crate::abort::Abort;
    use crate::mpm_tests::{block, points, run, scene, slab};
    use crate::mpm_world::MpmWorld;
    use crate::opsim::{MPMS_FORMAT, MPMS_FORMAT_NO_VALUES, mpm_frames};
    use crate::shape_cache::ShapeCache;
    use crate::smoke_tests::still_state;

    /// A sand column 20 cm wide and 40 cm tall standing on the ground.
    fn column(values: &[(&str, f32)]) -> SimSetup {
        let mut sand = slab(
            MpmMaterial::sand(),
            block([-0.1, 0.0, -0.05], [0.1, 0.4, 0.05]),
        );
        sand.values = values.iter().map(|(n, v)| (n.to_string(), *v)).collect();
        scene(sand, 12)
    }

    #[test]
    fn sleeping_sand_holds_its_shape_and_loose_sand_slumps() {
        let held = run(column(&[(SLEEP, 1.0)]), 12);
        let (start, end) = (points(&held, 1), points(&held, 12));
        assert_eq!(start.positions, end.positions);
        assert!(end.velocities.iter().all(|v| *v == [0.0; 3]));
        assert_eq!(end.values.get(SLEEP).unwrap().len(), end.ids.len());
        let loose = points(&run(column(&[]), 12), 12);
        let top = |p: &MpmFrame| p.positions.iter().map(|x| x[1]).fold(0.0, f32::max);
        assert!(top(&loose) < top(&start) - 0.05, "{}", top(&loose));
    }

    #[test]
    fn loose_sand_lands_on_sleeping_sand_and_stays_above_it() {
        // The lower half sleeps; the upper half rests on it.
        let setup = column(&[]);
        let world = MpmWorld::new(&setup, &mut ShapeCache::default())
            .unwrap()
            .unwrap();
        let mut state = world.start();
        let n = state[0].ids.len();
        let lower: Vec<bool> = state[0].positions.iter().map(|x| x[1] < 0.2).collect();
        for (i, &low) in lower.iter().enumerate() {
            state[0]
                .values
                .set(SLEEP, i, n, if low { 1.0 } else { 0.0 });
        }
        let held_before: Vec<Vec3> = (0..n)
            .filter(|&i| lower[i])
            .map(|i| state[0].positions[i])
            .collect();
        let bodies = still_state(&setup);
        for frame in 2..=12 {
            world.step(
                &mut state,
                (&bodies, &bodies),
                Vec::new(),
                (frame, &Default::default()),
                &Abort::never(),
            );
        }
        let held_after: Vec<Vec3> = (0..n)
            .filter(|&i| lower[i])
            .map(|i| state[0].positions[i])
            .collect();
        assert_eq!(held_before, held_after);
        let lowest_loose = (0..n)
            .filter(|&i| !lower[i])
            .map(|i| state[0].positions[i][1])
            .fold(f32::MAX, f32::min);
        assert!(
            lowest_loose > 0.15,
            "loose sand fell into the held sand: {lowest_loose}"
        );
    }

    #[test]
    fn material_frames_from_before_values_read_without_them() {
        let run = run(column(&[("heat", 2.0)]), 2);
        let mut frame = points(&run, 2);
        assert_eq!(frame.values.get("heat").unwrap()[0], 2.0);
        let body = postcard::to_stdvec(&vec![(2i32, vec![frame.clone()])]).unwrap();
        let read = mpm_frames(MPMS_FORMAT, &body).unwrap().unwrap();
        assert_eq!(read, vec![(2, vec![frame.clone()])]);
        frame.values = Values::default();
        let old = (
            frame.mpm,
            frame.ids.clone(),
            frame.positions.clone(),
            frame.velocities.clone(),
            frame.affine.clone(),
            frame.deformation.clone(),
            frame.plastic.clone(),
            frame.rest.clone(),
            frame.rest_distortion.clone(),
        );
        let body = postcard::to_stdvec(&vec![(2i32, vec![old])]).unwrap();
        let read = mpm_frames(MPMS_FORMAT_NO_VALUES, &body).unwrap().unwrap();
        assert_eq!(read, vec![(2, vec![frame])]);
    }
}
