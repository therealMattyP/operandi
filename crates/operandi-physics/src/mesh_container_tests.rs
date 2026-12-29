//! Small stones in containers made of a triangle mesh: a drum that turns
//! (a kinematic mesh) and a floor of long thin triangles. A mesh wall is
//! one triangle thick, so nothing behind it catches a stone that gets
//! past (the mixer scene lost most of its stones through its drum).

use std::f32::consts::TAU;
use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

/// Drum radius and half length, metres.
const RADIUS: f32 = 0.3;
const HALF_LENGTH: f32 = 0.15;
/// Where the drum's axis (along z) is.
const AXIS_Y: f32 = 0.4;

/// A closed drum along z with `sides` sides, its normals pointing in.
fn drum(sides: u32) -> ColliderShape {
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    for s in 0..sides {
        let (sin, cos) = (s as f32 / sides as f32 * TAU).sin_cos();
        points.push([RADIUS * cos, RADIUS * sin, -HALF_LENGTH]);
        points.push([RADIUS * cos, RADIUS * sin, HALF_LENGTH]);
    }
    for s in 0..sides {
        let t = (s + 1) % sides;
        triangles.push([2 * s, 2 * t, 2 * s + 1]);
        triangles.push([2 * t, 2 * t + 1, 2 * s + 1]);
    }
    let (front, back) = (2 * sides, 2 * sides + 1);
    points.push([0.0, 0.0, -HALF_LENGTH]);
    points.push([0.0, 0.0, HALF_LENGTH]);
    for s in 0..sides {
        let t = (s + 1) % sides;
        triangles.push([front, 2 * t, 2 * s]);
        triangles.push([back, 2 * s + 1, 2 * t + 1]);
    }
    ColliderShape::TriMesh { points, triangles }
}

/// A lumpy stone about `size` across: a squashed box with its corners
/// pulled in by different amounts, so it lands on a corner.
fn stone(n: u32, size: f32) -> ColliderShape {
    let half = 0.5 * size;
    let points = (0..8)
        .map(|i| {
            let sign = |bit: u32| if i & bit != 0 { 1.0 } else { -1.0 };
            let pull = 0.6 + 0.4 * (((n * 7 + i * 3) % 5) as f32 / 4.0);
            [
                sign(1) * half * pull,
                sign(2) * half * 0.7 * pull,
                sign(4) * half * 0.85,
            ]
        })
        .collect();
    ColliderShape::ConvexHull { points }
}

/// The drum (body 2) at `rpm`, holding `count` stones 1 to 3 cm across
/// (bodies 100 on), each in its own slot so none overlap at the start.
fn mixer(rpm: f32, count: u32, frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frame_end);
    setup.bodies.clear();
    setup.colliders.clear();
    let poses = (1..=frame_end)
        .map(|f| Pose {
            position: [0.0, AXIS_Y, 0.0],
            rotation: turn_about_z(-(f - 1) as f32 / 24.0 * rpm / 60.0 * TAU),
        })
        .collect();
    setup
        .bodies
        .push(body(2, BodyKind::Kinematic, [0.0, AXIS_Y, 0.0]));
    setup.colliders.push(collider(BodyId(2), drum(24)));
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(2),
        first_frame: 1,
        poses,
    });
    let slot = 0.05;
    for n in 0..count {
        let (i, j, k) = (n % 7, (n / 7) % 5, n / 35);
        let at = [
            (i as f32 - 3.0) * slot,
            AXIS_Y + (j as f32 - 2.0) * slot,
            (k as f32 - 2.0) * slot,
        ];
        let mut b = body(100 + u64::from(n), BodyKind::Dynamic, at);
        b.mass = MassSpec::Density(2600.0);
        setup.bodies.push(b);
        let size = 0.01 + 0.02 * ((n * 37) % 11) as f32 / 10.0;
        let mut c = collider(BodyId(100 + u64::from(n)), stone(n, size));
        c.friction = 0.6;
        c.restitution = 0.1;
        setup.colliders.push(c);
    }
    setup
}

fn turn_about_z(angle: f32) -> Quat {
    let (s, c) = (0.5 * angle).sin_cos();
    [0.0, 0.0, s, c]
}

/// How many stones are outside the drum at `frame`.
fn escaped(setup: SimSetup, frame: i32) -> usize {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(frame, &AtomicBool::new(false), |_| {})
        .unwrap();
    let state = &sim.frame(frame).unwrap().state;
    state
        .bodies
        .iter()
        .filter(|b| b.id.0 >= 100)
        .filter(|b| {
            let [x, y, z] = b.pose.position;
            let off_axis = (x * x + (y - AXIS_Y).powi(2)).sqrt();
            off_axis > RADIUS + 0.01 || z.abs() > HALF_LENGTH + 0.01
        })
        .count()
}

both_solvers! {
    fn a_turning_mesh_drum_keeps_its_stones() {
        // Rapier kept each pair's contacts while the stone and the drum
        // had moved less than 5 cm against each other. In that time a
        // stone slides onto triangles the kept contacts don't cover, and
        // most of them fell out within a second.
        let out = escaped(mixer(20.0, 70, 24), 24);
        assert_eq!(out, 0, "{out} of 70 stones left the turning drum");
    }
}

/// Parry gives no normal for a hull corner that touches a mesh exactly on
/// the edge between two triangles, and the contact's normal is NaN. The
/// bounce pushed along it, and the NaN reached the kinematic drum (NaN
/// times its zero inverse mass) and crashed the mixer's step.
#[test]
fn a_contact_without_a_normal_bounces_nothing() {
    use crate::avbd_contacts::{Pair, Point};
    use crate::avbd_restitution::{Moving, bounce, normal_speeds};
    use parry3d::math::{Matrix, Rotation, Vector};
    let body = |v: Vector, inv_mass: f32| Moving {
        q: Rotation::IDENTITY,
        v,
        w: Vector::ZERO,
        inv_mass,
        inv_inertia: Matrix::from_diagonal(Vector::splat(inv_mass * 1000.0)),
    };
    let nan = Vector::splat(f32::NAN);
    let point = Point {
        key: [0; 5],
        r_a: Vector::ZERO,
        r_b: Vector::new(0.0, -0.005, 0.0),
        basis: [nan, nan, nan],
        c0: Vector::ZERO,
        penalty: Vector::ONE,
        // It pushed last substep.
        lambda: Vector::new(-1.0, 0.0, 0.0),
        stick: false,
    };
    let pair = Pair {
        colliders: [0, 1],
        bodies: [0, 1],
        friction: 0.5,
        restitution: 0.1,
        scale: 1.0,
        points: vec![point],
    };
    // The drum (kinematic, turning) and a stone falling onto it.
    let mut bodies = [
        body(Vector::X, 0.0),
        body(Vector::new(0.0, -2.0, 0.0), 100.0),
    ];
    let pairs = [pair];
    let before = normal_speeds(&pairs, &bodies);
    bounce(&pairs, &before, &mut bodies, 0.1, 0.01);
    for b in &bodies {
        assert!(b.v.is_finite() && b.w.is_finite(), "{:?} {:?}", b.v, b.w);
    }
}
