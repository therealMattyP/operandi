//! Deformer steps in the Mesh Stack (batch 10): Transform Effector and
//! Rotation Effector. The effectors move by their effector item (MFP-07/08;
//! effector_items.rs has the item's own tests, effector_procedural.rs
//! Magnet's).
use crate::mesh_stack_tools::{add, add_effector, cube, ok, with_base};
use glam::{DQuat, DVec3};
use operandi_core::*;
use serde_json::{Value, json};

fn run(id: &str, values: Value) -> Mesh {
    let (mut e, item) = with_base(cube());
    if id.starts_with("deform.transform") || id.starts_with("deform.rotate") {
        add_effector(&mut e, item, id, values);
    } else {
        add(&mut e, item, id, values);
    }
    ok(&e, item)
}

#[test]
fn a_new_transform_effector_changes_nothing() {
    let (mut e, item) = with_base(cube());
    add(&mut e, item, "deform.transform.item", json!({}));
    add(&mut e, item, "deform.rotate.item", json!({}));
    assert_eq!(ok(&e, item), cube());
}

#[test]
fn transform_effector_scales_turns_then_moves_about_its_center() {
    let m = run(
        "deform.transform.item",
        json!({
            "centerY": 0.5, "posX": 1., "rotZ": std::f64::consts::FRAC_PI_2,
            "sclX": 2., "strength": 1.,
        }),
    );
    let c = DVec3::new(0., 0.5, 0.);
    let turn = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
    for (p, was) in m.vertices.iter().zip(&cube().vertices) {
        let want = c + turn * ((*was - c) * DVec3::new(2., 1., 1.)) + DVec3::X;
        assert!(p.distance(want) < 1e-9);
    }
}

#[test]
fn rotation_effector_turns_about_its_axis() {
    let m = run("deform.rotate.item", json!({ "axis": 0 }));
    let turn = DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2);
    for (p, was) in m.vertices.iter().zip(&cube().vertices) {
        assert!(p.distance(turn * *was) < 1e-9);
    }
}
