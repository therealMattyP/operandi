//! Bonds (stage 8b): bonded pieces move as one compound, a hit breaks the
//! bonds near it and splits the compound, gentle contact breaks nothing,
//! bonds to the world hold like glue, and a resumed run carries on
//! exactly.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

/// The first piece's id; pieces count up from it.
const FIRST: u64 = 10;
const BALL: u64 = 2;
/// Half a piece's edge, m.
const HALF: f32 = 0.125;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn position(sim: &Simulation, frame: i32, id: u64) -> Vec3 {
    sim.frame(frame)
        .unwrap()
        .state
        .body(BodyId(id))
        .unwrap()
        .pose
        .position
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn broken(sim: &Simulation, frame: i32) -> Vec<ConstraintId> {
    sim.frame(frame).unwrap().state.broken.clone()
}

/// A bar of `count` cubes along X starting at `start`, each bonded to the
/// next (bond ids 1, 2, ...), with `break_force`.
fn bar(count: u64, start: Vec3, break_force: Option<f32>) -> SimSetup {
    let mut bodies = Vec::new();
    let mut colliders = Vec::new();
    let mut constraints = Vec::new();
    for i in 0..count {
        let at = [start[0] + 2.0 * HALF * i as f32, start[1], start[2]];
        bodies.push(body(FIRST + i, BodyKind::Dynamic, at));
        let shape = ColliderShape::Box {
            half_extents: [HALF; 3],
        };
        colliders.push(collider(BodyId(FIRST + i), shape));
        if i > 0 {
            constraints.push(ConstraintDesc {
                id: ConstraintId(i),
                body_a: BodyId(FIRST + i),
                body_b: Some(BodyId(FIRST + i - 1)),
                frame: Pose::at([at[0] - HALF, at[1], at[2]]),
                kind: ConstraintKind::Bond,
                break_force,
                break_torque: None,
                collide_connected: false,
                follows: None,
            });
        }
    }
    SimSetup {
        settings: settings(48),
        bodies,
        colliders,
        kinematic_tracks: Vec::new(),
        constraint_tracks: Vec::new(),
        constraints,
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

fn with_ground(mut setup: SimSetup) -> SimSetup {
    let (g, c) = ground();
    setup.bodies.insert(0, g);
    setup.colliders.insert(0, c);
    setup
}

/// Pieces whose distance to their neighbour changed from the start.
fn torn(sim: &Simulation, count: u64, frame: i32) -> Vec<u64> {
    (1..count)
        .filter(|&i| {
            let now = distance(
                position(sim, frame, FIRST + i),
                position(sim, frame, FIRST + i - 1),
            );
            (now - 2.0 * HALF).abs() > 1.0e-2
        })
        .collect()
}

both_solvers! {
    fn a_bonded_bar_falls_and_turns_as_one_body() {
        // Thrown up, no ground: nothing touches it.
        let mut setup = bar(4, [0.0, 3.0, 0.0], Some(1.0));
        for b in &mut setup.bodies {
            b.start_velocity.linear = [1.0, 3.0, 0.0];
        }
        let sim = run(setup, 24);
        assert!(broken(&sim, 24).is_empty());
        assert!(torn(&sim, 4, 24).is_empty(), "{:?}", torn(&sim, 4, 24));
        assert!(position(&sim, 24, FIRST)[1] < 3.0, "it falls");
    }

    fn a_bar_resting_on_the_ground_keeps_its_bonds() {
        let sim = run(with_ground(bar(6, [0.0, HALF, 0.0], Some(50.0))), 48);
        assert!(broken(&sim, 48).is_empty(), "{:?}", broken(&sim, 48));
        assert!(torn(&sim, 6, 48).is_empty());
    }

    fn a_bar_glued_to_the_ground_holds_its_own_weight() {
        // Six pieces (920 N in all) bonded to each other and each to the
        // ground with 400 N bonds: together they hold the weight easily,
        // though one alone could not. Rapier once put the whole weight on
        // one ground bond, which broke, then the next, and so on.
        let mut setup = with_ground(bar(6, [0.0, HALF, 0.0], None));
        for i in 0..6 {
            setup.constraints.push(ConstraintDesc {
                id: ConstraintId(100 + i),
                body_a: BodyId(FIRST + i),
                body_b: Some(GROUND_ID),
                frame: Pose::at([2.0 * HALF * i as f32, 0.0, 0.0]),
                kind: ConstraintKind::Bond,
                break_force: Some(400.0),
                break_torque: None,
                collide_connected: false,
                follows: None,
            });
        }
        let sim = run(setup, 48);
        assert!(broken(&sim, 48).is_empty(), "{:?}", broken(&sim, 48));
    }

    fn bonds_to_the_world_hold_like_glue() {
        let mut setup = bar(3, [0.0, 2.0, 0.0], None);
        setup.constraints.push(ConstraintDesc {
            id: ConstraintId(9),
            body_a: BodyId(FIRST),
            body_b: None,
            frame: Pose::at([-HALF, 2.0, 0.0]),
            kind: ConstraintKind::Bond,
            break_force: None,
            break_torque: None,
            collide_connected: false,
            follows: None,
        });
        let sim = run(setup, 24);
        assert!(distance(position(&sim, 24, FIRST), [0.0, 2.0, 0.0]) < 0.05);
        assert!(torn(&sim, 3, 24).is_empty());
    }
}

/// Turns every body of `setup` by `angle` about Z through `centre`.
fn tilted(mut setup: SimSetup, centre: Vec3, angle: f32) -> SimSetup {
    let (sin, cos) = angle.sin_cos();
    let (half_sin, half_cos) = (angle / 2.0).sin_cos();
    for b in &mut setup.bodies {
        let [x, y, z] = b.start_pose.position;
        let (dx, dy) = (x - centre[0], y - centre[1]);
        b.start_pose = Pose {
            position: [
                centre[0] + cos * dx - sin * dy,
                centre[1] + sin * dx + cos * dy,
                z,
            ],
            rotation: [0.0, 0.0, half_sin, half_cos],
        };
    }
    setup
}

/// Drops a 4-piece bar, one end first, about 2 m onto the ground.
fn dropped(break_force: f32) -> Simulation {
    let bar = tilted(
        bar(4, [0.0, 2.0, 0.0], Some(break_force)),
        [0.375, 2.0, 0.0],
        0.4,
    );
    run(with_ground(bar), 36)
}

#[test]
fn a_hard_landing_breaks_the_bonds_and_the_pieces_part() {
    let sim = dropped(500.0);
    assert_eq!(broken(&sim, 36).len(), 3, "{:?}", broken(&sim, 36));
    assert!(!torn(&sim, 4, 36).is_empty(), "the pieces come apart");
    for i in 0..4 {
        assert!(
            position(&sim, 36, FIRST + i)[1] > 0.0,
            "nothing falls through"
        );
    }
}

#[test]
fn strong_bonds_survive_the_same_landing() {
    let sim = dropped(1.0e9);
    assert!(broken(&sim, 36).is_empty());
    assert!(torn(&sim, 4, 36).is_empty());
}

/// A ball hits the first piece of a floating 8-piece bar end on.
fn hit_bar() -> SimSetup {
    let mut setup = bar(8, [0.0, 0.0, 0.0], Some(2000.0));
    setup.settings.gravity = [0.0; 3];
    let mut ball = body(BALL, BodyKind::Dynamic, [-1.0, 0.0, 0.0]);
    ball.start_velocity.linear = [10.0, 0.0, 0.0];
    setup.bodies.insert(0, ball);
    let shape = ColliderShape::Sphere { radius: 0.2 };
    setup.colliders.insert(0, collider(BodyId(BALL), shape));
    setup
}

/// Columns and courses of [`wall`].
const WALL_SIDE: u64 = 8;
/// The wall's pieces' density: light bricks, so a 33 kg ball can go through.
const WALL_DENSITY: f32 = 200.0;

/// A wall of `WALL_SIDE` × `WALL_SIDE` cubes standing on the ground, each
/// bonded to the ones beside and above it and the bottom course to the
/// ground, and a ball flying at its middle at `speed` m/s along +Z.
fn wall(speed: f32, break_force: f32) -> SimSetup {
    let mut setup = with_ground(bar(0, [0.0; 3], None));
    let id = |row: u64, column: u64| FIRST + row * WALL_SIDE + column;
    let at = |row: u64, column: u64| {
        let x = (column as f32 - 0.5 * (WALL_SIDE - 1) as f32) * 2.0 * HALF;
        [x, (2 * row + 1) as f32 * HALF, 0.0]
    };
    let mut bond = |a: u64, b: Option<u64>, frame: Vec3| {
        let constraint = ConstraintDesc {
            id: ConstraintId(setup.constraints.len() as u64 + 1),
            body_a: BodyId(a),
            body_b: b.map(BodyId),
            frame: Pose::at(frame),
            kind: ConstraintKind::Bond,
            break_force: Some(break_force),
            break_torque: None,
            collide_connected: false,
            follows: None,
        };
        setup.constraints.push(constraint);
    };
    for row in 0..WALL_SIDE {
        for column in 0..WALL_SIDE {
            let p = at(row, column);
            if column + 1 < WALL_SIDE {
                bond(
                    id(row, column),
                    Some(id(row, column + 1)),
                    [p[0] + HALF, p[1], 0.0],
                );
            }
            if row + 1 < WALL_SIDE {
                bond(
                    id(row, column),
                    Some(id(row + 1, column)),
                    [p[0], p[1] + HALF, 0.0],
                );
            }
            if row == 0 {
                bond(id(row, column), Some(GROUND_ID.0), [p[0], 0.0, 0.0]);
            }
        }
    }
    for row in 0..WALL_SIDE {
        for column in 0..WALL_SIDE {
            let mut brick = body(id(row, column), BodyKind::Dynamic, at(row, column));
            brick.mass = MassSpec::Density(WALL_DENSITY);
            setup.bodies.push(brick);
            let shape = ColliderShape::Box {
                half_extents: [HALF; 3],
            };
            setup
                .colliders
                .push(collider(BodyId(id(row, column)), shape));
        }
    }
    let middle = WALL_SIDE as f32 * HALF;
    let mut ball = body(BALL, BodyKind::Dynamic, [0.0, middle, -1.0]);
    ball.start_velocity.linear = [0.0, 0.0, speed];
    setup.bodies.insert(1, ball);
    let shape = ColliderShape::Sphere { radius: 0.2 };
    setup.colliders.insert(1, collider(BodyId(BALL), shape));
    setup
}

/// How far every piece of `setup` moved by `frame`, by id.
fn moved(setup: &SimSetup, sim: &Simulation, frame: i32) -> Vec<(u64, f32)> {
    (setup.bodies.iter())
        .filter(|b| b.id.0 >= FIRST)
        .map(|b| {
            (
                b.id.0,
                distance(position(sim, frame, b.id.0), b.start_pose.position),
            )
        })
        .collect()
}

#[test]
fn a_hit_breaks_the_bonds_near_it_and_not_the_far_ones() {
    // A ball through the middle of a wall bolted to the ground knocks out
    // the four pieces it meets and flies on; the rest stands. Rapier
    // stopped the ball against the whole rigid wall in one substep, so
    // it bounced off, and the hit's load had to be cut off by hand a few
    // pieces out.
    let setup = wall(10.0, 4000.0);
    let sim = run(setup.clone(), 24);
    let hole = |row: u64, column: u64| (3..=4).contains(&row) && (3..=4).contains(&column);
    for (id, moved) in moved(&setup, &sim, 24) {
        let (row, column) = ((id - FIRST) / WALL_SIDE, (id - FIRST) % WALL_SIDE);
        if hole(row, column) {
            assert!(
                moved > 0.5,
                "piece {row}/{column} stayed in the hole: {moved} m"
            );
        } else {
            assert!(moved < 0.01, "piece {row}/{column} moved {moved} m");
        }
    }
    assert!(position(&sim, 24, BALL)[2] > 0.5, "the ball went through");
}

#[test]
fn a_bonded_wall_stands_under_its_own_weight() {
    // Bonds between pieces weaker than one piece's weight: a wall carries
    // its weight down to the ground through its pieces' contacts, not its
    // bonds. (The bonds to the ground are joints, which do carry it: they
    // stay unbreakable here.)
    let mut setup = wall(0.0, 20.0);
    setup.settings.frame_end = 48;
    for c in &mut setup.constraints {
        if c.body_b == Some(GROUND_ID) {
            c.break_force = None;
        }
    }
    let sim = run(setup.clone(), 48);
    assert!(broken(&sim, 48).is_empty(), "{:?}", broken(&sim, 48));
    assert!(moved(&setup, &sim, 48).iter().all(|&(_, m)| m < 0.01));
}

#[test]
fn a_broken_bar_resumes_exactly() {
    let setup = with_ground(bar(4, [0.0, 2.0, 0.0], Some(500.0)));
    let straight = run(setup.clone(), 36);
    let mut half = Simulation::new(setup.clone()).unwrap();
    // Past the landing (about frame 16): the compound has split.
    half.advance_to(24, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert!(!broken(&half, 24).is_empty());
    let path = scratch("bond-resume").join("b.opsim");
    half.save(&path, 1).unwrap();
    let mut resumed = Simulation::load(&path, 1, setup).unwrap();
    resumed
        .advance_to(36, &AtomicBool::new(false), |_| {})
        .unwrap();
    for frame in [30, 36] {
        assert_eq!(
            straight.frame(frame).unwrap().state,
            resumed.frame(frame).unwrap().state
        );
    }
}

/// A joint on a piece that breaks off its compound goes with it (review
/// of #862): the far end of the hit bar is pinned to the world by a ball
/// joint; the hit knocks the near end off, and the pinned rest of the bar
/// (now a body of its own) stays where the joint holds it.
#[test]
fn a_joint_follows_its_piece_off_the_compound() {
    let mut setup = hit_bar();
    let last = FIRST + 7;
    let at = setup
        .bodies
        .iter()
        .find(|b| b.id == BodyId(last))
        .unwrap()
        .start_pose
        .position;
    setup.constraints.push(ConstraintDesc {
        id: ConstraintId(20),
        body_a: BodyId(last),
        body_b: None,
        frame: Pose::at(at),
        kind: ConstraintKind::Ball,
        break_force: None,
        break_torque: None,
        collide_connected: false,
        follows: None,
    });
    let sim = run(setup.clone(), 24);
    assert!(broken(&sim, 24).contains(&ConstraintId(1)));
    let held = distance(position(&sim, 24, last), at);
    assert!(held < 0.05, "the pinned piece drifted {held} m");

    // A resumed run carries the moved joint on exactly.
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("bond-joint-resume").join("b.opsim");
    half.save(&path, 1).unwrap();
    let mut resumed = Simulation::load(&path, 1, setup).unwrap();
    resumed
        .advance_to(24, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(
        sim.frame(24).unwrap().state,
        resumed.frame(24).unwrap().state
    );
}

/// A floating 4-piece bar centred on the origin, without gravity, with a
/// force at the origin of `kind` and `strength` (m/s² on every piece).
fn pushed_bar(kind: ForceKind, strength: f32, break_force: f32) -> Simulation {
    let mut setup = bar(4, [-3.0 * HALF, 0.0, 0.0], Some(break_force));
    setup.settings.gravity = [0.0; 3];
    setup.forces.push(ForceDesc {
        by_value: None,
        id: ForceId(1),
        kind,
        frame: Pose::IDENTITY,
        strength,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
    });
    run(setup, 12)
}

/// An explosion in the middle of a bonded bar pulls its pieces apart and
/// breaks the bonds; a push that is the same on every piece moves the
/// bar whole; strong bonds hold against the explosion.
#[test]
fn an_explosion_breaks_bonds_and_an_even_push_does_not() {
    // Each 15.6 kg piece is pushed out at 50 m/s²: about 780 N apart.
    let blown = pushed_bar(ForceKind::Radial, 50.0, 200.0);
    assert_eq!(broken(&blown, 12).len(), 3, "{:?}", broken(&blown, 12));
    let ends = distance(position(&blown, 12, FIRST), position(&blown, 12, FIRST + 3));
    assert!(ends > 1.0, "the pieces fly apart: {ends}");
    let even = pushed_bar(ForceKind::Directional, 50.0, 200.0);
    assert!(broken(&even, 12).is_empty(), "{:?}", broken(&even, 12));
    assert!(torn(&even, 4, 12).is_empty());
    let strong = pushed_bar(ForceKind::Radial, 50.0, 1.0e6);
    assert!(broken(&strong, 12).is_empty());
}
