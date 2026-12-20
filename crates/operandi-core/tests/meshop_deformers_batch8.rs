//! Deformer steps in the Mesh Stack (batch 8): Bend and Twist move points
//! only, by Strength (DI-09, DI-10 rows).
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use glam::{DQuat, DVec3};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::*;
use serde_json::{Value, json};

/// A 0.2 x 2 x 0.2 column standing on the origin.
fn column() -> Mesh {
    let mut m = cube();
    for p in &mut m.vertices {
        *p = DVec3::new(p.x * 0.2, p.y * 2. + 1., p.z * 0.2);
    }
    m
}

fn fails(base: Mesh, id: &str, values: Value) {
    let (mut e, item) = with_base(base.clone());
    add(&mut e, item, id, values);
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    assert!(matches!(r.statuses[0], OpStatus::Failed(_)), "{id}");
}

#[test]
fn bend_curls_along_its_axis_and_keeps_the_points() {
    let c = column();
    let (mut e, id) = with_base(c.clone());
    add(
        &mut e,
        id,
        "deform.bend.item",
        json!({ "angle": std::f64::consts::FRAC_PI_2, "length": 2. }),
    );
    let m = ok(&e, id);
    assert_eq!(m.faces, c.faces, "topology stays");
    // The base stays; the top turns 90° over the Length, so it comes down.
    for (p, was) in m.vertices.iter().zip(&c.vertices) {
        if was.y < 1e-9 {
            assert!(p.distance(*was) < 1e-9);
        } else {
            assert!(p.y < 2. - 1e-3, "the top comes down: {p}");
        }
    }
}

#[test]
fn a_new_bend_or_twist_changes_nothing() {
    for id in ["deform.bend.item", "deform.twist.item"] {
        let (mut e, item) = with_base(column());
        add(&mut e, item, id, json!({}));
        assert_eq!(ok(&e, item).vertices, column().vertices, "{id}");
    }
}

#[test]
fn twist_turns_by_distance_along_the_axis() {
    let c = column();
    let (mut e, id) = with_base(c.clone());
    add(
        &mut e,
        id,
        "deform.twist.item",
        json!({ "twistPerUnit": std::f64::consts::FRAC_PI_4 }),
    );
    let m = ok(&e, id);
    let turn = DQuat::from_axis_angle(DVec3::Y, std::f64::consts::FRAC_PI_2);
    for (p, was) in m.vertices.iter().zip(&c.vertices) {
        let want = if was.y > 1. { turn * *was } else { *was };
        assert!(p.distance(want) < 1e-9, "{p} vs {want}");
    }
}

#[test]
fn twist_tapers_and_spirals() {
    let c = column();
    let (mut e, id) = with_base(c.clone());
    add(
        &mut e,
        id,
        "deform.twist.item",
        json!({ "taperPerUnit": -0.25 }),
    );
    let m = ok(&e, id);
    for (p, was) in m.vertices.iter().zip(&c.vertices) {
        // Half as wide at the top (y = 2), as wide at the base.
        let k = 1. - 0.25 * was.y;
        let want = DVec3::new(was.x * k, was.y, was.z * k);
        assert!(p.distance(want) < 1e-9, "{p} vs {want}");
    }
    // The spiral turns points by their distance from the axis.
    let (mut e, id) = with_base(c.clone());
    add(
        &mut e,
        id,
        "deform.twist.item",
        json!({ "spiralAmount": 1.0, "spiralRadius": 0.5 }),
    );
    let m = ok(&e, id);
    for (p, was) in m.vertices.iter().zip(&c.vertices) {
        let d = DVec3::new(was.x, 0., was.z).length();
        let want = DQuat::from_rotation_y(d / 0.5) * *was;
        assert!(p.distance(want) < 1e-9, "{p} vs {want}");
    }
}

#[test]
fn strength_scales_the_move() {
    let c = column();
    let values = json!({ "twistPerUnit": std::f64::consts::FRAC_PI_4 });
    let full = {
        let (mut e, id) = with_base(c.clone());
        add(&mut e, id, "deform.twist.item", values.clone());
        ok(&e, id)
    };
    let (mut e, id) = with_base(c.clone());
    let op = add(&mut e, id, "deform.twist.item", values);
    e.dispatch(Command::MeshOpSet {
        op,
        values: json!({ "strength": 0.5 }).as_object().unwrap().clone(),
    })
    .unwrap();
    let half = ok(&e, id);
    for ((h, f), was) in half.vertices.iter().zip(&full.vertices).zip(&c.vertices) {
        assert!(h.distance(was.lerp(*f, 0.5)) < 1e-9);
    }
}

#[test]
fn deformers_reject_bad_values() {
    fails(
        column(),
        "deform.bend.item",
        json!({ "axis": 3, "angle": 1. }),
    );
    fails(column(), "deform.bend.item", json!({ "length": 0. }));
    fails(
        column(),
        "deform.bend.item",
        json!({ "useLength": false, "radius": 0. }),
    );
    fails(column(), "deform.twist.item", json!({ "spiralRadius": 0. }));
    fails(column(), "deform.twist.item", json!({ "axis": 5 }));
}
