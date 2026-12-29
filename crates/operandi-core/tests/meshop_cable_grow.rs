//! Cable Grow as a Mesh Stack op (`cable.grow`, from qkCableKit).
use crate::mesh_stack_tools::{add, ok, picks_nothing, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;

/// A mesh holding one line element per point list.
fn lines(paths: &[&[DVec3]]) -> Mesh {
    let mut m = Mesh::default();
    for pts in paths {
        let first = m.vertices.len() as u32;
        m.vertices.extend_from_slice(pts);
        let ids: Vec<u32> = (first..m.vertices.len() as u32).collect();
        let f = m.faces.len();
        m = curve_commands::make_curve(&m, &ids, false).unwrap().0;
        m.attributes.representations[f] = PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Line,
        };
    }
    m
}

/// A trunk up Y, 2 m, and a 1 m branch from its middle.
fn tree() -> Mesh {
    lines(&[
        &[DVec3::ZERO, DVec3::new(0., 1., 0.), DVec3::new(0., 2., 0.)],
        &[DVec3::new(0., 1., 0.), DVec3::new(1., 1., 0.)],
    ])
}

fn ends(m: &Mesh, f: usize) -> (DVec3, DVec3) {
    let v = &m.faces[f].vertices;
    (
        m.vertices[v[0] as usize],
        m.vertices[v[v.len() - 1] as usize],
    )
}

/// How many lines a Material Tag that picks `name` of the op's groups
/// marks.
fn picked(base: Mesh, values: serde_json::Value, name: &str) -> usize {
    let (mut e, id) = with_base(base);
    let grow = add(&mut e, id, "cable.grow", values);
    let del = add(
        &mut e,
        id,
        "pmodel.materialTag.item",
        json!({ "materialName": "Picked" }),
    );
    let pick = meshop_selection::SelOp::new(meshop_selection::SelKind::Previous {
        source: grow.op,
        name: name.into(),
    });
    e.dispatch(Command::MeshOpSelOp {
        op: del,
        edit: mesh_stack_editor::SelOpEdit::Add(pick),
    })
    .unwrap();
    // A group nothing is in yet: the tag step says it had nothing to do.
    let result = e.mesh_stack.current(&e.scene, e.scene.item(id).unwrap());
    if picks_nothing(&result.unwrap().statuses[1]) {
        return 0;
    }
    let m = ok(&e, id);
    m.faces.iter().filter(|f| f.material == "Picked").count()
}

#[test]
fn cable_grow_at_full_growth_lays_lines_on_the_curves() {
    let (mut e, id) = with_base(tree());
    add(&mut e, id, "cable.grow", json!({}));
    let m = ok(&e, id);
    assert_eq!(m.faces.len(), 2, "one line per piece, the curves go");
    assert!((0..2).all(|f| m.is_polyline(f)));
    let (a, b) = ends(&m, 0);
    assert!(a.length() < 1e-9 && (b - DVec3::new(0., 2., 0.)).length() < 1e-9);
    let (a, b) = ends(&m, 1);
    assert!(
        (a - DVec3::new(0., 1., 0.)).length() < 1e-9 && (b - DVec3::X - DVec3::Y).length() < 1e-9
    );
}

#[test]
fn cable_grow_starts_a_branch_when_the_trunk_reaches_it() {
    let (mut e, id) = with_base(tree());
    add(&mut e, id, "cable.grow", json!({ "growth": 0.25 }));
    let m = ok(&e, id);
    // The trunk takes 2 m of time, the branch starts at 1 m and ends at
    // 2 m too: 25% of 2 m is half way up to the junction.
    let (_, tip) = ends(&m, 0);
    assert!((tip.y - 0.5).abs() < 1e-6, "{tip}");
    let at = json!({ "growth": 0.25 });
    assert_eq!(picked(tree(), at.clone(), "waiting"), 1, "the branch waits");
    assert_eq!(picked(tree(), at.clone(), "growing"), 1, "the trunk grows");
    assert_eq!(picked(tree(), at.clone(), "done"), 0, "nothing is done");
    assert_eq!(picked(tree(), at.clone(), "root"), 1);
    assert_eq!(
        picked(tree(), at, "terminal"),
        1,
        "only the branch carries nothing"
    );
}

#[test]
fn cable_grow_keeps_its_point_count_while_stretching() {
    let counts = |growth: f64| {
        let (mut e, id) = with_base(tree());
        add(&mut e, id, "cable.grow", json!({ "growth": growth }));
        let m = ok(&e, id);
        (m.vertices.len(), m.faces.len())
    };
    assert_eq!(counts(0.), counts(0.6));
    assert_eq!(counts(0.6), counts(1.));
}

#[test]
fn cable_grow_carries_the_radius_map_onto_its_lines() {
    let mut base = tree();
    // Trunk 1.5 mm, branch 0.8 mm (a wire leaving it).
    let map = (0..5).map(|v| (v, if v < 3 { 1.5 } else { 0.8 })).collect();
    base.attributes
        .point_weights
        .insert("cable_radius".into(), map);
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "cable.grow",
        json!({ "growth": 0.7, "weightMaps": true }),
    );
    let m = ok(&e, id);
    let radius = &m.attributes.point_weights["cable_radius"];
    for (f, want) in [(0, 1.5), (1, 0.8)] {
        assert!(
            m.faces[f]
                .vertices
                .iter()
                .all(|v| radius.get(v) == Some(&want))
        );
    }
    assert!(m.attributes.point_weights.contains_key("CG_Thickness"));
    // And Cable Geometry below builds cables from them.
    add(
        &mut e,
        id,
        "cable.geometry",
        json!({ "stripEnds": 0, "subdivide": 4, "upVectorY": 0, "upVectorZ": 1 }),
    );
    let m = ok(&e, id);
    assert!(!m.has_polylines() && !m.faces.is_empty());
}

#[test]
fn cable_grow_reopens_and_passes_a_mesh_without_curves_through() {
    let (mut e, id) = with_base(tree());
    add(
        &mut e,
        id,
        "cable.grow",
        json!({ "growth": 0.5, "growMode": 1 }),
    );
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    let stack = |s: &Scene| s.item(id).unwrap().mesh_stack.clone().unwrap();
    assert_eq!(stack(&back).ops[0].kind, stack(&e.scene).ops[0].kind);
    let (mut e, id) = with_base(Mesh::default());
    add(&mut e, id, "cable.grow", json!({}));
    assert!(ok(&e, id).faces.is_empty());
}
