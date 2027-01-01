//! The FLIP liquid on the graphics card (`flip_gpu.rs`,
//! `flip_gpu_pressure.rs`) against the CPU path: each transfer gives the
//! CPU's grid and particles within rounding, a whole run ends up in the
//! same place with the same amount of liquid and keeps out of the bodies,
//! the same input gives the same bits twice, and the cache says which
//! path made it.
//!
//! Without a graphics card that can compute, each test says so and passes.

use crate::flip_apic::to_grid_affine;
use crate::flip_gpu::{Advance, flip_gpu};
use crate::flip_grid::{Transfer, to_grid};
use crate::flip_tests::{BLOCK, busy, dam, liquid, run, scene};
use crate::solver::ComputePath;
use crate::test_scenes::*;
use crate::*;

/// Frames the scene runs.
const FRAMES: i32 = 12;

fn on_gpu() -> bool {
    if gpu_tests_off() {
        return false;
    }
    if crate::particle_gpu::gpu().is_none() {
        println!("no graphics card that can compute; nothing to compare");
        return false;
    }
    // A card that computes must take the liquid's kernels too; a refused
    // one would quietly leave every test here comparing the CPU with
    // itself.
    assert!(
        flip_gpu().is_some(),
        "the card refused the liquid's kernels"
    );
    true
}

fn on(mut setup: SimSetup, compute: Compute) -> SimSetup {
    setup.settings.compute = compute;
    setup
}

/// A dam break's liquid a few frames in, moving and with gradients.
fn moving_liquid(transfer: FlipTransfer) -> (crate::smoke_advect::Dims, FlipFrame) {
    let mut desc = dam();
    desc.transfer = transfer;
    let sim = run(scene(desc.clone(), 4), 4);
    (desc.lattice().unwrap(), liquid(&sim, 4))
}

/// The largest difference between two grids' known faces, against the
/// fastest of them; and how many faces one knows and the other doesn't.
fn grid_gap(a: &Transfer, b: &Transfer) -> (f32, f32, usize) {
    let (mut gap, mut fastest, mut unlike) = (0.0f32, 0.0f32, 0);
    for axis in 0..3 {
        for f in 0..a.vel[axis].len() {
            if a.known[axis][f] != b.known[axis][f] {
                unlike += 1;
            } else if a.known[axis][f] {
                gap = gap.max((a.vel[axis][f] - b.vel[axis][f]).abs());
                fastest = fastest.max(a.vel[axis][f].abs());
            }
        }
    }
    (gap, fastest, unlike)
}

#[test]
fn particle_to_grid_on_the_card_matches_the_cpu() {
    if !on_gpu() {
        return;
    }
    let card = flip_gpu().unwrap();
    for transfer in [FlipTransfer::Flip, FlipTransfer::Apic] {
        let (d, f) = moving_liquid(transfer);
        let apic = transfer == FlipTransfer::Apic;
        let cpu = if apic {
            to_grid_affine(&d, &f.positions, &f.velocities, &f.affine)
        } else {
            to_grid(&d, &f.positions, &f.velocities)
        };
        let gpu = card.to_grid(&d, &f, apic).unwrap();
        let (gap, fastest, unlike) = grid_gap(&cpu, &gpu);
        assert!(fastest > 0.3, "{transfer:?}: the liquid should move");
        assert_eq!(unlike, 0, "{transfer:?}: the same faces reached");
        assert!(gap < 1.0e-4 * fastest, "{transfer:?}: {gap} of {fastest}");
    }
}

#[test]
fn grid_to_particle_on_the_card_matches_the_cpu() {
    if !on_gpu() {
        return;
    }
    let card = flip_gpu().unwrap();
    for transfer in [FlipTransfer::Flip, FlipTransfer::Apic] {
        let (d, f) = moving_liquid(transfer);
        let apic = transfer == FlipTransfer::Apic;
        let grid = to_grid(&d, &f.positions, &f.velocities).vel;
        // A second field for FLIP's change: the grid pulled down a little.
        let mut before = grid.clone();
        before[1].iter_mut().for_each(|v| *v += 0.2);
        let h = 1.0 / 48.0;
        let advance = Advance {
            ratio: 0.95,
            apic,
            h,
            // Short hops, so some particles take several.
            cfl: 0.2,
        };
        let moved = card.advance(&d, (&grid, &before), &f, advance).unwrap();
        let mut desc = dam();
        desc.transfer = transfer;
        desc.cfl = 0.2;
        // No walls: the card's moves come before them.
        desc.closed_walls = [false; 6];
        let cpu = crate::flip_world::move_alone(&desc, &f, (&grid, &before), h);
        let (mut gap, mut fastest) = (0.0f32, 0.0f32);
        for (m, (p, v, a, _)) in moved.iter().zip(&cpu) {
            for k in 0..3 {
                gap = gap.max((m.position[k] - p[k]).abs() / d.dx);
                gap = gap.max((m.velocity[k] - v[k]).abs());
                fastest = fastest.max(v[k].abs());
                assert!(m.lo[k] <= m.position[k] && m.position[k] <= m.hi[k]);
            }
            if apic {
                for (gpu, cpu) in m.affine.iter().zip(a) {
                    gap = gap.max((gpu - cpu).abs() * d.dx);
                }
            }
        }
        assert!(fastest > 0.3, "{transfer:?}: the liquid should move");
        assert!(gap < 1.0e-4, "{transfer:?}: {gap}");
    }
}

#[test]
fn the_level_set_on_the_card_matches_the_cpu() {
    if !on_gpu() {
        return;
    }
    let card = flip_gpu().unwrap();
    let (d, f) = moving_liquid(FlipTransfer::Flip);
    let mut occupied = vec![false; d.cells()];
    for p in &f.positions {
        occupied[crate::flip_grid::cell_of(&d, *p)] = true;
    }
    // Some voxels stand in as filled under a narrow band.
    let filled: Vec<bool> = (0..d.cells()).map(|c| occupied[c] && c % 7 == 0).collect();
    for (closed, deep) in [([true; 6], None), ([false; 6], Some(filled.as_slice()))] {
        let points = (f.positions.as_slice(), deep);
        let cpu = crate::flip_level::liquid_level_on(&d, points, &occupied, closed, None);
        let (step, _) = card.begin(&d, &f, false).unwrap();
        let gpu = crate::flip_level::liquid_level_on(&d, points, &occupied, closed, Some(&step));
        assert_eq!(cpu.liquid, gpu.liquid, "the same liquid voxels");
        let gap = (cpu.phi.iter().zip(&gpu.phi)).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(gap < 1.0e-4 * d.dx, "{gap}");
        assert!(
            cpu.phi.iter().any(|&p| p.abs() < d.dx),
            "a surface to compare"
        );
    }
}

/// Where the liquid is (mean position) and the fastest particle.
fn centre_and_fastest(f: &FlipFrame) -> ([f32; 3], f32) {
    let n = f.len().max(1) as f32;
    let mut sum = [0.0f32; 3];
    for p in &f.positions {
        for a in 0..3 {
            sum[a] += p[a];
        }
    }
    (sum.map(|s| s / n), crate::flip_tests::fastest(f))
}

#[test]
fn a_run_on_the_card_matches_the_cpu() {
    if !on_gpu() {
        return;
    }
    // A dam break against a block, an emitter and a wind.
    let cpu = run(on(busy(), Compute::Cpu), FRAMES);
    let gpu = run(on(busy(), Compute::Gpu), FRAMES);
    let (c, g) = (liquid(&cpu, FRAMES), liquid(&gpu, FRAMES));
    // The emitter adds the same liquid; a particle or two may leave
    // differently.
    let lost = c.len().abs_diff(g.len());
    assert!(lost * 100 <= c.len(), "{} against {}", g.len(), c.len());
    let ((cc, cf), (gc, gf)) = (centre_and_fastest(&c), centre_and_fastest(&g));
    for a in 0..3 {
        // The splash is chaotic; its middle stays within a voxel or two.
        assert!(
            (cc[a] - gc[a]).abs() < 2.0 * crate::flip_tests::DX,
            "{cc:?} {gc:?}"
        );
    }
    assert!((cf - gf).abs() < 0.25 * cf, "fastest {gf} against {cf}");
    assert!(matches!(gpu.compute_path(), ComputePath::Gpu { .. }));
    assert_eq!(cpu.compute_path(), ComputePath::Cpu);
}

#[test]
fn a_liquid_of_two_densities_on_the_card_matches_the_cpu() {
    if !on_gpu() {
        return;
    }
    // Light liquid under heavy (flip_density.rs): the card solves its
    // pressure too, and the light part rises as on the CPU.
    let setup = crate::flip_density_value_tests::layers_for(400.0, 1000.0, FRAMES);
    let cpu = run(on(setup.clone(), Compute::Cpu), FRAMES);
    let gpu = run(on(setup, Compute::Gpu), FRAMES);
    let light_height = |sim: &Simulation| {
        let l = liquid(sim, FRAMES);
        let rho = l.values.get(crate::values::DENSITY).expect("densities");
        let ys: Vec<f32> = (l.positions.iter().zip(rho))
            .filter(|(_, r)| **r < 700.0)
            .map(|(p, _)| p[1])
            .collect();
        ys.iter().sum::<f32>() / ys.len().max(1) as f32
    };
    let (c, g) = (light_height(&cpu), light_height(&gpu));
    assert!(
        (c - g).abs() < 2.0 * crate::flip_tests::DX,
        "{c} against {g}"
    );
    assert!(matches!(gpu.compute_path(), ComputePath::Gpu { .. }));
}

#[test]
fn a_run_on_the_card_is_the_same_twice() {
    if !on_gpu() {
        return;
    }
    let a = run(on(busy(), Compute::Gpu), FRAMES);
    let b = run(on(busy(), Compute::Gpu), FRAMES);
    let frames = 1..=FRAMES;
    assert_eq!(
        crate::flip_tests::bytes(&a, frames.clone()),
        crate::flip_tests::bytes(&b, frames)
    );
}

#[test]
fn liquid_on_the_card_keeps_out_of_a_body() {
    if !on_gpu() {
        return;
    }
    let sim = run(on(busy(), Compute::Gpu), FRAMES);
    let setup = busy();
    let block = setup.bodies.iter().find(|b| b.id == BodyId(BLOCK)).unwrap();
    let at = block.start_pose.position;
    // The block's half size, less the push-out margin.
    let half = [0.05, 0.05, 0.2].map(|h| h - 0.001);
    for frame in 1..=FRAMES {
        let inside = (liquid(&sim, frame).positions.iter())
            .filter(|p| (0..3).all(|a| (p[a] - at[a]).abs() < half[a]))
            .count();
        assert_eq!(inside, 0, "frame {frame}");
    }
}

#[test]
fn a_floating_body_still_runs_with_the_card() {
    if !on_gpu() {
        return;
    }
    // A pushed body adds its own term to the pressure, so the CPU solves
    // that; the transfers stay on the card.
    let mut setup = busy();
    setup.flips[0].push_bodies = true;
    setup.bodies.retain(|b| b.id != BodyId(BLOCK));
    setup.colliders.retain(|c| c.body != BodyId(BLOCK));
    let mut cube = body(BLOCK, BodyKind::Dynamic, [0.6, 0.3, 0.125]);
    cube.mass = MassSpec::Density(500.0);
    setup.bodies.push(cube);
    setup.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::Box {
            half_extents: [0.05; 3],
        },
    ));
    let cpu = run(on(setup.clone(), Compute::Cpu), FRAMES);
    let gpu = run(on(setup, Compute::Gpu), FRAMES);
    let height = |sim: &Simulation| {
        let state = &sim.frame(FRAMES).unwrap().state;
        let b = state.bodies.iter().find(|b| b.id == BodyId(BLOCK)).unwrap();
        b.pose.position[1]
    };
    let (c, g) = (height(&cpu), height(&gpu));
    assert!(g.is_finite() && (c - g).abs() < 0.05, "{g} against {c}");
}

/// Seconds a frame on the card against the CPU: a dam break in a closed
/// 2 × 1 × 0.5 m tank, FLIP and APIC. Voxels of 2 cm by default
/// (`OPERANDI_FLIP_PROBE_DX` in metres changes it), 24 frames
/// (`OPERANDI_FLIP_PROBE_FRAMES`). Opt-in, on a real card:
/// `cargo test --release -p operandi-physics --features gpu flip_gpu_speed_probe -- --ignored --nocapture`
#[test]
#[ignore = "opt-in timing probe on the real graphics card"]
fn flip_gpu_speed_probe() {
    if !on_gpu() {
        return;
    }
    let number = |name: &str, default: f32| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let dx = number("OPERANDI_FLIP_PROBE_DX", 0.02);
    let frames = number("OPERANDI_FLIP_PROBE_FRAMES", 24.0) as i32;
    for transfer in [FlipTransfer::Flip, FlipTransfer::Apic] {
        let mut seconds = Vec::new();
        for compute in [Compute::Cpu, Compute::Gpu] {
            let mut desc = FlipDesc::new(FlipId(700), [0.0; 3], [2.0, 1.0, 0.5], dx);
            desc.fills
                .push(crate::flip_tests::block_fill([0.0; 3], [0.5, 0.75, 0.5]));
            desc.transfer = transfer;
            let setup = on(scene(desc, frames), compute);
            let t = std::time::Instant::now();
            let sim = run(setup, frames);
            let s = t.elapsed().as_secs_f64() / f64::from(frames - 1);
            let f = liquid(&sim, frames);
            println!(
                "{transfer:?} {compute:?}: {:.3} s a frame, {} particles, centre {:?}, path {:?}",
                s,
                f.len(),
                centre_and_fastest(&f).0,
                sim.compute_path()
            );
            seconds.push(s);
        }
        println!(
            "{transfer:?}: the card takes {:.2} of the CPU's time",
            seconds[1] / seconds[0]
        );
    }
}
