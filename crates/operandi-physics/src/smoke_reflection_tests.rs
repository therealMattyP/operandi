//! Advection-reflection for smoke: a swirl in a closed box keeps more of
//! its energy than with MacCormack alone, the velocity is still
//! divergence-free, a hot plume still rises, the default stays out of the
//! setup, and reflection runs are deterministic and resume exactly.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::shape_cache::ShapeCache;
use crate::smoke_pressure::outflow;
use crate::smoke_tests::{busy, bytes, centroid, domain, hot_source, run, scene, smoke};
use crate::smoke_window::Window;
use crate::smoke_world::{SmokeGrid, SmokeWorld};
use crate::*;

/// A closed 1 m box of still, weightless air, 20 voxels a side, nothing
/// in it, every step over the whole box.
fn swirl_box(advection: SmokeAdvection) -> SimSetup {
    let mut desc = SmokeDesc::new(SmokeId(900), [0.0; 3], [1.0; 3], 0.05);
    desc.closed_walls = [true; 6];
    desc.density_weight = 0.0;
    desc.heat_lift = 0.0;
    desc.vorticity = 0.0;
    desc.cfl = 0.0;
    desc.pressure_tolerance = 1.0e-6;
    desc.pressure_iterations = 1000;
    desc.advection = advection;
    scene(desc, 2).normalized()
}

/// A swirl about z from the stream function `0.3 sin(πx) sin(πy)`, taken
/// at the voxel corners so it is divergence-free on the grid and has no
/// flow through the walls.
fn swirl(grid: &mut SmokeGrid, n: [usize; 3], dx: f32) {
    let psi = |i: usize, j: usize| {
        let (x, y) = (i as f32 * dx, j as f32 * dx);
        0.3 * (std::f32::consts::PI * x).sin() * (std::f32::consts::PI * y).sin()
    };
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..=n[0] {
                grid.u[i + (n[0] + 1) * (j + n[1] * k)] = (psi(i, j + 1) - psi(i, j)) / dx;
            }
        }
        for j in 0..=n[1] {
            for i in 0..n[0] {
                grid.v[i + n[0] * (j + (n[1] + 1) * k)] = -(psi(i + 1, j) - psi(i, j)) / dx;
            }
        }
    }
}

fn energy(grid: &SmokeGrid) -> f64 {
    [&grid.u, &grid.v, &grid.w]
        .iter()
        .flat_map(|f| f.iter())
        .map(|&v| 0.5 * f64::from(v) * f64::from(v))
        .sum()
}

/// The swirl's world, its grid after `frames` frames, and the share of its
/// energy left.
fn spun(advection: SmokeAdvection, frames: i32) -> (SmokeWorld, SmokeGrid, f64) {
    let setup = swirl_box(advection);
    let world = SmokeWorld::new(&setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let d = world.runs[0].d;
    let mut grid = SmokeGrid::empty(Window::whole(&d));
    swirl(&mut grid, d.n, d.dx);
    let start = energy(&grid);
    let state = crate::smoke_tests::still_state(&setup);
    let mut grids = vec![vec![grid]];
    for frame in 2..=frames + 1 {
        world.step(
            &mut grids,
            &state,
            &state,
            frame,
            &crate::abort::Abort::never(),
        );
    }
    let grid = grids.remove(0).remove(0);
    let left = energy(&grid) / start;
    (world, grid, left)
}

#[test]
fn a_swirl_keeps_more_of_its_energy_with_reflection() {
    let (_, _, maccormack) = spun(SmokeAdvection::MacCormack, 24);
    let (_, _, reflection) = spun(SmokeAdvection::Reflection, 24);
    // After a second: about 0.85 left with MacCormack, 0.99 with reflection.
    assert!(
        reflection > 0.95,
        "reflection keeps the swirl: {reflection}"
    );
    assert!(
        reflection > maccormack + 0.1,
        "{reflection} vs {maccormack}"
    );
}

#[test]
fn the_reflected_velocity_is_divergence_free() {
    let (world, grid, _) = spun(SmokeAdvection::Reflection, 3);
    let d = world.runs[0].d;
    let solid = vec![false; d.cells()];
    let flow = outflow(&d, [&grid.u, &grid.v, &grid.w], &solid);
    let fastest = [&grid.u, &grid.v]
        .iter()
        .flat_map(|f| f.iter())
        .fold(0.0f32, |m, v| m.max(v.abs()));
    let worst = flow.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(fastest > 0.3, "the swirl still turns: {fastest}");
    assert!(worst < 1.0e-3 * fastest, "{worst} against {fastest}");
}

#[test]
fn hot_smoke_still_rises_with_reflection() {
    let mut desc = domain(hot_source());
    desc.advection = SmokeAdvection::Reflection;
    let sim = run(scene(desc, 12), 12);
    let early = centroid(&smoke(&sim, 3))[1];
    let late = centroid(&smoke(&sim, 12))[1];
    assert!(late > early + 0.05, "{early} -> {late}");
}

#[test]
fn the_default_stays_out_of_the_setup() {
    let json = serde_json::to_string(&domain(hot_source())).unwrap();
    assert!(!json.contains("advection"));
    let mut desc = domain(hot_source());
    desc.advection = SmokeAdvection::Reflection;
    let json = serde_json::to_string(&desc).unwrap();
    assert!(json.contains("\"advection\":\"reflection\""), "{json}");
}

fn busy_reflection() -> SimSetup {
    let mut setup = busy();
    setup.smokes[0].advection = SmokeAdvection::Reflection;
    setup
}

#[test]
fn reflection_reruns_and_resumes_are_bit_for_bit_the_same() {
    let straight = run(busy_reflection(), 10);
    assert_eq!(
        bytes(&straight, 1..=10),
        bytes(&run(busy_reflection(), 10), 1..=10)
    );
    let dir = scratch("smoke-reflection-resume");
    let path = dir.join("reflection.opsim");
    run(busy_reflection(), 5).save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, busy_reflection()).unwrap();
    loaded
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=10), bytes(&straight, 1..=10));
    let _ = std::fs::remove_dir_all(dir);
}
