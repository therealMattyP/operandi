//! Vertex map ops in the Mesh Stack (batch 4): Create Vertex Map, Set
//! Weight, Flood Weight, Set RGB, Geodesic Weight, Set Seam, Set Vertex
//! Normals.
use crate::mesh_stack_tools::{add, cube, ok, only, with_base};
use glam::{DVec3, DVec4};
use operandi_core::*;
use serde_json::json;

#[test]
fn create_vertex_map_adds_an_empty_map() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "setvmap.create.item", json!({ "MapName": "W" }));
    let m = ok(&e, id);
    assert!(m.attributes.point_weights["W"].is_empty());
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "setvmap.create.item",
        json!({ "MapName": "C", "MapType": 3 }),
    );
    assert!(ok(&e, id).attributes.point_colors.contains_key("C"));
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "setvmap.create.item", json!({}));
    assert_eq!(ok(&e, id), cube(), "a blank name adds nothing");
}

#[test]
fn set_weight_sets_and_adds() {
    let (mut e, id) = with_base(cube());
    let op = add(
        &mut e,
        id,
        "setvmap.weight.item",
        json!({ "MapValue": 0.5 }),
    );
    only(&mut e, op, "0,1");
    let m = ok(&e, id);
    let w = &m.attributes.point_weights["Weight"];
    assert_eq!(w.len(), 2);
    assert_eq!(w[&0], 0.5);
    let (mut e, id) = with_base(m);
    add(
        &mut e,
        id,
        "setvmap.weight.item",
        json!({ "MapValue": 0.25, "Additive": true }),
    );
    let m = ok(&e, id);
    let w = &m.attributes.point_weights["Weight"];
    assert_eq!(w.len(), 8);
    assert_eq!(w[&0], 0.75);
    assert_eq!(w[&5], 0.25);
}

#[test]
fn flood_weight_fills_high_or_low() {
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "setvmap.flood.item",
        json!({ "MapName": "F", "HighOrLow": 1 }),
    );
    let m = ok(&e, id);
    assert_eq!(m.attributes.point_weights["F"].len(), 8);
    assert!(m.attributes.point_weights["F"].values().all(|&w| w == 0.));
}

#[test]
fn set_rgb_colours_the_points() {
    let (mut e, id) = with_base(cube());
    let op = add(
        &mut e,
        id,
        "setvmap.rgb.item",
        json!({ "MapValue_R": 1., "MapValue_A": 0.5 }),
    );
    only(&mut e, op, "3");
    let m = ok(&e, id);
    let c = &m.attributes.point_colors["Color"];
    assert_eq!(c.len(), 1);
    assert_eq!(c[&3], DVec4::new(1., 0., 0., 1.), "RGB keeps alpha at 1");
}

/// A strip of 20 quads along X, 0..10 m in 0.5 m steps (MFP-Q7's
/// measured case): point 2i is at (0.5 i, 0, 0), 2i+1 at (0.5 i, 0, 1).
fn strip() -> Mesh {
    let mut m = Mesh::default();
    for i in 0..=20 {
        let x = 0.5 * i as f64;
        m.vertices.push(DVec3::new(x, 0., 0.));
        m.vertices.push(DVec3::new(x, 0., 1.));
    }
    for i in 0..20u32 {
        m.faces.push(Face {
            vertices: vec![2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    m.validate().unwrap();
    m
}

/// A plain Locator at `at` (world = the mesh's own space here).
fn locator(e: &mut Editor, at: DVec3) -> u64 {
    let id = e.scene.add_locator().unwrap();
    e.scene.item_mut(id).unwrap().transform.translation = at;
    id
}

fn geodesic(e: &Editor, id: u64) -> Option<std::collections::BTreeMap<u32, f64>> {
    ok(e, id).attributes.point_weights.get("Geodesic").cloned()
}

/// Point at `x` m along the strip's z = 0 edge.
fn at_x(x: f64) -> u32 {
    (4. * x) as u32
}

/// Geodesic Weight with `values` and locators at `xs` (on the z = 0
/// edge, raised by `lift`): the map.
fn run(
    values: serde_json::Value,
    xs: &[f64],
    lift: f64,
) -> Option<std::collections::BTreeMap<u32, f64>> {
    let (mut e, id) = with_base(strip());
    let ls: Vec<u64> = xs
        .iter()
        .map(|&x| locator(&mut e, DVec3::new(x, lift, 0.)))
        .collect();
    let mut v = values;
    v["locators"] = json!(ls);
    add(&mut e, id, "pmodel.geodesic.mOp", v);
    geodesic(&e, id)
}

/// MFP-Q7: the start point is the mesh point nearest the locator, on it,
/// between points or off the surface alike; Normalize off gives metres,
/// on divides by the farthest; Invert is 1 - value. (Edge distances,
/// Advanced off, so the numbers are exact.)
#[test]
fn geodesic_weight_starts_at_the_point_nearest_its_locator() {
    let raw = json!({ "advanced": false, "normalize": false });
    for (x, lift) in [(2., 0.), (2.1, 0.), (2., 1.)] {
        let w = run(raw.clone(), &[x], lift).unwrap();
        assert_eq!(w[&at_x(2.)], 0., "x 2 is the start ({x}, {lift})");
        assert!((w[&at_x(8.)] - 6.).abs() < 1e-9, "raw metres");
    }
    let w = run(json!({ "advanced": false }), &[2.], 0.).unwrap();
    assert_eq!(w[&at_x(2.)], 0.);
    assert!((w.values().cloned().fold(0., f64::max) - 1.).abs() < 1e-12);
    let w = run(json!({ "advanced": false, "invert": true }), &[2.], 0.).unwrap();
    assert_eq!(w[&at_x(2.)], 1.);
}

/// MFP-Q7: several locators: each point's distance to its nearest start.
#[test]
fn geodesic_weight_takes_the_nearest_of_several_locators() {
    let w = run(
        json!({ "advanced": false, "normalize": false }),
        &[2., 8.],
        0.,
    )
    .unwrap();
    assert_eq!(w[&at_x(2.)], 0.);
    assert_eq!(w[&at_x(8.)], 0.);
    assert!((w[&at_x(5.)] - 3.).abs() < 1e-9, "the midpoint");
    assert!((w[&at_x(10.)] - 2.).abs() < 1e-9);
    assert!((w[&at_x(0.)] - 2.).abs() < 1e-9);
    // The heat solver (default): 0 at the starts, about 1 at x 5.
    let w = run(json!({}), &[2., 8.], 0.).unwrap();
    assert!(w[&at_x(2.)] < 0.05 && w[&at_x(8.)] < 0.05);
    assert!(w[&at_x(5.)] > 0.9, "{}", w[&at_x(5.)]);
    // Not matched yet (MFP-Q7 note): the reference reads about 0.70 at
    // x 10 and 0.64 at x 0; this solver gives about 0.55 and 0.67.
    for x in [0., 10.] {
        assert!((0.4..0.8).contains(&w[&at_x(x)]), "x {x}: {}", w[&at_x(x)]);
    }
}

/// MFP-Q7: no locator, or Triangulate Mesh off, writes no map; the op has
/// no Selection input; moving a locator re-runs it.
#[test]
fn geodesic_weight_needs_a_locator_and_follows_it() {
    assert!(
        !meshop_types::op_def("pmodel.geodesic.mOp")
            .unwrap()
            .takes_selection()
    );
    assert!(run(json!({}), &[], 0.).is_none(), "no locator, no map");
    assert!(
        run(json!({ "triangulate": false }), &[0.], 0.).is_none(),
        "Triangulate Mesh off, no map"
    );
    let (mut e, id) = with_base(strip());
    let l = locator(&mut e, DVec3::ZERO);
    add(
        &mut e,
        id,
        "pmodel.geodesic.mOp",
        json!({ "advanced": false, "locators": [l] }),
    );
    assert_eq!(geodesic(&e, id).unwrap()[&0], 0.);
    e.scene.item_mut(l).unwrap().transform.translation = DVec3::new(10., 0., 0.);
    let w = geodesic(&e, id).unwrap();
    assert_eq!(w[&at_x(10.)], 0., "the start moved with the locator");
    assert!(w[&0] > 0.5);
}

#[test]
fn set_seam_marks_the_chosen_edges() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, "setvmap.seam.item", json!({}));
    only(&mut e, op, "0");
    let m = ok(&e, id);
    let seams = uv_seams::seam_edges(&m, uv_seams::DEFAULT_SEAM_MAP);
    assert_eq!(seams.len(), 1);
    assert!(seams.contains(&cube().edges()[0]));
}

#[test]
fn set_vertex_normals_matches_recalculate() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "setvmap.vnorm.item", json!({}));
    let want = vertex_normals::recalculate(&cube(), &Default::default()).unwrap();
    assert_eq!(ok(&e, id), want);
}

/// Issue #2229: unimplemented normal weighting values must not accept edits.
#[test]
fn set_vertex_normals_refuses_unsupported_values() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, "setvmap.vnorm.item", json!({}));
    let before = e.scene.clone();
    let normals = ok(&e, id);

    for (key, value) in [
        ("method", json!(1)),
        ("method", json!(99)),
        ("power", json!(10)),
        ("angle", json!(1.6)),
        ("tolerance", json!(0.5)),
        ("colorMapName", json!("Color")),
    ] {
        let values = json!({ (key): value, "MapName": "Other" });
        let error = e
            .dispatch(Command::MeshOpSet {
                op,
                values: values.as_object().unwrap().clone(),
            })
            .expect_err("unimplemented value must be refused");
        assert!(error.contains(key), "{error}");
        assert_eq!(e.scene, before);
        assert_eq!(ok(&e, id), normals);
    }

    e.dispatch(Command::MeshOpSet {
        op,
        values: json!({ "MapName": "Other" }).as_object().unwrap().clone(),
    })
    .unwrap();
    assert!(ok(&e, id).attributes.corner_normals.contains_key("Other"));

    // Previously saved recipes may already carry these unused values.
    // Loading and editing the supported name must keep those values intact.
    let kind = &before.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0].kind;
    let mut values = kind.values();
    values["method"] = json!(99);
    let legacy = mesh_stack::OpKind::from_raw(kind.type_id(), 1, values.clone());
    assert!(legacy.def().is_some());
    assert_eq!(legacy.values(), values);
    let name = json!({ "MapName": "Legacy" });
    let edited = legacy.with_values(name.as_object().unwrap()).unwrap();
    assert_eq!(edited.values()["method"], 99);
    assert_eq!(edited.values()["MapName"], "Legacy");
}
