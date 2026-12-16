//! Freeze as a Mesh Stack op (`freeze.meshop.item`; meshops full pass
//! 2026-12-16, CATALOGUE "Freeze").
use crate::mesh_stack_tools::{add, cube, direct, ok, only, with_base};
use operandi_core::Command;
use operandi_core::PolygonRepresentation as Rep;
use operandi_core::curves::CurveKind;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::{Face, Mesh};
use serde_json::json;

const FREEZE: &str = "freeze.meshop.item";

fn smooth_cube() -> Mesh {
    let mut m = cube();
    m.attributes.representations = vec![Rep::Subdivs; 6];
    m
}
fn smooth_count(m: &Mesh) -> usize {
    m.attributes
        .representations
        .iter()
        .filter(|r| matches!(r, Rep::Subdivs | Rep::CatmullClark))
        .count()
}

#[test]
fn freeze_op_bakes_subdivision_like_the_direct_command() {
    let (mut e, id) = with_base(smooth_cube());
    add(&mut e, id, FREEZE, json!({}));
    let m = ok(&e, id);
    assert_eq!(smooth_count(&m), 0);
    // Level 2 (a new mesh's): every face becomes 16.
    assert_eq!(m.faces.len(), 6 * 16);
    let d = direct(
        smooth_cube(),
        &[],
        Command::Freeze(operandi_core::freeze::FreezeOptions::default()),
    );
    assert_eq!(m.faces.len(), d.faces.len());
    assert_eq!(m.vertices.len(), d.vertices.len());
}

#[test]
fn freeze_op_follows_the_item_subdivision_level() {
    let (mut e, id) = with_base(smooth_cube());
    let settings = operandi_core::subdivision::SubdivisionSettings {
        subdivision_level: 1,
        ..Default::default()
    };
    e.scene.item_mut(id).unwrap().subdivision = Some(settings);
    add(&mut e, id, FREEZE, json!({}));
    assert_eq!(ok(&e, id).faces.len(), 6 * 4);
}

#[test]
fn freeze_op_skips_kinds_that_are_off() {
    let (mut e, id) = with_base(smooth_cube());
    add(&mut e, id, FREEZE, json!({ "subdiv": false }));
    let m = ok(&e, id);
    assert_eq!(m.faces.len(), 6);
    assert_eq!(smooth_count(&m), 6);
}

#[test]
fn freeze_op_freezes_only_the_picked_polygons() {
    let (mut e, id) = with_base(smooth_cube());
    let op = add(&mut e, id, FREEZE, json!({}));
    only(&mut e, op, "0");
    let m = ok(&e, id);
    // One face frozen into 16; the other five stay smooth.
    assert_eq!(smooth_count(&m), 5);
    assert_eq!(m.faces.len(), 5 + 16);
}

#[test]
fn freeze_op_with_nothing_to_freeze_passes_the_mesh_on() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, FREEZE, json!({}));
    assert_eq!(ok(&e, id), cube());
}

fn one_curve() -> Mesh {
    let vertices = vec![
        glam::dvec3(0., 0., 0.),
        glam::dvec3(1., 1., 0.),
        glam::dvec3(2., 0., 0.),
        glam::dvec3(3., 1., 0.),
    ];
    let mut m = Mesh {
        vertices,
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    };
    m.attributes.representations = vec![Rep::Polyline {
        closed: false,
        curve: CurveKind::Curve {
            start_control: false,
            end_control: false,
        },
    }];
    m
}
fn has_curve(m: &Mesh) -> bool {
    m.attributes
        .representations
        .iter()
        .any(|r| matches!(r, Rep::Polyline { curve, .. } if !curve.is_line()))
}

#[test]
fn freeze_op_turns_curves_into_straight_lines_or_faces() {
    let (mut e, id) = with_base(one_curve());
    add(&mut e, id, FREEZE, json!({ "face": 1, "fixed": true }));
    let m = ok(&e, id);
    assert!(!has_curve(&m));
    assert!(m.vertices.len() > 4, "the curve was sampled");
    // Curves off: the curve stays.
    let (mut e, id) = with_base(one_curve());
    add(&mut e, id, FREEZE, json!({ "curve": false }));
    assert!(has_curve(&ok(&e, id)));
}

#[test]
fn freeze_op_refuses_an_unknown_curve_form() {
    let (mut e, id) = with_base(smooth_cube());
    let op = add(&mut e, id, FREEZE, json!({}));
    let set = e.dispatch(Command::MeshOpSet {
        op,
        values: json!({ "face": 7 }).as_object().unwrap().clone(),
    });
    let clean = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .is_some_and(|r| r.statuses.iter().all(|s| *s == OpStatus::Ok));
    assert!(set.is_err() || !clean, "Freeze Curves As 7 was taken");
}
