//! Tracks built from ordinary parts on both solvers: a closed loop of
//! hinged links around two wheels, driven by a motor on one wheel, runs at
//! the wheel's speed without slipping and keeps its spacing; two such
//! tracks on a chassis drive it over the ground at the track's speed and
//! keep it upright and straight. Friction alone carries the drive; the
//! wheels have no teeth.

use std::f32::consts::{FRAC_1_SQRT_2, PI};
use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

const SECOND: i32 = 24;
/// Distance between two link hinges, in metres.
const PITCH: f32 = 0.1;
/// Half the distance between the two wheel centres.
const HALF_SPAN: f32 = 1.0;
/// Links that wrap half a wheel: the wheel's pitch circle is 20 links.
const LINKS_PER_HALF_TURN: f32 = 10.0;
/// The drive motor's speed, radians a second.
const DRIVE_SPEED: f32 = 3.0;
const FRICTION: f32 = 1.0;
const LINK_MASS: f32 = 0.5;
const WHEEL_MASS: f32 = 20.0;
/// How far the wheel sits inside the hinge circle, in metres.
const WHEEL_INSET: f32 = 0.03;
/// The drive motor's strength.
const DRIVE_FORCE: f32 = 800.0;

/// The radius the link hinges run on around a wheel.
fn pitch_radius() -> f32 {
    LINKS_PER_HALF_TURN * PITCH / PI
}

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn state(sim: &Simulation, frame: i32, id: u64) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BodyId(id)).unwrap()
}

fn empty(frames: i32) -> SimSetup {
    SimSetup {
        settings: settings(frames),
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
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        rules: Vec::new(),
    }
}

/// A turn of `angle` about Z.
fn about_z(angle: f32) -> Quat {
    [0.0, 0.0, (angle / 2.0).sin(), (angle / 2.0).cos()]
}

/// A hinge at `at` turning about world Z.
fn hinge(id: u64, a: u64, b: Option<u64>, at: Vec3, motor: Option<Motor>) -> ConstraintDesc {
    ConstraintDesc {
        id: ConstraintId(id),
        body_a: BodyId(a),
        body_b: b.map(BodyId),
        frame: Pose {
            position: at,
            rotation: [0.0, -FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2],
        },
        kind: ConstraintKind::Hinge {
            limits: None,
            motor,
        },
        break_force: None,
        break_torque: None,
        collide_connected: false,
        follows: None,
    }
}

fn dist(a: Vec3, b: Vec3) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

/// One track loop around two wheels, as built in a scene.
struct Track {
    /// The wheels' body ids, drive wheel first.
    wheels: [u64; 2],
    /// The links' body ids, in order round the loop.
    links: Vec<u64>,
}

/// The point `d` metres round a stadium of two half circles about the
/// wheel centres at height `cy` and depth `z`, counter-clockwise from the
/// bottom left, and the link's turn there.
fn round_the_loop(d: f32, cy: f32, z: f32) -> (Vec3, f32) {
    let (r, span) = (pitch_radius(), 2.0 * HALF_SPAN);
    let d = d.rem_euclid(2.0 * span + 2.0 * PI * r);
    if d < span {
        return ([-HALF_SPAN + d, cy - r, z], 0.0);
    }
    if d < span + PI * r {
        let a = -PI / 2.0 + (d - span) / r;
        return ([HALF_SPAN + r * a.cos(), cy + r * a.sin(), z], a + PI / 2.0);
    }
    if d < 2.0 * span + PI * r {
        return ([HALF_SPAN - (d - span - PI * r), cy + r, z], PI);
    }
    let a = PI / 2.0 + (d - 2.0 * span - PI * r) / r;
    (
        [-HALF_SPAN + r * a.cos(), cy + r * a.sin(), z],
        a + PI / 2.0,
    )
}

/// Adds two wheels at height `cy` and depth `z`, hinged to `mount` (or the
/// world), the left one driven at `drive` rad/s, and a closed loop of hinged
/// links around them. Ids start at `base`.
fn add_track(
    s: &mut SimSetup,
    base: u64,
    mount: Option<u64>,
    cy: f32,
    z: f32,
    drive: f32,
) -> Track {
    let wheel_radius = pitch_radius() - WHEEL_INSET;
    let wheels = [base, base + 1];
    for (id, x) in wheels.into_iter().zip([-HALF_SPAN, HALF_SPAN]) {
        let mut wheel = body(id, BodyKind::Dynamic, [x, cy, z]);
        wheel.mass = MassSpec::Mass(WHEEL_MASS);
        wheel.may_sleep = false;
        s.bodies.push(wheel);
        let mut shape = collider(
            BodyId(id),
            ColliderShape::Sphere {
                radius: wheel_radius,
            },
        );
        shape.friction = FRICTION;
        s.colliders.push(shape);
        let motor = (id == base).then_some(Motor {
            velocity: drive,
            max_force: DRIVE_FORCE,
        });
        s.constraints.push(hinge(id, id, mount, [x, cy, z], motor));
    }
    let length = 4.0 * HALF_SPAN + 2.0 * PI * pitch_radius();
    let count = (length / PITCH).round() as u64;
    let links: Vec<u64> = (0..count).map(|i| base + 10 + i).collect();
    for (i, &id) in links.iter().enumerate() {
        let (at, turn) = round_the_loop((i as f32 + 0.5) * PITCH, cy, z);
        let mut link = body(id, BodyKind::Dynamic, at);
        link.start_pose.rotation = about_z(turn);
        link.mass = MassSpec::Mass(LINK_MASS);
        link.may_sleep = false;
        s.bodies.push(link);
        let half = [PITCH * 0.45, 0.02, 0.15];
        let mut shape = collider(BodyId(id), ColliderShape::Box { half_extents: half });
        shape.friction = FRICTION;
        s.colliders.push(shape);
        let previous = links[(i + links.len() - 1) % links.len()];
        let (joint, _) = round_the_loop(i as f32 * PITCH, cy, z);
        s.constraints
            .push(hinge(id + 5000, id, Some(previous), joint, None));
    }
    Track { wheels, links }
}

both_solvers! {
    fn a_driven_loop_runs_with_its_wheel() {
        let frames = 4 * SECOND;
        let mut s = empty(frames);
        let track = add_track(&mut s, 10, None, 1.5, 0.0, DRIVE_SPEED);
        let sim = run(s, frames);
        let first = track.links[0];
        let travel: f32 = (2..=frames)
            .map(|f| dist(state(&sim, f - 1, first).pose.position, state(&sim, f, first).pose.position))
            .sum();
        let ideal = DRIVE_SPEED * pitch_radius() * (frames - 1) as f32 / SECOND as f32;
        assert!(travel > 0.9 * ideal, "the track ran {travel} m of {ideal}");
        let idler: f32 = (2 * SECOND..=frames)
            .map(|f| state(&sim, f, track.wheels[1]).velocity.angular[2])
            .sum::<f32>()
            / (frames - 2 * SECOND + 1) as f32;
        assert!(idler > 0.8 * DRIVE_SPEED, "the idler turned at {idler}");
        let n = track.links.len();
        for i in 0..n {
            let a = state(&sim, frames, track.links[i]).pose.position;
            let b = state(&sim, frames, track.links[(i + 1) % n]).pose.position;
            let gap = dist(a, b);
            assert!((gap - PITCH).abs() < 0.01, "links {i} and the next are {gap} apart");
        }
    }

    fn a_tracked_vehicle_drives_at_the_track_speed() {
        let frames = 5 * SECOND;
        let mut s = empty(frames);
        let (ground, mut ground_shape) = ground();
        ground_shape.friction = FRICTION;
        s.bodies.push(ground);
        s.colliders.push(ground_shape);
        let cy = pitch_radius() + 0.021;
        let mut chassis = body(5, BodyKind::Dynamic, [0.0, cy, 0.0]);
        chassis.mass = MassSpec::Mass(500.0);
        chassis.may_sleep = false;
        s.bodies.push(chassis);
        let mut shape = collider(BodyId(5), ColliderShape::Box { half_extents: [0.9, 0.08, 0.3] });
        shape.group = CollisionGroup { member: 4, filter: 0 };
        s.colliders.push(shape);
        add_track(&mut s, 1000, Some(5), cy, -0.5, -DRIVE_SPEED);
        add_track(&mut s, 3000, Some(5), cy, 0.5, -DRIVE_SPEED);
        let sim = run(s, frames);
        let start = state(&sim, SECOND, 5).pose.position;
        let end = state(&sim, frames, 5).pose;
        let speed = (end.position[0] - start[0]) * SECOND as f32 / (frames - SECOND) as f32;
        let track_speed = DRIVE_SPEED * pitch_radius();
        assert!(speed > 0.8 * track_speed, "drove at {speed} m/s, the track runs at {track_speed}");
        assert!(speed < 1.1 * track_speed, "drove at {speed} m/s, faster than the track");
        let [x, _, z, _] = end.rotation;
        let up_y = 1.0 - 2.0 * (x * x + z * z);
        assert!(up_y > 0.99, "tipped: up.y {up_y}");
        assert!(end.position[2].abs() < 0.05, "veered to z {}", end.position[2]);
    }
}
