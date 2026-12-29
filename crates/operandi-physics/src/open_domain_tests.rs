//! Liquid and material bodies whose domain has open sides: they go on
//! past it, and the solver's grid follows them.

use crate::flip_tests::{block_fill, liquid};
use crate::test_scenes::*;
use crate::*;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &std::sync::atomic::AtomicBool::new(false), |_| {})
        .unwrap();
    sim
}

/// A ground plate with its top at y = -2.03, and nothing else.
fn low_ground(frames: i32) -> SimSetup {
    let (mut plate, shape) = ground();
    // Between two grid planes: on one, rounding decides the first contact.
    plate.start_pose = Pose::at([0.0, -2.53, 0.0]);
    let mut s = falling_cubes(0, frames);
    (s.bodies, s.colliders) = (vec![plate], vec![shape]);
    s
}

fn empty(frames: i32) -> SimSetup {
    let mut s = falling_cubes(0, frames);
    s.bodies.clear();
    s.colliders.clear();
    s
}

/// A 0.4 m cube of water in a domain hardly bigger, in the air.
fn water(grow: bool) -> FlipDesc {
    let mut d = FlipDesc::new(FlipId(950), [-0.3; 3], [0.3; 3], 0.05);
    d.fills.push(block_fill([-0.2; 3], [0.2; 3]));
    d.grow = grow;
    d.closed_walls = [!grow; 6];
    d
}

fn cube_points(at: Vec3, side: usize) -> Vec<Vec3> {
    let mut out = Vec::new();
    for n in 0..side.pow(3) {
        let c = [n % side, n / side % side, n / (side * side)];
        out.push([0, 1, 2].map(|a| at[a] + (c[a] as f32 + 0.5) * 0.05));
    }
    out
}

/// A cube of `points` in a box reaching 0.4 m past the first cube.
fn material(points: Vec<Vec3>, open: bool, solver: MpmSolver) -> MpmDesc {
    let source = MpmSource::Points { points };
    let mut d = MpmDesc::new(
        MpmId(400),
        MpmMaterial::sand(),
        source,
        0.05,
        [-0.6; 3],
        [0.6; 3],
    );
    d.solver = solver;
    d.open_sides = [open; 6];
    d
}

fn lowest(points: &[Vec3]) -> f32 {
    points.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min)
}

fn mean_height(points: &[Vec3]) -> f32 {
    points.iter().map(|p| p[1]).sum::<f32>() / points.len() as f32
}

#[test]
fn growing_liquid_falls_out_of_its_domain_onto_the_ground() {
    let mut s = low_ground(30);
    s.flips.push(water(true));
    let sim = run(s, 30);
    let (start, end) = (liquid(&sim, 1), liquid(&sim, 30));
    assert_eq!(start.len(), end.len(), "none is lost");
    let low = lowest(&end.positions);
    assert!((-2.1..-1.9).contains(&low), "it lies on the ground: {low}");
    // The same domain with walls holds it.
    let mut s = low_ground(30);
    s.flips.push(water(false));
    assert!(lowest(&liquid(&run(s, 30), 30).positions) >= -0.3 - 1.0e-3);
}

#[test]
fn growing_liquid_is_followed_however_far_it_flies() {
    let mut d = water(true);
    d.gravity_scale = 0.0;
    d.fills[0].velocity = [30.0, 0.0, 0.0];
    let mut s = empty(24);
    s.flips.push(d);
    let sim = run(s, 24);
    let (start, end) = (liquid(&sim, 1), liquid(&sim, 24));
    assert_eq!(start.len(), end.len());
    let far = end.positions.iter().map(|p| p[0]).sum::<f32>() / end.len() as f32;
    assert!(far > 25.0, "it flew on: {far}");
}

#[test]
fn open_material_falls_out_of_its_domain_onto_the_ground() {
    for solver in [MpmSolver::Mls, MpmSolver::POSITION_BASED] {
        let points = cube_points([-0.2; 3], 8);
        let fall = |open: bool| {
            let mut s = low_ground(30);
            s.mpms.push(material(points.clone(), open, solver));
            let sim = run(s, 30);
            sim.frame(30).unwrap().state.mpms[0].clone()
        };
        let low = lowest(&fall(true).positions);
        assert!((-2.15..-1.9).contains(&low), "{solver:?}: {low}");
        assert!(lowest(&fall(false).positions) > -0.6, "{solver:?}");
    }
}

#[test]
fn an_open_domain_changes_nothing_while_the_material_is_inside() {
    let points = cube_points([-0.2; 3], 8);
    let fall = |open: bool| {
        let mut s = empty(3);
        s.mpms.push(material(points.clone(), open, MpmSolver::Mls));
        let sim = run(s, 3);
        sim.frame(3).unwrap().state.mpms[0].clone()
    };
    // Sums run in another order, so the last bits may differ.
    let (a, b) = (fall(true), fall(false));
    for (p, q) in a.positions.iter().zip(&b.positions) {
        assert!((0..3).all(|a| (p[a] - q[a]).abs() < 1.0e-5), "{p:?} {q:?}");
    }
}

#[test]
fn pieces_of_material_far_apart_fall_like_one_alone() {
    let near = cube_points([-0.2; 3], 8);
    // Far past the solver's node limit for a box around both.
    let far = cube_points([40.0, 60.0, -50.0], 8);
    let fall = |points: Vec<Vec3>| {
        let mut d = material(points, true, MpmSolver::Mls);
        d.collide = false;
        let mut s = empty(12);
        s.mpms.push(d);
        let sim = run(s, 12);
        sim.frame(12).unwrap().state.mpms[0].positions.clone()
    };
    let n = near.len();
    let both = fall(near.iter().chain(&far).copied().collect());
    let alone = fall(near.clone());
    let d = mean_height(&both[..n]) - mean_height(&alone);
    assert!(d.abs() < 1.0e-3, "{d}");
    let fell = |from: &[Vec3], to: &[Vec3]| mean_height(to) - mean_height(from);
    let (a, b) = (fell(&near, &both[..n]), fell(&far, &both[n..]));
    assert!((a - b).abs() < 2.0e-2, "{a} against {b}");
}

/// On the card the grid is a box around the points, moved every frame.
#[cfg(feature = "gpu")]
#[test]
fn open_material_falls_the_same_on_the_card() {
    if crate::test_scenes::gpu_tests_off() {
        return;
    }
    let fall = |compute: Compute| {
        let points = cube_points([-0.2; 3], 8);
        let mut s = low_ground(30);
        s.settings.compute = compute;
        s.mpms
            .push(material(points, true, MpmSolver::POSITION_BASED));
        let sim = run(s, 30);
        let path = sim.compute_path();
        (sim.frame(30).unwrap().state.mpms[0].clone(), path)
    };
    let (card, path) = fall(Compute::Gpu);
    if path == crate::solver::ComputePath::Cpu {
        eprintln!("no graphics card here");
        return;
    }
    let (cpu, _) = fall(Compute::Cpu);
    let low = lowest(&card.positions);
    assert!((-2.15..-1.9).contains(&low), "{low}");
    let d = mean_height(&card.positions) - mean_height(&cpu.positions);
    assert!(d.abs() < 0.05, "{d}");
}

/// What growing costs where nothing leaves the domain: smoke, liquid and
/// sand that stay inside, each three times by turns, the fastest of each.
/// Opt-in:
/// `cargo test --release -p operandi-physics growing_cost_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn growing_cost_probe() {
    const FRAMES: i32 = 36;
    let smoke = |grow: bool| {
        let mut d = SmokeDesc::new(SmokeId(1), [-1.0, 0.0, -1.0], [1.0, 3.0, 1.0], 1.0 / 48.0);
        d.sources
            .push(crate::smoke_island_tests::fire([0.0, 0.3, 0.0]));
        d.grow = grow;
        let mut s = empty(FRAMES);
        s.smokes.push(d);
        s
    };
    let on_ground = || {
        let mut s = low_ground(FRAMES);
        s.bodies[0].start_pose = Pose::at([0.0, -0.51, 0.0]);
        s
    };
    let liquid = |grow: bool| {
        let mut d = FlipDesc::new(FlipId(2), [-4.0, -0.2, -4.0], [4.0, 1.0, 4.0], 0.04);
        d.fills.push(block_fill([-0.3, 0.0, -0.3], [0.3, 0.6, 0.3]));
        d.grow = grow;
        d.closed_walls = [!grow; 6];
        let mut s = on_ground();
        s.flips.push(d);
        s
    };
    let sand = |grow: bool| {
        let mut d = material(
            cube_points([-0.4, 0.0, -0.4], 16),
            grow,
            MpmSolver::POSITION_BASED,
        );
        (d.domain_min, d.domain_max) = ([-1.5, -0.3, -1.5], [1.5, 1.2, 1.5]);
        let mut s = on_ground();
        s.mpms.push(d);
        s
    };
    let cases: [(&str, &dyn Fn(bool) -> SimSetup); 3] =
        [("smoke", &smoke), ("liquid", &liquid), ("sand", &sand)];
    for (name, setup) in cases {
        let mut best = [f64::INFINITY; 2];
        for _ in 0..3 {
            for grow in [false, true] {
                let t = std::time::Instant::now();
                run(setup(grow), FRAMES);
                let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES - 1);
                let best = &mut best[usize::from(grow)];
                *best = best.min(ms);
            }
        }
        println!(
            "{name}: held {:.1} ms a frame, growing {:.1} ms",
            best[0], best[1]
        );
    }
}
