//! Particles on the graphics card (stage 7) against the CPU path: the
//! same particles (ids, counts, hits, deaths, the limit) and positions
//! within a small tolerance; the same result twice on one machine; the
//! cache says which made it; systems the card can't step stay on the CPU.
//!
//! Without a graphics card that can compute, each test says so and passes.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::solver::ComputePath;
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 100;
const SPARKS: u64 = 101;
const EMITTER: u64 = 200;
const FRAMES: i32 = 49;
/// Metres and metres per second. The card and the CPU round differently
/// (fused multiply-adds, other square roots), and bounces carry that on.
const TOLERANCE: f32 = 2.0e-3;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn on(mut setup: SimSetup, compute: Compute) -> SimSetup {
    setup.settings.compute = compute;
    setup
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

/// Whether this machine has a card that computes; prints why a test does
/// nothing when it hasn't.
fn have_gpu() -> bool {
    if std::env::var_os("OPERANDI_TEST_GPU").is_some_and(|value| value == "off") {
        println!("GPU tests disabled by OPERANDI_TEST_GPU");
        return false;
    }
    let ok = crate::particle_gpu::gpu().is_some();
    if !ok {
        println!("no graphics card that can compute; nothing to compare");
    }
    ok
}

/// A fountain over a ground box, a ball and a tilted capsule, with
/// bounce, friction, roll, drag and random lifetimes.
fn fountain(frames: i32) -> SimSetup {
    let (ground_body, ground_collider) = ground();
    let ball = body(10, BodyKind::Static, [0.6, 0.4, 0.0]);
    let ball_collider = collider(BodyId(10), ColliderShape::Sphere { radius: 0.4 });
    let mut pole = body(11, BodyKind::Static, [-0.5, 0.5, 0.3]);
    pole.start_pose.rotation = [0.0, 0.0, 0.3826834, 0.9238795];
    let pole_collider = collider(
        BodyId(11),
        ColliderShape::Capsule {
            half_height: 0.5,
            radius: 0.15,
        },
    );
    let mut e = EmitterDesc::new(EmitterId(EMITTER), Pose::at([0.0, 1.5, 0.0]), 2, frames);
    e.rate = 240.0;
    e.speed = 3.0;
    e.speed_random = 0.3;
    e.spread = 0.6;
    e.lifetime = 1.3;
    e.lifetime_random = 0.4;
    e.spin = 2.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(e);
    SimSetup {
        settings: settings(frames),
        bodies: vec![ground_body, ball, pole],
        colliders: vec![ground_collider, ball_collider, pole_collider],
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

/// The same particles, and their state within `TOLERANCE`.
fn assert_close(cpu: &ParticleFrame, gpu: &ParticleFrame, what: &str) {
    assert_eq!(cpu.ids, gpu.ids, "{what}: the same particles");
    assert_eq!(cpu.next_id, gpu.next_id, "{what}");
    assert_eq!(cpu.carry, gpu.carry, "{what}");
    assert_eq!(cpu.hits.len(), gpu.hits.len(), "{what}: hits");
    assert_eq!(cpu.deaths.len(), gpu.deaths.len(), "{what}: deaths");
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() <= TOLERANCE);
    for i in 0..cpu.len() {
        assert!(
            near(cpu.positions[i], gpu.positions[i]),
            "{what}: particle {} at {:?} on the CPU, {:?} on the card",
            cpu.ids[i],
            cpu.positions[i],
            gpu.positions[i]
        );
        assert!(
            near(cpu.velocities[i], gpu.velocities[i]),
            "{what}: particle {} moving {:?} / {:?}",
            cpu.ids[i],
            cpu.velocities[i],
            gpu.velocities[i]
        );
        assert!((cpu.ages[i] - gpu.ages[i]).abs() < 1.0e-5, "{what}");
    }
    for (a, b) in cpu.hits.iter().zip(&gpu.hits) {
        assert!(near(*a, *b), "{what}: hit {a:?} / {b:?}");
    }
    for (a, b) in cpu.deaths.iter().zip(&gpu.deaths) {
        assert!(near(*a, *b), "{what}: death {a:?} / {b:?}");
    }
}

#[test]
fn the_card_matches_the_cpu_within_tolerance() {
    if !have_gpu() {
        return;
    }
    // A short run: long enough for bounces, rolling and deaths, short
    // enough that rounding hasn't grown past the tolerance.
    let frames = 25;
    let cpu = run(fountain(frames), frames);
    let gpu = run(on(fountain(frames), Compute::Gpu), frames);
    for frame in [2, 6, 12, 18, frames] {
        let c = particles(&cpu, frame, SYSTEM);
        let g = particles(&gpu, frame, SYSTEM);
        assert_close(&c, &g, &format!("frame {frame}"));
    }
    let last = particles(&gpu, frames, SYSTEM);
    assert!(last.len() > 100, "a fountain: {}", last.len());
    let hits: usize = (2..=frames)
        .map(|f| particles(&gpu, f, SYSTEM).hits.len())
        .sum();
    assert!(hits > 50, "particles hit the bodies: {hits}");
}

#[test]
fn the_limit_hits_deaths_and_their_emitters_match() {
    if !have_gpu() {
        return;
    }
    // A small limit that fills and frees up as particles die on the
    // ground, and a second system fed by those hits and deaths.
    let setup = || {
        let mut s = fountain(FRAMES);
        s.particles[0].max_particles = 40;
        s.particles[0].die_on_hit = true;
        s.particles[0].emitters[0].lifetime = 0.6;
        let mut sparks = ParticleSystemDesc::new(ParticleSystemId(SPARKS));
        for (n, source) in [
            EmitterSource::ParticleHits {
                system: ParticleSystemId(SYSTEM),
            },
            EmitterSource::ParticleDeaths {
                system: ParticleSystemId(SYSTEM),
            },
        ]
        .into_iter()
        .enumerate()
        {
            let mut e =
                EmitterDesc::new(EmitterId(EMITTER + 1 + n as u64), Pose::IDENTITY, 2, FRAMES);
            e.source = source;
            e.rate = 1.0;
            e.lifetime = 0.3;
            sparks.emitters.push(e);
        }
        s.particles.push(sparks);
        s
    };
    let cpu = run(setup(), FRAMES);
    let gpu = run(on(setup(), Compute::Gpu), FRAMES);
    let mut full = false;
    for frame in 2..=FRAMES {
        let c = particles(&cpu, frame, SYSTEM);
        let g = particles(&gpu, frame, SYSTEM);
        assert_eq!(
            c.ids, g.ids,
            "frame {frame}: the limit lets the same ones live"
        );
        assert_eq!(c.hits.len(), g.hits.len(), "frame {frame}");
        assert_eq!(c.deaths.len(), g.deaths.len(), "frame {frame}");
        full |= g.len() == 40;
        let c = particles(&cpu, frame, SPARKS);
        let g = particles(&gpu, frame, SPARKS);
        assert_eq!(c.ids, g.ids, "frame {frame}: sparks");
    }
    assert!(full, "the limit was reached");
}

/// A huge burst under a tiny limit: the card is handed at most the limit
/// per substep (not the whole burst) and keeps the same particles the CPU
/// does (review of #862).
#[test]
fn a_huge_burst_under_a_small_limit_matches() {
    if !have_gpu() {
        return;
    }
    let setup = || {
        let mut s = fountain(8);
        s.particles[0].max_particles = 1;
        s.particles[0].emitters[0].burst = 2_000_000;
        s
    };
    let cpu = run(setup(), 8);
    let gpu = run(on(setup(), Compute::Gpu), 8);
    for frame in 2..=8 {
        let (c, g) = (
            particles(&cpu, frame, SYSTEM),
            particles(&gpu, frame, SYSTEM),
        );
        assert_eq!(c.ids, g.ids, "frame {frame}");
        assert_eq!(c.next_id, g.next_id, "frame {frame}");
        assert!(g.len() <= 1);
    }
}

#[test]
fn the_card_gives_the_same_result_twice_and_the_cache_says_so() {
    if !have_gpu() {
        return;
    }
    let a = run(on(fountain(FRAMES), Compute::Gpu), FRAMES);
    let b = run(on(fountain(FRAMES), Compute::Gpu), FRAMES);
    for frame in [10, 30, FRAMES] {
        assert_eq!(
            particles(&a, frame, SYSTEM),
            particles(&b, frame, SYSTEM),
            "frame {frame}: bit for bit"
        );
    }
    let ComputePath::Gpu { device, .. } = a.compute_path() else {
        panic!("made on the card: {:?}", a.compute_path());
    };
    assert!(!device.is_empty());
    let path = scratch("gpu-made-by").join("fountain.opsim");
    a.save(&path, 1).unwrap();
    assert_eq!(opsim::read_all(&path).unwrap()[0].made_by, a.compute_path());
    // Resuming from a saved cache steps on to the same frames.
    let mut resumed = Simulation::load(&path, 1, on(fountain(FRAMES + 10), Compute::Gpu)).unwrap();
    resumed
        .advance_to(FRAMES + 10, &AtomicBool::new(false), |_| {})
        .unwrap();
    let straight = run(on(fountain(FRAMES + 10), Compute::Gpu), FRAMES + 10);
    assert_eq!(
        particles(&resumed, FRAMES + 10, SYSTEM),
        particles(&straight, FRAMES + 10, SYSTEM)
    );
    // The CPU path's cache says CPU.
    assert_eq!(run(fountain(3), 3).compute_path(), ComputePath::Cpu);
}

#[test]
fn a_force_or_a_hull_keeps_the_system_on_the_cpu() {
    if !have_gpu() {
        return;
    }
    // A force that reaches the system.
    let with_force = || {
        let mut s = fountain(12);
        s.forces.push(ForceDesc {
            by_value: None,
            id: ForceId(300),
            kind: ForceKind::Directional,
            frame: Pose::IDENTITY,
            strength: 2.0,
            per_mass: true,
            falloff: None,
            bodies: None,
            track: None,
            surface: None,
        });
        s
    };
    let cpu = run(with_force(), 12);
    let gpu = run(on(with_force(), Compute::Gpu), 12);
    assert_eq!(gpu.compute_path(), ComputePath::Cpu);
    assert_eq!(particles(&cpu, 12, SYSTEM), particles(&gpu, 12, SYSTEM));
    // A force naming another body leaves it on the card.
    let mut elsewhere = with_force();
    elsewhere.forces[0].bodies = Some(vec![BodyId(10)]);
    let gpu = run(on(elsewhere, Compute::Gpu), 3);
    assert!(matches!(gpu.compute_path(), ComputePath::Gpu { .. }));
    // A convex hull collider.
    let with_hull = || {
        let mut s = fountain(12);
        s.colliders[1].shape = ColliderShape::ConvexHull {
            points: vec![
                [0.0, 0.0, 0.0],
                [0.4, 0.0, 0.0],
                [0.0, 0.4, 0.0],
                [0.0, 0.0, 0.4],
            ],
        };
        s
    };
    let cpu = run(with_hull(), 12);
    let gpu = run(on(with_hull(), Compute::Gpu), 12);
    assert_eq!(gpu.compute_path(), ComputePath::Cpu);
    assert_eq!(particles(&cpu, 12, SYSTEM), particles(&gpu, 12, SYSTEM));
}

#[test]
fn the_compute_choice_changes_the_hash_only_when_set() {
    let cpu = fountain(5);
    assert_eq!(on(fountain(5), Compute::Cpu).setup_hash(), cpu.setup_hash());
    assert_ne!(on(fountain(5), Compute::Gpu).setup_hash(), cpu.setup_hash());
}

/// How much faster the card is: a fountain of 20 000 particles a second
/// for two seconds, on each path. Run with
/// `cargo test --release --workspace --features operandi-app/physics -- particle_gpu_speed --ignored --nocapture`.
#[test]
#[ignore = "opt-in timing probe on the real graphics card"]
fn particle_gpu_speed() {
    if !have_gpu() {
        return;
    }
    let frames = 49;
    let setup = || {
        let mut s = fountain(frames);
        // OPERANDI_GPU_PROBE_RATE and _SUBSTEPS make it bigger.
        let number = |name: &str, default: f32| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        s.particles[0].emitters[0].rate = number("OPERANDI_GPU_PROBE_RATE", 20_000.0);
        s.settings.substeps = number("OPERANDI_GPU_PROBE_SUBSTEPS", 4.0) as u32;
        s.particles[0].max_particles = 2_000_000;
        s.particles[0].emitters[0].lifetime = 4.0;
        s
    };
    for compute in [Compute::Cpu, Compute::Gpu] {
        let started = std::time::Instant::now();
        let sim = run(on(setup(), compute), frames);
        let took = started.elapsed();
        let count = particles(&sim, frames, SYSTEM).len();
        println!(
            "{compute:?}: {count} particles at the end, {frames} frames in {:.2} s ({:.1} ms a frame)",
            took.as_secs_f64(),
            took.as_secs_f64() * 1000.0 / f64::from(frames - 1)
        );
    }
}
