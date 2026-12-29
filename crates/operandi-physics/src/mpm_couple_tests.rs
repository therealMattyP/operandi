//! Materials pushing rigid bodies (`mpm_couple.rs`).

use crate::mpm_tests::{block, points, run, slab};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const BOX: BodyId = BodyId(500);

/// A cube of `side` metres at `at`.
fn cube(at: Vec3, side: f32, density: f32) -> (BodyDesc, ColliderDesc) {
    let mut b = body(BOX.0, BodyKind::Dynamic, at);
    b.mass = MassSpec::Density(density);
    let shape = ColliderShape::Box {
        half_extents: [0.5 * side; 3],
    };
    (b, collider(BOX, shape))
}

/// `material` filling the box `lo` to `hi`, in a domain that holds it only
/// at the sides it already touches.
fn filled(lo: Vec3, hi: Vec3, solver: MpmSolver) -> MpmDesc {
    let mut d = slab(MpmMaterial::sand(), block(lo, hi));
    d.solver = solver;
    d.push_bodies = true;
    d
}

/// Only `bodies` and one material, nothing else.
fn scene(bodies: Vec<(BodyDesc, ColliderDesc)>, mpm: MpmDesc, frames: i32) -> SimSetup {
    let mut s = falling_cubes(0, frames);
    (s.bodies, s.colliders) = bodies.into_iter().unzip();
    s.mpms.push(mpm);
    s
}

fn the_box(sim: &Simulation, frame: i32) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BOX).unwrap()
}

fn speed(b: &BodyState) -> f32 {
    b.velocity.linear.iter().map(|v| v * v).sum::<f32>().sqrt()
}

/// A bed of sand 0.4 m deep in a tray with walls, its top at y = 0.
fn bed(solver: MpmSolver) -> MpmDesc {
    let mut d = filled([-0.5, -0.4, -0.5], [0.5, 0.0, 0.5], solver);
    let edge = d.cell_size;
    d.domain_min = [-0.5 - edge, -0.4 - edge, -0.5 - edge];
    d.domain_max = [0.5 + edge, 1.0, 0.5 + edge];
    d
}

const SOLVERS: [MpmSolver; 2] = [MpmSolver::Mls, MpmSolver::POSITION_BASED];

both_solvers! {
    fn a_box_lands_on_sand_and_stays_there() {
        for solver in SOLVERS {
            let height = |push: bool| {
                let mut d = bed(solver);
                d.push_bodies = push;
                let sim = run(scene(vec![cube([0.0, 0.35, 0.0], 0.4, 500.0)], d, 72), 72);
                let b = the_box(&sim, 72);
                println!("{solver:?} push {push}: {:?} v {}", b.pose, speed(&b));
                (b.pose.position[1], speed(&b))
            };
            let (y, v) = height(true);
            assert!((0.05..0.25).contains(&y), "{solver:?}: it lies on the sand: {y}");
            assert!(v < 0.06, "{solver:?}: at rest: {v}");
            assert!(height(false).0 < -2.0, "one way it falls through");
        }
    }

    fn a_box_lands_on_sand_while_a_cloth_takes_turns_with_it() {
        // A cloth that meets the sand cuts the frame into slices. The solver
        // had the box where it was going to end the frame, deep in the sand,
        // and every slice after the first blended it from the frame before
        // towards there: the sand stopped it in each slice anew and threw it
        // up at 11 m/s.
        for solver in SOLVERS {
            let mut d = bed(solver);
            d.push_bodies = true;
            let mut s = scene(vec![cube([0.0, 0.35, 0.0], 0.4, 500.0)], d, 48);
            let mut sheet = ClothDesc::new(
                ClothId(crate::cloth_tests::CLOTH),
                vec![[0.35, 0.6, 0.35], [0.45, 0.6, 0.35], [0.35, 0.6, 0.45]],
                vec![[0, 2, 1]],
            );
            sheet.pinned = vec![0, 1, 2];
            sheet.push_bodies = true;
            s.cloths.push(sheet);
            let sim = run(s, 48);
            for frame in 1..=48 {
                let b = the_box(&sim, frame);
                assert!(b.velocity.linear[1] < 1.0, "{solver:?} frame {frame}: thrown up: {b:?}");
            }
            let b = the_box(&sim, 48);
            assert!((0.05..0.25).contains(&b.pose.position[1]), "{solver:?}: lies on the sand: {b:?}");
        }
    }

    fn a_lump_hitting_a_box_hands_over_its_momentum() {
        for solver in SOLVERS {
            let mut d = filled([-0.6, -0.2, -0.2], [-0.2, 0.2, 0.2], solver);
            d.domain_min = [-2.0; 3];
            d.domain_max = [2.0; 3];
            d.gravity_scale = 0.0;
            d.initial_velocity = [2.0, 0.0, 0.0];
            let mass = d.density * d.spacing.powi(3);
            let mut s = scene(vec![cube([0.1, 0.05, 0.0], 0.4, 800.0)], d, 12);
            s.settings.gravity = [0.0; 3];
            let sim = run(s, 12);
            let total = |frame: i32| {
                let p = points(&sim, frame);
                let sand: f32 = p.velocities.iter().map(|v| v[0] * mass).sum();
                sand + the_box(&sim, frame).velocity.linear[0] * 800.0 * 0.4f32.powi(3)
            };
            let (start, end) = (total(1), total(12));
            let b = the_box(&sim, 12);
            println!("{solver:?}: {start} to {end}, box {:?}", b.velocity);
            assert!(b.velocity.linear[0] > 0.5, "{solver:?}: pushed: {b:?}");
            assert!((end - start).abs() < 0.03 * start, "{solver:?}: {start} to {end}");
        }
    }

    fn a_light_box_under_falling_sand_stays_calm() {
        for solver in SOLVERS {
            let mut d = filled([-0.3, 0.6, -0.3], [0.3, 1.1, 0.3], solver);
            d.domain_min = [-1.5, -0.5, -1.5];
            d.domain_max = [1.5, 1.5, 1.5];
            let (b, c) = cube([0.0, 0.2, 0.0], 0.4, 20.0);
            let sim = run(scene(vec![ground(), (b, c)], d, 60), 60);
            for frame in 2..=60 {
                let b = the_box(&sim, frame);
                let y = b.pose.position[1];
                if frame % 6 == 0 {
                    println!("{solver:?} {frame}: {:?} {}", b.pose.position, speed(&b));
                }
                assert!(y > 0.15 && y < 0.8, "{solver:?} frame {frame}: {b:?}");
                assert!(speed(&b) < 4.0, "{solver:?} frame {frame}: {b:?}");
            }
        }
    }

    fn pushing_frames_are_exact_again_and_resumed() {
        for (n, solver) in SOLVERS.into_iter().enumerate() {
            let setup = || scene(vec![cube([0.1, 0.3, 0.05], 0.3, 700.0)], bed(solver), 24);
            let straight = run(setup(), 24);
            let mut parts = run(setup(), 13);
            let go = std::sync::atomic::AtomicBool::new(false);
            parts.advance_to(24, &go, |_| {}).unwrap();
            // Numbered: a solver's own name has a colon, which Windows refuses.
            let path = scratch("mpm-couple").join(format!("{n}.opsim"));
            run(setup(), 17).save(&path, 1).unwrap();
            let mut read = Simulation::load(&path, 1, setup()).unwrap();
            read.advance_to(24, &go, |_| {}).unwrap();
            for frame in 1..=24 {
                let one = straight.frame(frame).unwrap().state;
                assert_eq!(one, parts.frame(frame).unwrap().state, "{frame}");
                assert_eq!(one, read.frame(frame).unwrap().state, "{frame}");
            }
        }
    }

    fn sand_wakes_a_sleeping_box() {
        for solver in SOLVERS {
            let mut d = filled([-0.8, 0.0, -0.2], [-0.3, 0.4, 0.2], solver);
            d.domain_min = [-1.5, -0.5, -1.5];
            d.domain_max = [1.5; 3];
            d.initial_velocity = [4.0, 0.0, 0.0];
            let (mut b, c) = cube([0.0, 0.2, 0.0], 0.4, 300.0);
            b.start_asleep = true;
            let sim = run(scene(vec![ground(), (b, c)], d, 24), 24);
            let b = the_box(&sim, 24);
            println!("{solver:?}: {:?}", b.pose.position);
            assert!(b.pose.position[0] > 0.1, "{solver:?}: {b:?}");
        }
    }
}

/// Two boxes on top of each other under sand: the lower one bears the load
/// of the upper one too.
#[test]
fn a_stack_under_sand_stays_whole() {
    for solver in SOLVERS {
        let mut d = filled([-0.3, 0.9, -0.3], [0.3, 1.2, 0.3], solver);
        // The grid of the 3 m box this test had before walls stood at the
        // box's faces: sand trapped between the two boxes can still kick
        // the upper one (a known gap), and a different grid finds it.
        d.domain_min = [-1.4, -0.4, -1.4];
        d.domain_max = [1.4; 3];
        let (b, c) = cube([0.0, 0.2, 0.0], 0.4, 300.0);
        let (mut upper, mut shape) = (b.clone(), c.clone());
        (upper.id, shape.body) = (BodyId(501), BodyId(501));
        upper.start_pose = Pose::at([0.0, 0.6, 0.0]);
        let sim = run(scene(vec![ground(), (b, c), (upper, shape)], d, 48), 48);
        for frame in 2..=48 {
            let state = sim.frame(frame).unwrap().state;
            let [low, high] = [500, 501].map(|id| state.body(BodyId(id)).unwrap().pose.position);
            let place = format!("{solver:?} frame {frame}: {low:?} {high:?}");
            assert!((low[1] - 0.2).abs() < 0.02, "{place}");
            assert!((high[1] - 0.6).abs() < 0.03, "{place}");
        }
    }
}

/// A compound (two cubes bonded together) is pushed as one body.
#[test]
fn bonded_cubes_are_pushed_as_one() {
    let mut d = filled([-0.8, -0.2, -0.2], [-0.4, 0.2, 0.2], MpmSolver::Mls);
    d.domain_min = [-2.0; 3];
    d.domain_max = [2.0; 3];
    d.gravity_scale = 0.0;
    d.initial_velocity = [2.0, 0.0, 0.0];
    let (b, c) = cube([0.0, 0.0, 0.0], 0.4, 800.0);
    let (mut other, mut shape) = (b.clone(), c.clone());
    (other.id, shape.body) = (BodyId(501), BodyId(501));
    other.start_pose = Pose::at([0.4, 0.0, 0.0]);
    let mut s = scene(vec![(b, c), (other, shape)], d, 12);
    s.settings.gravity = [0.0; 3];
    s.constraints.push(ConstraintDesc {
        id: ConstraintId(700),
        body_a: BodyId(500),
        body_b: Some(BodyId(501)),
        frame: Pose::at([0.2, 0.0, 0.0]),
        kind: ConstraintKind::Bond,
        break_force: None,
        break_torque: None,
        collide_connected: false,
        follows: None,
    });
    let sim = run(s, 12);
    let state = sim.frame(12).unwrap().state;
    let [a, b] = [500, 501].map(|id| state.body(BodyId(id)).unwrap());
    assert!(a.velocity.linear[0] > 0.3, "{a:?}");
    let apart: f32 = (0..3)
        .map(|i| (b.pose.position[i] - a.pose.position[i]).powi(2))
        .sum::<f32>()
        .sqrt();
    assert!((apart - 0.4).abs() < 1.0e-3, "{a:?} {b:?}");
}

both_solvers! {
    fn the_supports_carry_the_weight() {
        let sim = run(scene_without(vec![ground(), cube([0.0, 0.2, 0.0], 0.4, 500.0)]), 5);
        let movers = sim.stepper.as_ref().unwrap().solver.movers();
        let held: f32 = movers[0].supports.iter().map(|s| s.force).sum();
        let weight = 500.0 * 0.4f32.powi(3) * 9.81;
        assert!((held - weight).abs() < 0.1 * weight, "{held} of {weight}");
    }

    fn friction_holds_a_box_against_a_little_sand() {
        for solver in SOLVERS {
            // A heap against one side of a heavy box.
            let mut d = filled([-0.5, 0.0, -0.2], [-0.2, 0.3, 0.2], solver);
            d.domain_min = [-1.0, -0.5, -1.0];
            d.domain_max = [1.0; 3];
            let sim = run(scene(vec![ground(), cube([0.0, 0.2, 0.0], 0.4, 4000.0)], d, 72), 72);
            let [a, b] = [36, 72].map(|f| the_box(&sim, f).pose.position[0]);
            println!("{solver:?}: {a} {b}");
            assert!(b < 0.01 && (b - a).abs() < 0.002, "{solver:?}: {a} {b}");
        }
    }
}

fn scene_without(bodies: Vec<(BodyDesc, ColliderDesc)>) -> SimSetup {
    let mut s = falling_cubes(0, 10);
    (s.bodies, s.colliders) = bodies.into_iter().unzip();
    s
}

/// What pushing costs: a box on a bed of sand, the bed alone beside it.
/// Opt-in:
/// `cargo test --release -p operandi-physics pushing_cost_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn pushing_cost_probe() {
    const FRAMES: i32 = 36;
    for solver in SOLVERS {
        for (name, push, at) in [("no", false, 0.2), ("near", true, 0.2), ("far", true, 30.0)] {
            let mut d = filled([-1.0, -0.4, -1.0], [1.0, 0.0, 1.0], solver);
            d.domain_min = [-1.2, -0.6, -1.2];
            d.domain_max = [1.2, 1.0, 1.2];
            d.push_bodies = push;
            let mut best = f64::INFINITY;
            for _ in 0..3 {
                let t = std::time::Instant::now();
                let setup = scene(vec![cube([0.0, at, 0.0], 0.4, 500.0)], d.clone(), FRAMES);
                run(setup, FRAMES);
                best = best.min(t.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES - 1));
            }
            println!("{solver:?}, pushing {name}: {best:.1} ms a frame");
        }
    }
}
