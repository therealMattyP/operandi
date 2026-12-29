//! Smoke advection on the graphics card (`smoke_gpu.rs`) against the CPU
//! path: the plume ends up in the same place, the same input gives the
//! same bits twice, and the cache says which path made it.
//!
//! Without a graphics card that can compute, each test says so and passes.

use std::sync::atomic::AtomicBool;

use crate::solver::ComputePath;
use crate::test_scenes::*;
use crate::*;

const SMOKE: u64 = 900;

/// Hot smoke and fire rising in a 1 m box of 20 voxels a side.
fn scene(compute: Compute) -> SimSetup {
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.12 },
        Pose::at([0.0, 0.2, 0.0]),
    );
    source.fuel = 3.0;
    let mut desc = SmokeDesc::new(SmokeId(SMOKE), [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5], 0.05);
    desc.sources.push(source);
    desc.fire = Some(FireSettings::default());
    let mut settings = settings(12);
    settings.compute = compute;
    SimSetup {
        settings,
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
        smokes: vec![desc],
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

fn run(compute: Compute) -> Simulation {
    let mut sim = Simulation::new(scene(compute)).unwrap();
    sim.advance_to(12, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn frame(sim: &Simulation) -> SmokeFrame {
    sim.frame(12).unwrap().state.smokes[0].clone()
}

/// Where the smoke is, weighted by density, and how much there is.
fn centre_and_total(f: &SmokeFrame) -> ([f32; 3], f32) {
    let n = f.active_dims();
    let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
    for (c, &d) in f.density.iter().enumerate() {
        let ijk = [
            c % n[0] as usize,
            (c / n[0] as usize) % n[1] as usize,
            c / (n[0] * n[1]) as usize,
        ];
        for a in 0..3 {
            sum[a] += d * (ijk[a] as f32 + f.active_min[a] as f32);
        }
        total += d;
    }
    (sum.map(|s| s / total.max(1.0e-9)), total)
}

fn on_gpu() -> bool {
    if crate::test_scenes::gpu_tests_off() {
        return false;
    }
    let gpu = crate::smoke_gpu::smoke_gpu().is_some();
    if !gpu {
        println!("no graphics card that can compute here; smoke stays on the CPU");
    }
    gpu
}

#[test]
fn smoke_on_the_card_matches_the_cpu() {
    if !on_gpu() {
        return;
    }
    let cpu = frame(&run(Compute::Cpu));
    let gpu_sim = run(Compute::Gpu);
    assert!(matches!(gpu_sim.compute_path(), ComputePath::Gpu { .. }));
    let gpu = frame(&gpu_sim);
    let (cc, ct) = centre_and_total(&cpu);
    let (gc, gt) = centre_and_total(&gpu);
    // Rounding differs (fused multiply-adds), and a plume amplifies it a
    // little; it must stay the same plume.
    assert!((ct - gt).abs() <= 0.02 * ct, "{ct} {gt}");
    for a in 0..3 {
        assert!((cc[a] - gc[a]).abs() <= 0.25, "{cc:?} {gc:?}");
    }
}

/// Run with `cargo test --locked --workspace an_open_fire_keeps_a_finite_plume_through_late_frames -- --ignored`.
#[test]
#[ignore = "120-frame CPU and graphics-card stability probe"]
fn an_open_fire_keeps_a_finite_plume_through_late_frames() {
    const LAST: i32 = 120;
    let mut modes = vec![Compute::Cpu];
    if on_gpu() {
        modes.push(Compute::Gpu);
    }
    for compute in modes {
        let mut setup = scene(compute);
        setup.settings.frame_end = LAST;
        setup.smokes[0].output_velocity = true;
        let mut sim = Simulation::new(setup).unwrap();
        sim.advance_to(LAST, &AtomicBool::new(false), |_| {})
            .unwrap();
        if compute == Compute::Gpu {
            assert!(matches!(sim.compute_path(), ComputePath::Gpu { .. }));
        }
        let mut previous = 0.0;
        for frame in 2..=LAST {
            let view = sim.frame(frame).unwrap();
            let smoke = &view.state.smokes[0];
            assert!(
                smoke
                    .density
                    .iter()
                    .chain(&smoke.temperature)
                    .chain(&smoke.flame)
                    .chain(smoke.velocity.iter().flatten())
                    .all(|v| v.is_finite()),
                "{compute:?}, frame {frame}: non-finite smoke"
            );
            let (_, mass) = centre_and_total(smoke);
            assert!(
                mass > 0.0 && mass >= previous * 0.5,
                "{compute:?}, frame {frame}: smoke fell from {previous} to {mass}"
            );
            previous = mass;
        }
    }
}

#[test]
fn smoke_on_the_card_is_the_same_twice() {
    if !on_gpu() {
        return;
    }
    let a = frame(&run(Compute::Gpu));
    let b = frame(&run(Compute::Gpu));
    assert_eq!(a, b);
}

#[test]
fn the_pressure_solve_on_the_card_matches_the_cpu() {
    use crate::smoke_advect::Dims;
    use crate::smoke_pressure::{Boundary, outflow, project};
    if crate::test_scenes::gpu_tests_off() {
        return;
    }
    let Some(gpu) = crate::smoke_gpu::smoke_gpu() else {
        println!("no graphics card that can compute here");
        return;
    };
    let n = 20usize;
    let d = Dims {
        n: [n; 3],
        dx: 0.05,
        origin: [0.0; 3],
    };
    let faces = |a: usize| d.face_size(a).iter().product::<usize>();
    let wave = |a: usize| -> Vec<f32> {
        (0..faces(a))
            .map(|f| ((f * (7 + a) % 23) as f32 / 23.0 - 0.5) * 2.0)
            .collect()
    };
    let solid: Vec<bool> = (0..d.cells())
        .map(|c| d.ijk(c).iter().all(|&i| (8..12).contains(&i)))
        .collect();
    let still = vec![[0.0f32; 3]; d.cells()];
    let boundary = Boundary {
        solid: &solid,
        solid_velocity: &still,
        closed: [false, false, true, false, false, false],
        liquid: None,
    };
    let mut on_cpu = [wave(0), wave(1), wave(2)];
    let mut on_card = on_cpu.clone();
    let [u, v, w] = &mut on_cpu;
    let cpu_taken = project(&d, [u, v, w], &boundary, 200, 1.0e-4, None);
    let [u, v, w] = &mut on_card;
    let card_taken = project(&d, [u, v, w], &boundary, 200, 1.0e-4, Some(&gpu));
    assert!(
        card_taken > 0 && card_taken <= cpu_taken + 3,
        "{cpu_taken} {card_taken}"
    );
    let fastest = on_card
        .iter()
        .flat_map(|f| f.iter())
        .fold(0.0f32, |m, x| m.max(x.abs()));
    let flow = outflow(&d, [&on_card[0], &on_card[1], &on_card[2]], &solid);
    let worst = flow.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(worst < 1.0e-3 * fastest, "{worst} against {fastest}");
    for (a, b) in on_cpu.iter().flatten().zip(on_card.iter().flatten()) {
        assert!((a - b).abs() <= 1.0e-2 * fastest, "{a} {b}");
    }
}

#[test]
fn the_card_solves_a_poisson_system_itself() {
    if crate::test_scenes::gpu_tests_off() {
        return;
    }
    let Some(gpu) = crate::smoke_gpu::smoke_gpu() else {
        println!("no graphics card that can compute here");
        return;
    };
    // A 16³ box with zero pressure beyond the floor.
    let n = 16usize;
    let cells = n * n * n;
    let rows: Vec<[f32; 4]> = (0..cells)
        .map(|c| {
            let ijk = [c % n, (c / n) % n, c / (n * n)];
            let link = |a: usize| if ijk[a] + 1 < n { 1.0 } else { 0.0 };
            let diag = (0..3)
                .map(|a| f32::from(ijk[a] > 0) + f32::from(ijk[a] + 1 < n))
                .sum::<f32>()
                + f32::from(ijk[1] == 0);
            [diag, link(0), link(1), link(2)]
        })
        .collect();
    let mg = crate::smoke_multigrid::Multigrid::new([n; 3], rows.clone());
    let b: Vec<f64> = (0..cells)
        .map(|c| ((c * 37 % 101) as f64 / 101.0) - 0.5)
        .collect();
    let (p, taken) = gpu
        .solve_pressure(&mg, &b, 100, 1.0e-4)
        .expect("the card solves");
    assert!(taken > 0 && taken < 40, "{taken} iterations");
    // A p = b, to the tolerance.
    let start = b.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let mut worst = 0.0f64;
    for c in 0..cells {
        let ijk = [c % n, (c / n) % n, c / (n * n)];
        let s = [1, n, n * n];
        let mut ap = f64::from(rows[c][0]) * p[c];
        for a in 0..3 {
            if ijk[a] > 0 {
                ap -= f64::from(rows[c - s[a]][a + 1]) * p[c - s[a]];
            }
            if ijk[a] + 1 < n {
                ap -= f64::from(rows[c][a + 1]) * p[c + s[a]];
            }
        }
        worst = worst.max((ap - b[c]).abs());
    }
    assert!(worst <= 1.0e-3 * start, "{worst} against {start}");
}

/// Per-frame cost on the card against the CPU, on the small fire in a
/// 2 × 3 × 2 m domain at 64 voxels a metre. Opt-in, on a real card:
/// `cargo test --release -p operandi-physics --features gpu smoke_gpu_speed_probe -- --ignored --nocapture`
#[test]
#[ignore = "opt-in timing probe on the real graphics card"]
fn smoke_gpu_speed_probe() {
    if !on_gpu() {
        return;
    }
    let frames = 24;
    for compute in [Compute::Cpu, Compute::Gpu] {
        let mut setup = scene(compute);
        let desc = &mut setup.smokes[0];
        desc.domain_min = [-1.0, 0.0, -1.0];
        desc.domain_max = [1.0, 3.0, 1.0];
        desc.voxel_size = 1.0 / 64.0;
        setup.settings = {
            let mut s = settings(frames);
            s.compute = compute;
            s
        };
        let mut sim = Simulation::new(setup).unwrap();
        let t = std::time::Instant::now();
        sim.advance_to(frames, &AtomicBool::new(false), |_| {})
            .unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames - 1);
        let f = sim.frame(frames).unwrap().state.smokes[0].clone();
        println!(
            "{compute:?}: {ms:.1} ms a frame; smoke {:?}, path {:?}",
            f.active_dims(),
            sim.compute_path()
        );
    }
}
