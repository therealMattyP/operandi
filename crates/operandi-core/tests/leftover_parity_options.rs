//! Parity batch 6 (leftovers-parity-2026-12-03): Flip Plane on the Cone
//! and Ellipsoid (LO-02) and the Ellipsoid's Hole Size (LO-03) are stored
//! and change nothing in typed creation or in their Mesh Stack ops. Text Split / Output Type and the Extrude Width
//! default have their own tests (meshop_text.rs, text_outlines.rs,
//! vertex_tool_options_clean_spec.rs).
use crate::mesh_stack_tools::{add, ok, with_base};
use operandi_core::*;
use serde_json::json;

#[test]
fn cone_flip_plane_is_stored_and_changes_nothing() {
    let plain = ConeParameters::default();
    assert!(!plain.flip_plane);
    let flipped = ConeParameters {
        flip_plane: true,
        ..plain.clone()
    };
    assert_eq!(
        cone_geometry(&flipped).unwrap(),
        cone_geometry(&plain).unwrap()
    );
}

#[test]
fn ellipsoid_flip_plane_and_hole_size_are_stored_and_change_nothing() {
    let plain = EllipsoidParameters::default();
    assert!(!plain.flip_plane);
    assert_eq!(plain.hole_size, 2.);
    let base = ellipsoid_geometry(&plain).unwrap();
    // As measured: Hole Size 1, 2 and 4 give identical ellipsoids.
    for hole_size in [1., 2., 4.] {
        let p = EllipsoidParameters {
            flip_plane: true,
            hole_size,
            ..plain.clone()
        };
        assert_eq!(
            ellipsoid_geometry(&p).unwrap(),
            base,
            "Hole Size {hole_size}"
        );
    }
    let bad = EllipsoidParameters {
        hole_size: f64::NAN,
        ..plain
    };
    assert!(ellipsoid_geometry(&bad).is_err());
}

#[test]
fn mesh_stack_ops_take_the_new_options() {
    // The ops take the rows, and they change nothing there either.
    for (op, values) in [
        ("prim.ellipsoid.item", json!({ "flip": true, "hole": 4.0 })),
        ("prim.cone.item", json!({ "flip": true })),
    ] {
        let (mut e, id) = with_base(Mesh::default());
        add(&mut e, id, op, values);
        let with = ok(&e, id);
        let (mut e, id) = with_base(Mesh::default());
        add(&mut e, id, op, json!({}));
        assert_eq!(ok(&e, id), with, "{op}");
    }
}
