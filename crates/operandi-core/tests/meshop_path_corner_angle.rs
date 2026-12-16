//! Corner Scale (Pen Clone, Pen Extrude) and Curve Extrude's Angle, from the measured cases (research path_penextrude_corner_*,
//! path_penclone_corner_*, path_curveextrude_*).
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;

/// A 0.2 m square in the XZ plane at the origin, facing +Y.
fn square() -> Mesh {
    let h = 0.1;
    let mut m = Mesh {
        vertices: vec![
            DVec3::new(-h, 0., -h),
            DVec3::new(-h, 0., h),
            DVec3::new(h, 0., h),
            DVec3::new(h, 0., -h),
        ],
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    m
}
fn run(base: Mesh, id: &str, values: serde_json::Value) -> Mesh {
    let (mut e, item) = with_base(base);
    add(&mut e, item, id, values);
    ok(&e, item)
}
fn has_point(m: &Mesh, x: f64, y: f64) -> bool {
    m.vertices
        .iter()
        .any(|p| (p.x - x).abs() < 1e-3 && (p.y - y).abs() < 1e-3)
}
/// The L path: up 1 m, then 1 m along +X (a 90° corner at (0, 1)).
fn l_path() -> serde_json::Value {
    json!([[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]])
}

#[test]
fn pen_extrude_corner_scale_miters_or_pinches() {
    let on = run(
        square(),
        "curve.extrude.item",
        json!({ "type": 3, "points": l_path() }),
    );
    assert!(
        has_point(&on, 0.1, 0.9) && has_point(&on, -0.1, 1.1),
        "miter"
    );
    let off = run(
        square(),
        "curve.extrude.item",
        json!({ "type": 3, "points": l_path(), "corner": false }),
    );
    assert!(
        has_point(&off, 0.0707, 0.9293) && has_point(&off, -0.0707, 1.0707),
        "pinch"
    );
}

#[test]
fn pen_clone_corner_scale_stretches_the_corner_copy() {
    let cube = operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(0.2)).unwrap();
    let across = DVec3::new(1., -1., 0.).normalize();
    let half_width = |corner: bool| {
        let m = run(
            cube.clone(),
            "pen.clone.item",
            json!({ "points": l_path(), "scalePivot": 0, "corner": corner }),
        );
        let corner_copy = &m.vertices[8..16];
        let d: Vec<f64> = corner_copy
            .iter()
            .map(|p| (*p - DVec3::Y).dot(across))
            .collect();
        let end_copy = &m.vertices[16..24];
        let e: Vec<f64> = end_copy.iter().map(|p| p.y - 1.).collect();
        let spread = |v: &[f64]| {
            (v.iter().copied().fold(f64::MIN, f64::max)
                - v.iter().copied().fold(f64::MAX, f64::min))
                / 2.
        };
        (spread(&d), spread(&e))
    };
    let (on, end_on) = half_width(true);
    let (off, end_off) = half_width(false);
    assert!((on - 0.1414).abs() < 1e-3, "on {on}");
    assert!((off - 0.1).abs() < 1e-3, "off {off}");
    assert!(
        (end_on - 0.1).abs() < 1e-6 && (end_off - 0.1).abs() < 1e-6,
        "ends unchanged"
    );
}

/// The straight 2 m path up +Y, 4 steps.
fn straight(extra: serde_json::Value) -> Mesh {
    let mut v = json!({ "points": [[0.0, 0.0, 0.0], [0.0, 2.0, 0.0]], "number": 4, "auto": false });
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    run(square(), "curve.extrude.item", v)
}
#[test]
fn curve_extrude_angle_turns_the_profile_about_the_path() {
    let m = straight(json!({ "angle": 45f64.to_radians() }));
    assert!(
        m.vertices
            .iter()
            .any(|p| (p.x - 0.1414).abs() < 1e-3 && p.z.abs() < 1e-3 && p.y > 1.),
        "corner (0.1, 0.1) turned to (0.1414, 0)"
    );
}
