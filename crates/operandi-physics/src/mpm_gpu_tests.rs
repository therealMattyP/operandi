//! Position-based MPM on the graphics card (`mpm_gpu.rs`): the card's
//! frames stay close to the CPU's, are the same every time and after a
//! resume, the cache says the card made them, and bodies the card can't
//! take step on the CPU. Without a graphics card that can compute, each
//! test says so and passes.

use std::sync::atomic::AtomicBool;

use crate::mpm_tests::*;
use crate::opsim_tests::scratch;
use crate::solver::ComputePath;
use crate::*;

fn on_gpu() -> bool {
    if crate::test_scenes::gpu_tests_off() {
        return false;
    }
    let gpu = crate::mpm_gpu::mpm_gpu().is_some();
    if !gpu {
        println!("no graphics card that can compute here; material stays on the CPU");
    }
    gpu
}

/// A position-based slab of `material` from `points`, computed where
/// `compute` says.
fn setup(material: MpmMaterial, points: Vec<Vec3>, compute: Compute, frames: i32) -> SimSetup {
    let mut d = slab(material, points);
    d.solver = MpmSolver::POSITION_BASED;
    let mut s = scene(d, frames);
    s.settings.compute = compute;
    s
}

fn mean_height(p: &MpmFrame) -> f32 {
    p.positions.iter().map(|x| x[1]).sum::<f32>() / p.positions.len() as f32
}

#[test]
fn a_sand_column_on_the_card_slumps_like_on_the_cpu() {
    if !on_gpu() {
        return;
    }
    let frames = SECOND;
    let cpu = run(
        setup(MpmMaterial::sand(), column(), Compute::Cpu, frames),
        frames,
    );
    let gpu = run(
        setup(MpmMaterial::sand(), column(), Compute::Gpu, frames),
        frames,
    );
    assert!(matches!(gpu.compute_path(), ComputePath::Gpu { .. }));
    assert_eq!(cpu.compute_path(), ComputePath::Cpu);
    for f in [SECOND / 4, SECOND / 2, SECOND] {
        let (a, b) = (points(&cpu, f), points(&gpu, f));
        assert_finite(&b);
        let (al, ar) = spread(&a);
        let (bl, br) = spread(&b);
        eprintln!(
            "frame {f}: cpu top {} mean {} width {}, gpu top {} mean {} width {}",
            top(&a),
            mean_height(&a),
            ar - al,
            top(&b),
            mean_height(&b),
            br - bl
        );
        assert!((top(&a) - top(&b)).abs() < 0.05, "same height at frame {f}");
        assert!(
            (mean_height(&a) - mean_height(&b)).abs() < 0.02,
            "same mean height at frame {f}"
        );
        assert!(
            ((ar - al) - (br - bl)).abs() < 0.08,
            "same spread at frame {f}"
        );
    }
}

#[test]
fn snow_and_liquid_on_the_card_stay_close_to_the_cpu() {
    if !on_gpu() {
        return;
    }
    let block = block([-0.15, 0.3, -0.05], [0.15, 0.6, 0.05]);
    for material in [MpmMaterial::snow(), MpmMaterial::liquid()] {
        let cpu = run(setup(material, block.clone(), Compute::Cpu, 12), 12);
        let gpu = run(setup(material, block.clone(), Compute::Gpu, 12), 12);
        let (a, b) = (points(&cpu, 12), points(&gpu, 12));
        assert_finite(&b);
        eprintln!(
            "{material:?}: cpu mean {} top {}, gpu mean {} top {}",
            mean_height(&a),
            top(&a),
            mean_height(&b),
            top(&b)
        );
        assert!(
            (mean_height(&a) - mean_height(&b)).abs() < 0.03,
            "{material:?} falls the same"
        );
        let mean_plastic = |p: &MpmFrame| p.plastic.iter().sum::<f32>() / p.plastic.len() as f32;
        assert!(
            (mean_plastic(&a) - mean_plastic(&b)).abs() < 0.05,
            "{material:?} keeps the same volume"
        );
    }
}

#[test]
fn the_card_gives_the_same_frames_again_and_after_a_resume() {
    if !on_gpu() {
        return;
    }
    let s = setup(MpmMaterial::sand(), column(), Compute::Gpu, SECOND);
    let straight = run(s.clone(), SECOND);
    let again = run(s.clone(), SECOND);
    let mut half = Simulation::new(s.clone()).unwrap();
    half.advance_to(SECOND / 2, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("mpm-gpu-resume").join("m.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, s).unwrap();
    loaded
        .advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [2, SECOND / 2 + 3, SECOND] {
        let a = all_points(&straight, f);
        assert_eq!(a, all_points(&again, f), "frame {f} again");
        assert_eq!(a, all_points(&loaded, f), "frame {f} after a load");
    }
    assert!(matches!(loaded.compute_path(), ComputePath::Gpu { .. }));
}

#[test]
fn the_card_keeps_sand_on_a_table() {
    if !on_gpu() {
        return;
    }
    let table = crate::test_scenes::body(2, BodyKind::Static, [0.0, 0.2, 0.0]);
    let table_collider = crate::test_scenes::collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.35, 0.05, 0.5],
        },
    );
    let sand = block([-0.1, 0.3, -0.05], [0.1, 0.45, 0.05]);
    let mut s = setup(MpmMaterial::sand(), sand, Compute::Gpu, SECOND);
    s.bodies.push(table);
    s.colliders.push(table_collider);
    let sim = run(s, SECOND);
    let p = points(&sim, SECOND);
    let lowest = p.positions.iter().map(|x| x[1]).fold(f32::MAX, f32::min);
    eprintln!("on the table on the card: lowest {lowest}");
    assert!(
        lowest > 0.25 - 0.02,
        "nothing sinks into the table ({lowest})"
    );
}

#[test]
fn mls_and_rest_layers_stay_on_the_cpu() {
    if !on_gpu() {
        return;
    }
    let mut mls = setup(MpmMaterial::sand(), column(), Compute::Gpu, 3);
    mls.mpms[0].solver = MpmSolver::Mls;
    assert_eq!(run(mls, 3).compute_path(), ComputePath::Cpu);
    let mut rest = setup(MpmMaterial::sand(), column(), Compute::Gpu, 3);
    rest.mpms[0].rest = Some(RestLayers::default());
    assert_eq!(run(rest, 3).compute_path(), ComputePath::Cpu);
}

/// Per-frame cost on the card against the CPU, on `pb_speed_probe`'s
/// column. Opt-in:
/// `cargo test --release -p operandi-physics --features gpu mpm_gpu_speed_probe -- --ignored --nocapture`
#[test]
#[ignore]
fn mpm_gpu_speed_probe() {
    if !on_gpu() {
        return;
    }
    for material in [
        MpmMaterial::sand(),
        MpmMaterial::snow(),
        MpmMaterial::liquid(),
    ] {
        for compute in [Compute::Cpu, Compute::Gpu] {
            let mut s = setup(
                material,
                crate::mpm_pb_tests::fine_column(),
                compute,
                SECOND,
            );
            let d = &mut s.mpms[0];
            d.spacing = 0.025;
            d.cell_size = 0.05;
            d.domain_min = [-1.0, -0.15, -1.0];
            d.domain_max = [1.0, 1.5, 1.0];
            let t = std::time::Instant::now();
            let sim = run(s, SECOND);
            let ms = t.elapsed().as_secs_f64() * 1000.0 / (SECOND - 1) as f64;
            let end = points(&sim, SECOND);
            eprintln!(
                "{material:?} {compute:?}: {ms:.1} ms a frame, top {:.3}, mean {:.3}",
                top(&end),
                mean_height(&end)
            );
        }
    }
}

/// A 1 m cube driven at 1.2 m/s through a 1 m block of `material` (points
/// `spacing` apart) and out through the domain's wall 1 m beyond it.
fn cube_through(material: MpmMaterial, spacing: f32, solver: MpmSolver, on: Compute) -> SimSetup {
    const FRAMES: i32 = 72;
    let side = (1.0 / spacing).round() as usize;
    let points = (0..side.pow(3))
        .map(|i| {
            let at = [i % side, i / side % side, i / (side * side)];
            let lo = [-0.5, 0.0, -0.5];
            std::array::from_fn(|a| lo[a] + (at[a] as f32 + 0.5) * spacing)
        })
        .collect();
    let mut d = slab(material, points);
    d.spacing = spacing;
    d.cell_size = 2.0 * spacing;
    d.domain_min = [-1.5, -0.4, -1.5];
    d.domain_max = [1.5, 2.0, 1.5];
    d.solver = solver;
    let mut s = scene(d, FRAMES);
    s.settings.compute = on;
    let at = |f: i32| [-1.6 + 1.2 * (f - 1) as f32 / SECOND as f32, 0.5, 0.0];
    s.bodies
        .push(crate::test_scenes::body(2, BodyKind::Kinematic, at(1)));
    s.colliders.push(crate::test_scenes::collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.5; 3],
        },
    ));
    s.kinematic_tracks.push(KinematicTrack {
        body: BodyId(2),
        first_frame: 1,
        poses: (1..=FRAMES).map(|f| Pose::at(at(f))).collect(),
    });
    s
}

/// The fastest point and the highest one while the cube squeezes the
/// material against the wall (frames 40 to 72).
fn worst_squeeze(sim: &Simulation) -> (f32, f32) {
    (40..=72).fold((0.0, 0.0), |(fast, high): (f32, f32), f| {
        let p = points(sim, f);
        assert_finite(&p);
        let speed = |v: &Vec3| v.iter().map(|x| x * x).sum::<f32>().sqrt();
        let frame = p.velocities.iter().map(speed).fold(0.0, f32::max);
        (fast.max(frame), high.max(top(&p)))
    })
}

#[test]
fn sand_squeezed_against_the_domain_wall_does_not_explode() {
    let card = on_gpu().then_some(Compute::Gpu);
    for on in std::iter::once(Compute::Cpu).chain(card) {
        let setup = cube_through(MpmMaterial::sand(), 0.05, MpmSolver::POSITION_BASED, on);
        let (fast, high) = worst_squeeze(&run(setup, 72));
        eprintln!("squeezed on {on:?}: fastest {fast} m/s, highest {high} m");
        assert!(fast < 4.0, "no grain shoots away ({fast} m/s on {on:?})");
        assert!(high < 1.2, "nor over the cube ({high} m on {on:?})");
    }
}

/// The squeeze for every material at two sizes. Opt-in:
/// `cargo test --release -p operandi-physics --features gpu squeeze_probe -- --ignored --nocapture`
#[test]
#[ignore]
fn squeeze_probe() {
    for material in [
        MpmMaterial::sand(),
        MpmMaterial::soil(),
        MpmMaterial::snow(),
        MpmMaterial::liquid(),
    ] {
        for spacing in [0.05, 0.03] {
            for (solver, on) in [
                (MpmSolver::Mls, Compute::Cpu),
                (MpmSolver::POSITION_BASED, Compute::Cpu),
                (MpmSolver::POSITION_BASED, Compute::Gpu),
            ] {
                let sim = run(cube_through(material, spacing, solver, on), 72);
                let (fast, high) = worst_squeeze(&sim);
                eprintln!(
                    "{material:?} {spacing} {solver:?} {on:?}: {fast:.1} m/s, {high:.2} m high"
                );
            }
        }
    }
}
