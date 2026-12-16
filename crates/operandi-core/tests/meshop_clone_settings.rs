//! The clone ops' missing settings (GAPS D, MPA-12; clone-family settings
//! list, research efb9744): the clone effector's rows on every clone op,
//! Array's Between / Jitter / Scale, Mirror's Mode and Angle. Rows nothing
//! backs (Source, curve-source rows) aren't kept (no unbacked settings).
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use operandi_core::meshop_types::op_def;
use operandi_core::*;
use serde_json::json;

fn run(id: &str, values: serde_json::Value) -> Mesh {
    let (mut e, item) = with_base(cube());
    add(&mut e, item, id, values);
    ok(&e, item)
}
fn lowest_y(m: &Mesh, from: usize) -> f64 {
    m.vertices[from..]
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
}

/// Every clone op saves Vertex Only; the ops that scale their copies also
/// save Scale Pivot. Nothing unbacked is saved.
#[test]
fn every_clone_op_saves_the_effector_rows() {
    for id in [
        "array.clone.item",
        "linear.clone.item",
        "mirror.clone.item",
        "radial.array.item",
        "scatter.clone.item",
    ] {
        let d = op_def(id).unwrap().defaults();
        assert_eq!(d["vertexOnly"], json!(false), "{id}");
        let scales = !matches!(id, "mirror.clone.item" | "radial.array.item");
        assert_eq!(
            d.get("scalePivot").cloned(),
            scales.then(|| json!(2)),
            "{id}: Bottom"
        );
        for key in ["replace", "flip"] {
            assert!(d.get(key).is_some(), "{id} has {key}");
        }
        for key in ["source", "sourceIndex", "tolerance", "offsetx", "reversex"] {
            assert!(d.get(key).is_none(), "{id}: no {key}");
        }
    }
}

/// A scene saved before the rows existed opens with Scale Pivot Center,
/// so its copies stay where they were.
#[test]
fn old_clone_values_keep_their_old_result() {
    let old = json!({ "num": 1, "offX": 2.0, "sclX": 0.5, "sclY": 0.5, "sclZ": 0.5,
        "angP": 0.0, "angH": 0.0, "angB": 0.0, "offY": 0.0, "offZ": 0.0,
        "between": false, "independent": false, "replace": false, "flip": false,
        "merge": false, "dist": 0.0 });
    let read = op_def("linear.clone.item").unwrap().read(1, &old).unwrap();
    assert_eq!(read["scalePivot"], json!(0));
    let m = run("linear.clone.item", read);
    // Half size about its own centre: the copy's bottom is at -0.25.
    assert!((lowest_y(&m, 8) + 0.25).abs() < 1e-9);
}

/// Scale Pivot Bottom (the new default) keeps a scaled copy standing on
/// the source's floor; Center shrinks it towards its middle.
#[test]
fn scale_pivot_bottom_keeps_copies_on_the_floor() {
    let half = |pivot: u32| {
        run(
            "linear.clone.item",
            json!({ "num": 1, "offX": 2.0, "offY": 0.0, "sclX": 0.5, "sclY": 0.5,
                    "sclZ": 0.5, "scalePivot": pivot }),
        )
    };
    assert!((lowest_y(&half(2), 8) + 0.5).abs() < 1e-9, "Bottom");
    assert!(
        (lowest_y(&half(0), 8) + 0.25).abs() < 1e-9,
        "Center {}",
        lowest_y(&half(0), 8)
    );
    let top = half(1);
    let highest = top.vertices[8..]
        .iter()
        .map(|p| p.y)
        .fold(f64::MIN, f64::max);
    assert!((highest - 0.5).abs() < 1e-9, "Top");
}

/// Vertex Only: the copies' points are added, their polygons aren't.
#[test]
fn vertex_only_adds_points_and_no_polygons() {
    for (id, values) in [
        (
            "array.clone.item",
            json!({ "numX": 3, "numY": 1, "numZ": 1, "offX": 2.0 }),
        ),
        ("linear.clone.item", json!({ "num": 2, "offX": 2.0 })),
        ("mirror.clone.item", json!({ "cenX": 1.0, "merge": false })),
        ("radial.array.item", json!({ "cenX": 2.0 })),
        (
            "scatter.clone.item",
            json!({ "number": 4, "sizeX": 5.0, "sizeZ": 5.0 }),
        ),
    ] {
        let mut v = values.clone();
        let plain = run(id, values);
        v["vertexOnly"] = json!(true);
        let points = run(id, v);
        assert_eq!(points.faces.len(), 6, "{id}: only the source's polygons");
        assert_eq!(
            points.vertices.len(),
            plain.vertices.len(),
            "{id}: every copy's points"
        );
    }
}

/// Array's Replace Source and Invert Polygons (new on Array and Mirror).
#[test]
fn array_and_mirror_replace_and_invert() {
    let m = run(
        "array.clone.item",
        json!({ "numX": 3, "numY": 1, "numZ": 1, "offX": 2.0, "replace": true }),
    );
    assert_eq!(m.faces.len(), 18, "three cells, the source replaced");
    let mirrored = run(
        "mirror.clone.item",
        json!({ "cenX": 1.0, "merge": false, "replace": true }),
    );
    assert_eq!(mirrored.faces.len(), 6);
    assert!(
        mirrored.vertices.iter().all(|p| p.x > 1.4),
        "only the mirror image"
    );
    let plain = run("linear.clone.item", json!({ "num": 1, "offX": 2.0 }));
    let flipped = run(
        "linear.clone.item",
        json!({ "num": 1, "offX": 2.0, "flip": true }),
    );
    let corners = |m: &Mesh| m.faces[6].vertices.clone();
    let mut reversed = corners(&flipped);
    reversed.reverse();
    assert_ne!(corners(&plain), corners(&flipped));
    assert_eq!(
        reversed.iter().collect::<std::collections::BTreeSet<_>>(),
        corners(&plain).iter().collect()
    );
}

/// Array's Between spreads the cells over Offset; its saved Scale applies
/// to every copy; Jitter shifts copies.
#[test]
fn array_between_scale_and_jitter() {
    let spread = run(
        "array.clone.item",
        json!({ "numX": 3, "numY": 1, "numZ": 1, "offX": 4.0, "between": true }),
    );
    let max_x = spread.vertices.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!((max_x - 4.5).abs() < 1e-9, "last cell at x = 4");
    let small = run(
        "array.clone.item",
        json!({ "numX": 2, "numY": 1, "numZ": 1, "offX": 2.0,
                "sclX": 0.5, "sclY": 0.5, "sclZ": 0.5, "scalePivot": 0 }),
    );
    let width = |m: &Mesh| {
        let xs = m.vertices[8..].iter().map(|p| p.x);
        xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min)
    };
    assert!((width(&small) - 0.5).abs() < 1e-9);
    let shaken = run(
        "array.clone.item",
        json!({ "numX": 2, "numY": 1, "numZ": 1, "offX": 2.0, "jitY": 0.3 }),
    );
    let plain = run(
        "array.clone.item",
        json!({ "numX": 2, "numY": 1, "numZ": 1, "offX": 2.0 }),
    );
    assert_ne!(shaken, plain);
    let array = op_def("array.clone.item").unwrap().defaults();
    assert!(
        array.get("angP").is_none(),
        "Array Rotate not built (MFP-Q9b)"
    );
    assert!((lowest_y(&shaken, 8) + 0.5).abs() <= 0.3 + 1e-9);
}

/// Mirror's Mode: Free Rotation with the default Left/Up is the X plane;
/// Angle tilts the plane.
#[test]
fn mirror_mode_and_angle() {
    let axis = run("mirror.clone.item", json!({ "cenX": 1.0, "merge": false }));
    let free = run(
        "mirror.clone.item",
        json!({ "cenX": 1.0, "merge": false, "frot": 1 }),
    );
    assert_eq!(axis, free);

    let tilted = run(
        "mirror.clone.item",
        json!({ "cenX": 1.0, "merge": false, "angle": 0.3 }),
    );
    assert_ne!(axis, tilted);
    // Free Rotation: the plane through Center facing Left × Up; Angle is
    // ignored (measured, research cf_mir_frot_*.json).
    let free_tilted = run(
        "mirror.clone.item",
        json!({ "cenX": 1.0, "merge": false, "frot": 1, "angle": 0.5 }),
    );
    assert_eq!(free, free_tilted);
    let diagonal = run(
        "mirror.clone.item",
        json!({ "cenX": 2.0, "merge": false, "frot": 1,
                "leftX": 1.0, "leftY": 1.0, "leftZ": 0.0, "upX": 0.0, "upY": 0.0, "upZ": 1.0 }),
    );
    let copy = &diagonal.vertices[8..];
    let middle = copy.iter().fold(glam::DVec3::ZERO, |a, p| a + *p) / copy.len() as f64;
    assert!(
        (middle - glam::DVec3::new(2., -2., 0.)).length() < 1e-9,
        "{middle:?}"
    );
    // Mode 3 doesn't exist: refused, the scene unchanged.
    let (mut e, item) = with_base(cube());
    let op = add(&mut e, item, "mirror.clone.item", json!({}));
    let values = json!({ "frot": 3 }).as_object().unwrap().clone();
    let set = e.dispatch(Command::MeshOpSet { op, values });
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    assert!(set.is_err() || r.statuses.iter().any(|s| *s != mesh_stack::OpStatus::Ok));
}

/// The new rows save and reopen.
#[test]
fn clone_settings_save_and_reopen() {
    let (mut e, item) = with_base(cube());
    add(
        &mut e,
        item,
        "array.clone.item",
        json!({ "numX": 2, "offX": 2.0, "vertexOnly": true, "scalePivot": 4,
                "jitX": 0.25, "between": true }),
    );
    let before = ok(&e, item);
    let reopened = Editor {
        scene: persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap(),
        ..Default::default()
    };
    assert_eq!(ok(&reopened, item), before);
    let stack = reopened
        .scene
        .item(item)
        .unwrap()
        .mesh_stack
        .clone()
        .unwrap();
    let v = stack.ops[0].kind.values();
    assert_eq!(v["scalePivot"], json!(4));
    assert_eq!(v["vertexOnly"], json!(true));
}

/// The measured Scale Pivot case (research cf_scalepivot_all.json): Array
/// of a unit cube, 3 cells, Offset X 2, Scale 0.5. Each pivot keeps that
/// face of the copy's unscaled box fixed; Front = −Z, Back = +Z. Every
/// copy has the same scale and the source isn't scaled.
#[test]
fn array_scale_pivot_matches_the_measured_case() {
    let cases: [(u32, [f64; 3]); 7] = [
        (0, [0., 0., 0.]),
        (1, [0., 0.25, 0.]),
        (2, [0., -0.25, 0.]),
        (3, [-0.25, 0., 0.]),
        (4, [0.25, 0., 0.]),
        (5, [0., 0., -0.25]),
        (6, [0., 0., 0.25]),
    ];
    for (pivot, shift) in cases {
        let m = run(
            "array.clone.item",
            json!({ "numX": 3, "numY": 1, "numZ": 1, "offX": 2.0,
                    "sclX": 0.5, "sclY": 0.5, "sclZ": 0.5, "scalePivot": pivot }),
        );
        assert_eq!(m.vertices.len(), 24);
        let source = &m.vertices[..8];
        assert!(
            source.iter().all(|p| p.abs().max_element() == 0.5),
            "source unscaled"
        );
        for (k, cell_x) in [(1, 2.), (2, 4.)] {
            let copy = &m.vertices[8 * k..8 * k + 8];
            let lo = copy.iter().fold(glam::DVec3::INFINITY, |a, p| a.min(*p));
            let hi = copy
                .iter()
                .fold(glam::DVec3::NEG_INFINITY, |a, p| a.max(*p));
            assert!(((hi - lo) - glam::DVec3::splat(0.5)).abs().max_element() < 1e-9);
            let want = glam::DVec3::new(cell_x, 0., 0.) + glam::DVec3::from_array(shift);
            assert!(
                ((lo + hi) / 2. - want).abs().max_element() < 1e-9,
                "pivot {pivot} copy {k}: {:?}",
                (lo + hi) / 2.
            );
        }
    }
}
