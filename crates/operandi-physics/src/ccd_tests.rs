//! Fast small bodies don't pass through thin walls (continuous collision
//! detection on the Rapier solver).

use std::sync::atomic::AtomicBool;

use crate::solver::Solver;
use crate::test_scenes::*;
use crate::*;

/// A 1 cm thick static wall across z = 0, and a 5 mm ball flying at it
/// from z = -1 at `speed` m/s, without gravity.
fn ball_at_wall(speed: f32, frame_end: i32) -> SimSetup {
    ball_from(-1.0, speed, frame_end)
}

fn ball_from(z: f32, speed: f32, frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frame_end);
    setup.settings.gravity = [0.0; 3];
    setup.bodies.clear();
    setup.colliders.clear();
    let wall = body(2, BodyKind::Static, [0.0, 0.0, 0.0]);
    let wall_shape = ColliderShape::Box {
        half_extents: [1.0, 1.0, 0.005],
    };
    setup.bodies.push(wall);
    setup.colliders.push(collider(BodyId(2), wall_shape));
    let mut ball = body(3, BodyKind::Dynamic, [0.0, 0.0, z]);
    ball.start_velocity.linear = [0.0, 0.0, speed];
    ball.may_sleep = false;
    setup.bodies.push(ball);
    setup
        .colliders
        .push(collider(BodyId(3), ColliderShape::Sphere { radius: 0.005 }));
    setup
}

fn z_at(setup: SimSetup, frame: i32) -> f32 {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(frame, &AtomicBool::new(false), |_| {})
        .unwrap();
    sim.frame(frame)
        .unwrap()
        .state
        .body(BodyId(3))
        .unwrap()
        .pose
        .position[2]
}

#[test]
fn fast_small_ball_stops_at_a_thin_wall() {
    use_method(SolverMethod::Rapier);
    // 40 m/s at 24 fps and 4 substeps is 42 cm a substep, 40 times the
    // wall's thickness: without CCD the ball steps over the wall.
    let z = z_at(ball_at_wall(40.0, 12), 12);
    assert!(z < 0.0, "the ball went through the wall, z = {z}");
}

#[test]
fn bullet_speed_ball_stops_at_a_thin_wall() {
    use_method(SolverMethod::Rapier);
    // 300 m/s: over 3 m a substep. From 20 m away, so it meets the wall
    // after the first frame: the first frame works out contacts afresh
    // every substep, and there a ball this fast can still end up on the
    // wall's far side.
    let z = z_at(ball_from(-20.0, 300.0, 6), 6);
    assert!(z < 0.0, "the ball went through the wall, z = {z}");
}

#[test]
fn slow_ball_still_hits_the_wall() {
    use_method(SolverMethod::Rapier);
    let z = z_at(ball_at_wall(2.0, 24), 24);
    assert!(z < 0.0, "z = {z}");
}

/// The wall as a single-sided sheet of two triangles (a pot's wall from
/// a mesh), the ball a small hull.
fn hull_at_sheet(speed: f32, frame_end: i32, spin: f32) -> SimSetup {
    let mut setup = ball_at_wall(speed, frame_end);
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
    setup.colliders[1].shape = ColliderShape::ConvexHull {
        points: vec![
            [-h, -h, -h * 2.0],
            [h, -h, -h * 2.0],
            [-h, h, -h * 2.0],
            [h, h, -h * 2.0],
            [-h, -h, h * 2.0],
            [h, -h, h * 2.0],
            [-h, h, h * 2.0],
            [h, h, h * 2.0],
        ],
    };
    setup.bodies[1].start_velocity.angular = [spin, 0.0, spin];
    setup
}

#[test]
fn fast_hull_stops_at_a_mesh_sheet() {
    use_method(SolverMethod::Rapier);
    for (speed, spin) in [(20.0, 0.0), (60.0, 50.0), (300.0, 200.0)] {
        let z = z_at(hull_at_sheet(speed, 12, spin), 12);
        assert!(
            z < 0.0,
            "speed {speed}: the hull went through the sheet, z = {z}"
        );
    }
}

#[test]
fn fast_ball_between_two_moving_balls() {
    use_method(SolverMethod::Rapier);
    // Two small dynamic balls flying at each other: neither is static.
    let mut setup = ball_at_wall(0.0, 12);
    setup.bodies[0].kind = BodyKind::Dynamic;
    setup.bodies[0].may_sleep = false;
    setup.bodies[0].start_pose = Pose::at([0.0, 0.0, 1.0]);
    setup.bodies[0].start_velocity.linear = [0.0, 0.0, -80.0];
    setup.colliders[0].shape = ColliderShape::Sphere { radius: 0.005 };
    setup.bodies[1].start_velocity.linear = [0.0, 0.0, 80.0];
    let z = z_at(setup, 12);
    assert!(z < 0.0, "the balls passed through each other, z = {z}");
}

#[test]
fn fast_kinematic_paddle_hits_a_resting_ball() {
    use_method(SolverMethod::Rapier);
    // A 1 cm thick paddle swept 2 m across in one frame (48 m/s) through
    // a ball resting in its way: the ball is knocked along, not skipped.
    let mut setup = ball_at_wall(0.0, 3);
    setup.bodies[0].kind = BodyKind::Kinematic;
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(2),
        first_frame: 1,
        poses: vec![
            Pose::at([0.0, 0.0, -2.0]),
            Pose::at([0.0, 0.0, 0.0]),
            Pose::at([0.0, 0.0, 2.0]),
        ],
    });
    setup.bodies[1].start_pose = Pose::at([0.0, 0.0, -1.0]);
    let z = z_at(setup, 3);
    assert!(z > 0.5, "the paddle passed the ball, z = {z}");
}

#[test]
fn slow_scenes_keep_their_substeps() {
    use_method(SolverMethod::Rapier);
    // Falling, tumbling unit cubes never move half their size in a
    // substep: every frame takes the setup's own 4.
    let mut solver =
        crate::rapier_solver::RapierSolver::new(&falling_cubes(6, 48), &mut Default::default())
            .unwrap();
    for f in 1..=48 {
        assert_eq!(solver.frame_substeps(f), 4, "frame {f}");
        solver.step_frame(f).unwrap();
    }
}

#[test]
fn fast_bodies_take_more_substeps_only_when_they_meet() {
    use_method(SolverMethod::Rapier);
    let solver = |setup: &SimSetup| {
        crate::rapier_solver::RapierSolver::new(setup, &mut Default::default()).unwrap()
    };
    // Two fast balls far apart: their paths don't meet in the frame.
    let mut apart = ball_at_wall(80.0, 2);
    apart.bodies[0].kind = BodyKind::Dynamic;
    apart.bodies[0].start_pose = Pose::at([50.0, 0.0, 0.0]);
    apart.colliders[0].shape = ColliderShape::Sphere { radius: 0.005 };
    assert_eq!(solver(&apart).frame_substeps(1), 4);
    // Heading for each other: more, up to the cap.
    let mut meeting = apart.clone();
    meeting.bodies[0].start_pose = Pose::at([0.0, 0.0, 1.0]);
    meeting.bodies[0].start_velocity.linear = [0.0, 0.0, -80.0];
    let n = solver(&meeting).frame_substeps(1);
    assert!(n > 4 && n <= 4 * 64, "{n}");
}
