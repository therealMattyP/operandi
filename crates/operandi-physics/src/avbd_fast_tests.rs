//! Fast bodies on the AVBD solver: they stop at what they hit, however
//! far they travel in a substep and even when they hit it in the first
//! frame, and two fast bodies that meet keep their momentum.
//!
//! AVBD finds its contacts with a look-ahead as long as each body travels
//! in the substep (speculative contacts), and a point that closes fast is
//! stopped or bounced before the position solve (`avbd_restitution`).

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

/// A 1 cm thick static wall across z = 0 (body 2), and a 5 mm ball
/// (body 3) flying at it from `z` at `speed` m/s, without gravity.
fn ball_from(z: f32, speed: f32, frame_end: i32) -> SimSetup {
    use_method(SolverMethod::Avbd);
    let mut setup = falling_cubes(0, frame_end);
    setup.settings.gravity = [0.0; 3];
    setup.bodies.clear();
    setup.colliders.clear();
    setup
        .bodies
        .push(body(2, BodyKind::Static, [0.0, 0.0, 0.0]));
    let wall = ColliderShape::Box {
        half_extents: [1.0, 1.0, 0.005],
    };
    setup.colliders.push(collider(BodyId(2), wall));
    let mut ball = body(3, BodyKind::Dynamic, [0.0, 0.0, z]);
    ball.start_velocity.linear = [0.0, 0.0, speed];
    ball.may_sleep = false;
    setup.bodies.push(ball);
    let shape = ColliderShape::Sphere { radius: 0.005 };
    setup.colliders.push(collider(BodyId(3), shape));
    setup
}

/// Bodies 2 and 3 at `frame`.
fn ends_at(setup: SimSetup, frame: i32) -> [BodyState; 2] {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(frame, &AtomicBool::new(false), |_| {})
        .unwrap();
    let state = &sim.frame(frame).unwrap().state;
    [2, 3].map(|id| *state.body(BodyId(id)).unwrap())
}

fn z_at(setup: SimSetup, frame: i32) -> f32 {
    ends_at(setup, frame)[1].pose.position[2]
}

/// The substep counts the tests run at: the default, and up to what the
/// solver may take on its own for a hard frame.
const SUBSTEPS: [u32; 5] = [4, 8, 16, 32, 64];

#[test]
fn a_bullet_stops_at_a_thin_wall_in_the_first_frame() {
    // 1000 m/s at 24 fps and 4 substeps is over 10 m a substep, a
    // thousand times the wall's thickness, and the ball meets the wall
    // within the first substep. It should rest against the wall at
    // -0.01; the solve eases a slight overlap out again, which at many
    // substeps sends the ball off at a few cm/s without gravity, so it
    // may have drifted a little way back.
    for substeps in SUBSTEPS {
        for speed in [40.0, 300.0, 1000.0] {
            let mut setup = ball_from(-1.0, speed, 3);
            setup.settings.substeps = substeps;
            let z = z_at(setup, 3);
            assert!(
                (-0.02..0.0).contains(&z),
                "{speed} m/s, {substeps} substeps: the ball should rest against the wall, z = {z}"
            );
        }
    }
}

#[test]
fn a_bullet_stops_at_a_thin_plate_edge_on_or_flat() {
    for half_extents in [[0.02, 0.02, 0.0005], [0.0005, 0.02, 0.02]] {
        let mut setup = ball_from(-1.0, 200.0, 6);
        setup.colliders[0].shape = ColliderShape::Box { half_extents };
        let z = z_at(setup, 6);
        assert!(z < 0.0, "{half_extents:?}: the ball went through, z = {z}");
    }
}

/// The wall as a single-sided sheet of two triangles (a pot's wall from
/// a mesh), the ball a small spinning hull, which lands on several
/// corners at once.
fn hull_at_sheet(speed: f32, spin: f32) -> SimSetup {
    let mut setup = ball_from(-1.0, speed, 6);
    setup.colliders[0].shape = ColliderShape::TriMesh {
        points: vec![
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    };
    let h = 0.004;
    let points = (0..8)
        .map(|i| {
            let sign = |bit: usize| if i & bit != 0 { 1.0 } else { -1.0 };
            [sign(1) * h, sign(2) * h, sign(4) * h * 2.0]
        })
        .collect();
    setup.colliders[1].shape = ColliderShape::ConvexHull { points };
    setup.bodies[1].start_velocity.angular = [spin, 0.0, spin];
    setup
}

#[test]
fn a_fast_hull_stops_at_a_mesh_sheet() {
    // Pushes that only ever added sent the hull back off the sheet at
    // 69 m/s from 1000 m/s, and the next substep through it. With 16
    // passes the stop left the hull spinning at many substeps, and it came
    // off the sheet again. Stopped exactly on the sheet, it was thrown
    // back 1.8 m.
    //
    // A spinning hull rests nowhere without gravity: its corners strike
    // the sheet as it turns, each strike pushes it off a little, and it
    // drifts away at a fraction of its corners' speed (60 m/s with spin
    // 50 left at about 0.2 m/s). So it only has to stay on its side and
    // come off slowly; a hull without spin has to rest.
    for substeps in SUBSTEPS {
        for (speed, spin) in [(60.0, 50.0), (300.0, 200.0), (1000.0, 0.0), (3000.0, 0.0)] {
            let mut setup = hull_at_sheet(speed, spin);
            setup.settings.substeps = substeps;
            let [_, hull] = ends_at(setup, 6);
            let (z, v) = (hull.pose.position[2], hull.velocity.linear[2]);
            let (lowest, slowest) = if spin > 0.0 {
                (-0.2, -0.5)
            } else {
                (-0.05, -0.05)
            };
            assert!(
                (lowest..0.0).contains(&z) && v > slowest,
                "{speed} m/s, spin {spin}, {substeps} substeps: the hull should stay on the sheet, z = {z}, moving at {v}"
            );
        }
    }
}

#[test]
fn a_fast_paddle_knocks_a_resting_ball_along() {
    // A 1 cm thick paddle swept 8 m in one frame (190 m/s) through a ball
    // resting in its way, in the first frames.
    let mut setup = ball_from(-1.0, 0.0, 3);
    setup.bodies[0].kind = BodyKind::Kinematic;
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(2),
        first_frame: 1,
        poses: [-8.0, 0.0, 8.0].map(|z| Pose::at([0.0, 0.0, z])).to_vec(),
    });
    let z = z_at(setup, 3);
    assert!(z > 8.0, "the paddle passed the ball, z = {z}");
}

#[test]
fn a_fast_ball_stops_at_a_free_thin_wall() {
    for speed in [50.0, 300.0] {
        let mut setup = ball_from(-1.0, speed, 6);
        setup.bodies[0].kind = BodyKind::Dynamic;
        setup.bodies[0].may_sleep = false;
        let [wall, ball] = ends_at(setup, 6);
        let gap = wall.pose.position[2] - ball.pose.position[2];
        assert!(gap > 0.0, "{speed} m/s: the ball went through, gap {gap}");
    }
}

/// Two 5 mm balls flying head on at `speed` each, with this restitution.
fn head_on(speed: f32, restitution: f32) -> [BodyState; 2] {
    let mut setup = ball_from(-1.0, speed, 12);
    let other = &mut setup.bodies[0];
    other.kind = BodyKind::Dynamic;
    other.may_sleep = false;
    other.start_pose = Pose::at([0.0, 0.0, 1.0]);
    other.start_velocity.linear = [0.0, 0.0, -speed];
    setup.colliders[0].shape = ColliderShape::Sphere { radius: 0.005 };
    for c in &mut setup.colliders {
        c.restitution = restitution;
    }
    ends_at(setup, 12)
}

#[test]
fn fast_balls_without_bounce_stop_where_they_meet() {
    // Left to the position solve, each ball moved against where the other
    // one was, and the pair flew off together: at 80 m/s each, both left
    // at 55 m/s.
    for speed in [5.0, 20.0, 80.0] {
        let [a, b] = head_on(speed, 0.0);
        let (va, vb) = (a.velocity.linear[2], b.velocity.linear[2]);
        assert!(
            va.abs() < 0.01 && vb.abs() < 0.01,
            "{speed} m/s: the balls should stop, they move at {va} and {vb}"
        );
        let gap = a.pose.position[2] - b.pose.position[2];
        assert!(
            (gap - 0.01).abs() < 0.001,
            "{speed} m/s: the balls should touch, gap {gap}"
        );
    }
}

#[test]
fn fast_balls_with_bounce_part_at_the_right_speed() {
    for speed in [5.0, 80.0] {
        let [a, b] = head_on(speed, 0.5);
        let (va, vb) = (a.velocity.linear[2], b.velocity.linear[2]);
        let half = 0.5 * speed;
        assert!(
            (va - half).abs() < 0.01 && (vb + half).abs() < 0.01,
            "{speed} m/s: the balls should part at {half}, they move at {va} and {vb}"
        );
    }
}
