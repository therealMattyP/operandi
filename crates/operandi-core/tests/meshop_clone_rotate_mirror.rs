//! Array Rotate Y/Z and Mirror Three Points / Axis Angle, from the
//! measured cases (research cf_rot_mirror_all.json).
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;

fn run(id: &str, values: serde_json::Value) -> Mesh {
    let (mut e, item) = with_base(cube());
    add(&mut e, item, id, values);
    ok(&e, item)
}
/// The bounding box of cube copy `k` (0 = the source).
fn copy_box(m: &Mesh, k: usize) -> (DVec3, DVec3) {
    let points = &m.vertices[8 * k..8 * k + 8];
    let lo = points.iter().fold(DVec3::INFINITY, |a, p| a.min(*p));
    let hi = points.iter().fold(DVec3::NEG_INFINITY, |a, p| a.max(*p));
    (lo, hi)
}
fn near(a: DVec3, b: DVec3) -> bool {
    (a - b).abs().max_element() < 1e-3
}

/// Unit cube, 4 cells, Offset X 2, Rotate Z 15°: every copy turns by the
/// same 15°, the source not at all; Center keeps the centres, Bottom
/// turns each copy about its bottom-face centre.
#[test]
fn array_rotate_turns_every_copy_alike_about_the_pivot() {
    let fifteen = 15f64.to_radians();
    let width = fifteen.cos() + fifteen.sin();
    for (pivot, offset) in [(0, DVec3::ZERO), (2, DVec3::new(-0.129, -0.017, 0.))] {
        let m = run(
            "array.clone.item",
            json!({ "numX": 4, "numY": 1, "numZ": 1, "offX": 2.0, "angB": fifteen,
                    "scalePivot": pivot }),
        );
        let (lo, hi) = copy_box(&m, 0);
        assert!(near(hi - lo, DVec3::ONE), "source unturned");
        for k in 1..4 {
            let (lo, hi) = copy_box(&m, k);
            assert!(((hi - lo).x - width).abs() < 1e-9, "same turn on copy {k}");
            let want = DVec3::new(2. * k as f64, 0., 0.) + offset;
            assert!(
                near((lo + hi) / 2., want),
                "pivot {pivot} copy {k}: {:?}",
                (lo + hi) / 2.
            );
        }
    }
    // Rotate Y turns about Y: the box widens in X and Z, not Y.
    let m = run(
        "array.clone.item",
        json!({ "numX": 2, "numY": 1, "numZ": 1, "offX": 2.0, "angH": fifteen,
                "scalePivot": 0 }),
    );
    let (lo, hi) = copy_box(&m, 1);
    assert!(near(hi - lo, DVec3::new(width, 1., width)));
}

/// Three Points: the plane through Center, Left and Up as points.
#[test]
fn mirror_three_points_reflects_across_the_plane_through_them() {
    let at = |left: [f64; 3], up: [f64; 3]| {
        let m = run(
            "mirror.clone.item",
            json!({ "frot": 2, "cenX": 2.0, "cenY": 0.0, "cenZ": 0.0, "merge": false,
                    "leftX": left[0], "leftY": left[1], "leftZ": left[2],
                    "upX": up[0], "upY": up[1], "upZ": up[2] }),
        );
        let (lo, hi) = copy_box(&m, 1);
        (lo + hi) / 2.
    };
    assert!(near(at([2., 1., 0.], [2., 0., 1.]), DVec3::new(4., 0., 0.)));
    assert!(near(
        at([3., 1., 0.], [2., 0., 1.]),
        DVec3::new(2., -2., 0.)
    ));
    let defaults = at([0., 1., 0.], [0., 0., 1.]);
    assert!(
        near(defaults, DVec3::new(0.444, 0.889, 0.889)),
        "{defaults:?}"
    );
}

/// Axis X, Center X 2, Angle 30°: the X plane turned +30° about Y.
#[test]
fn mirror_axis_angle_turns_the_plane_about_y() {
    let m = run(
        "mirror.clone.item",
        json!({ "cenX": 2.0, "angle": 30f64.to_radians(), "merge": false }),
    );
    let (lo, hi) = copy_box(&m, 1);
    assert!(
        near((lo + hi) / 2., DVec3::new(3., 0., -1.732)),
        "{:?}",
        (lo + hi) / 2.
    );
}

/// GitHub #2212: the Mirror mesh operation at its defaults on a closed cube
/// centred on the plane gave 8 points and no polygons.
#[test]
fn mirror_at_its_defaults_keeps_a_closed_symmetric_mesh() {
    let source = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let (mut e, item) = with_base(source.clone());
    add(&mut e, item, "mirror.clone.item", json!({}));
    let m = ok(&e, item);
    assert_eq!(m.faces, source.faces);
    assert_eq!(m.vertices.len(), 8);
}
