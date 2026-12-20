//! Bend, Twist and Magnet driven by effector items (DVM-02, MFP-05,
//! meshop_effector.rs): Bend and Twist start at the effector's position
//! and run along its turned Axis, ignoring its scale; Magnet's points near
//! where the effector rests follow its movement from rest.
use crate::effector_items::{moved, near, old_scene_at, opened, place, run};
use crate::mesh_stack_tools::{add, cube, effector_of, ok, with_base};
use glam::{DQuat, DVec3};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::scene::Transform;
use operandi_core::*;
use serde_json::{Value, json};

const BEND: &str = "deform.bend.item";
const TWIST: &str = "deform.twist.item";
const MAGNET: &str = "deform.magnet.item";

fn bend() -> Value {
    json!({ "angle": std::f64::consts::FRAC_PI_2, "length": 1. })
}
fn twist() -> Value {
    json!({ "twistPerUnit": std::f64::consts::FRAC_PI_4, "taperPerUnit": 0.2 })
}

/// Where the effector is placed in these tests: moved, turned and scaled.
fn pose() -> Transform {
    Transform {
        translation: DVec3::new(0.3, -0.2, 0.1),
        rotation: DVec3::new(0., 0., 30f64.to_radians()),
        scale: DVec3::splat(3.),
        ..Default::default()
    }
}

/// The deformer `type_id` with `values` on a cube whose points are first
/// carried into the effector's space by `turn`, `at`: what an effector
/// at the origin does there, carried back, is what one at `turn`, `at`
/// must do to the plain cube.
fn expected(type_id: &str, values: Value, turn: DQuat, at: DVec3) -> Vec<DVec3> {
    let mut local = cube();
    for p in &mut local.vertices {
        *p = turn.inverse() * (*p - at);
    }
    let (mut e, id) = with_base(local);
    add(&mut e, id, type_id, values);
    let out = ok(&e, id);
    out.vertices.iter().map(|p| at + turn * *p).collect()
}

/// DVM-02: Bend and Twist start at the effector's position and follow its
/// turn; its scale (3x here) changes nothing.
#[test]
fn bend_and_twist_follow_their_effector_and_ignore_its_scale() {
    for (type_id, values) in [(BEND, bend()), (TWIST, twist())] {
        let (mut e, id) = with_base(cube());
        let op = add(&mut e, id, type_id, values.clone());
        let fx = effector_of(&e, op);
        let before = ok(&e, id);
        assert_ne!(before, cube(), "{type_id} at rest still deforms");
        place(&mut e, fx, pose());
        let turn = DQuat::from_rotation_z(30f64.to_radians());
        let want = expected(type_id, values, turn, pose().translation);
        for (p, w) in ok(&e, id).vertices.iter().zip(&want) {
            assert!(p.distance(*w) < 1e-9, "{type_id}: {p} want {w}");
        }
    }
}

/// DVM-09: the new effector is named after its deformer.
#[test]
fn new_effectors_are_named_after_their_deformer() {
    for (type_id, name) in [
        (BEND, "Bend Effector"),
        (TWIST, "Twist Effector"),
        (MAGNET, "Magnet Effector"),
    ] {
        let (mut e, id) = with_base(cube());
        let op = add(&mut e, id, type_id, json!({}));
        let fx = effector_of(&e, op);
        assert_eq!(e.scene.item(fx).unwrap().name, name);
    }
}

/// MFP-05: Magnet's points within Range of where the effector rests follow
/// its move; at rest nothing moves.
#[test]
fn magnet_pulls_the_points_near_its_rest_by_its_move() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, MAGNET, json!({ "range": 1. }));
    let fx = effector_of(&e, op);
    assert_eq!(ok(&e, id), cube());
    let corner = DVec3::splat(0.5);
    place(&mut e, fx, moved(corner));
    run(&mut e, "operandi.effector.setRest");
    assert_eq!(ok(&e, id), cube(), "at rest at the corner");
    place(&mut e, fx, moved(corner + DVec3::Y * 0.5));
    // Radius 1 reaches the corner fully; its neighbours are 1 m away.
    near(&ok(&e, id), |p| {
        if p.distance(corner) < 1e-9 {
            p + DVec3::Y * 0.5
        } else {
            p
        }
    });
}

#[test]
fn magnet_refuses_no_range() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, MAGNET, json!({ "range": 0. }));
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    assert!(matches!(
        r.statuses[0],
        operandi_core::mesh_stack::OpStatus::Failed(_)
    ));
}

fn the_effector(e: &Editor, id: u64) -> u64 {
    let ops = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops;
    effector_of(
        e,
        OpRef {
            item: id,
            op: ops[0].id,
        },
    )
}

/// MFP-05: old Bend and Twist steps (version 2, with a Center) open with an
/// effector item at their Center and deform the same.
#[test]
fn old_bend_and_twist_open_with_their_effector_at_the_center() {
    let center = DVec3::new(0.2, -0.5, 0.1);
    let at = json!({ "centerX": center.x, "centerY": center.y, "centerZ": center.z });
    let mut b = json!({ "axis": 1, "angle": std::f64::consts::FRAC_PI_2, "useLength": true,
        "length": 1., "radius": 1., "strength": 1. });
    let mut t = json!({ "axis": 1, "twistPerUnit": std::f64::consts::FRAC_PI_4,
        "taperPerUnit": 0.2, "spiralAmount": 0., "spiralRadius": 1., "spiralDecay": false,
        "strength": 1. });
    for v in [&mut b, &mut t] {
        v.as_object_mut()
            .unwrap()
            .extend(at.as_object().unwrap().clone());
    }
    for (type_id, values, now) in [(BEND, b, bend()), (TWIST, t, twist())] {
        let (bytes, id) = old_scene_at(type_id, 2, values);
        let e = opened(&bytes);
        let fx = the_effector(&e, id);
        let item = e.scene.item(fx).unwrap();
        assert!(item.is_effector());
        assert!((item.transform.translation - center).length() < 1e-9);
        let want = expected(type_id, now, DQuat::IDENTITY, center);
        for (p, w) in ok(&e, id).vertices.iter().zip(&want) {
            assert!(p.distance(*w) < 1e-9, "{type_id}: {p} want {w}");
        }
    }
}

/// MFP-05: an old Magnet step (Center, Offset, Radius) opens with its
/// effector resting at the Center and moved by the Offset.
#[test]
fn an_old_magnet_opens_with_its_effector_moved_by_the_offset() {
    let values = json!({ "centerX": 0.5, "centerY": 0.5, "centerZ": 0.5, "radius": 1.,
        "offsetX": 0., "offsetY": 0.5, "offsetZ": 0., "strength": 1. });
    let (bytes, id) = old_scene_at(MAGNET, 1, values);
    let e = opened(&bytes);
    let fx = the_effector(&e, id);
    let t = e.scene.item(fx).unwrap().transform.translation;
    assert!((t - DVec3::new(0.5, 1., 0.5)).length() < 1e-9, "{t}");
    let corner = DVec3::splat(0.5);
    near(&ok(&e, id), |p| {
        if p.distance(corner) < 1e-9 {
            p + DVec3::Y * 0.5
        } else {
            p
        }
    });
}

/// EFX-11's test bar: 2 m long, 0.5 m square, starting at the origin and
/// running along `axis` (0 X, 1 Y, 2 Z).
fn bar(axis: usize) -> Mesh {
    let mut m = cube();
    for p in &mut m.vertices {
        let mut q = *p * 0.5;
        q[axis] = p[axis] * 2. + 1.;
        *p = q;
    }
    m
}

/// The centre of the bar's far end after the stack: the mean of the
/// points that started there.
fn far_end(e: &Editor, id: u64, axis: usize) -> DVec3 {
    let ends: Vec<DVec3> = ok(e, id)
        .vertices
        .iter()
        .zip(&bar(axis).vertices)
        .filter(|(_, was)| (was[axis] - 2.).abs() < 1e-9)
        .map(|(p, _)| *p)
        .collect();
    ends.iter().sum::<DVec3>() / ends.len() as f64
}

/// EFX-10/11, measured: the far end of a bent 2 m bar.
#[test]
#[allow(clippy::approx_constant)] // the measured numbers, as measured
fn bend_curls_the_measured_way_by_the_measured_amount() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let cases = [
        // Axis Y curls to +Z; Length 1 puts the first metre on the arc.
        (
            1,
            json!({ "axis": 1, "angle": quarter, "length": 1. }),
            DVec3::new(0., 0.6366, 1.6366),
        ),
        (
            1,
            json!({ "axis": 1, "angle": quarter, "length": 2. }),
            DVec3::new(0., 1.2732, 1.2732),
        ),
        (
            1,
            json!({ "axis": 1, "angle": quarter, "useLength": false, "radius": 0.5 }),
            DVec3::new(0., 0.5, 1.7146),
        ),
        // A negative Angle curls the other way.
        (
            1,
            json!({ "axis": 1, "angle": -quarter, "length": 1. }),
            DVec3::new(0., 0.6366, -1.6366),
        ),
        // Axis X curls to +Y, Axis Z to +X.
        (
            0,
            json!({ "axis": 0, "angle": quarter, "length": 1. }),
            DVec3::new(0.6366, 1.6366, 0.),
        ),
        (
            2,
            json!({ "axis": 2, "angle": quarter, "length": 1. }),
            DVec3::new(1.6366, 0., 0.6366),
        ),
    ];
    for (axis, values, want) in cases {
        let (mut e, id) = with_base(bar(axis));
        add(&mut e, id, BEND, values.clone());
        let got = far_end(&e, id, axis);
        assert!(got.distance(want) < 1e-4, "{values}: {got}, want {want}");
    }
}

/// EFX-11, measured: the bend starts at the effector and turns with it.
#[test]
#[allow(clippy::approx_constant)] // the measured numbers, as measured
fn bend_starts_at_its_effector_and_turns_with_it() {
    let values = json!({ "axis": 1, "angle": std::f64::consts::FRAC_PI_2, "length": 1. });
    let (mut e, id) = with_base(bar(1));
    let op = add(&mut e, id, BEND, values.clone());
    let fx = effector_of(&e, op);
    place(&mut e, fx, moved(DVec3::Y));
    let got = far_end(&e, id, 1);
    assert!(got.distance(DVec3::new(0., 1.6366, 0.6366)) < 1e-4, "{got}");
    // The bottom half is below the effector: unchanged.
    for (p, was) in ok(&e, id).vertices.iter().zip(&bar(1).vertices) {
        if was.y < 1e-9 {
            assert!(p.distance(*was) < 1e-9);
        }
    }
    place(
        &mut e,
        fx,
        Transform {
            rotation: DVec3::new(0., std::f64::consts::FRAC_PI_2, 0.),
            ..Default::default()
        },
    );
    let got = far_end(&e, id, 1);
    assert!(got.distance(DVec3::new(1.6366, 0.6366, 0.)) < 1e-4, "{got}");
}
