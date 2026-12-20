//! Deformer steps' Influence (DI-01..12, deformer influence spec
//! 2026-12-11): no Selection input; an Influence Type and Name pick the
//! points; Vortex and Weight Influence load as Twist and Transform
//! Effector; old scenes open with their deformers' Selections converted.
use crate::mesh_stack_tools::{add, add_effector, cube, with_base};
use glam::{DQuat, DVec3};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::*;
use serde_json::{Value, json};

const MOVE: &str = "deform.transform.item";
/// How far [`up`] lifts a point: small enough that no polygon folds.
const LIFT: f64 = 0.25;
fn up() -> Value {
    json!({ "posY": LIFT })
}

/// The cube with a weight map (point 0 at 1, point 1 at 0.5, point 2 at
/// 3), a vertex set (points 4, 5), a polygon set (polygon 0), a material
/// tag (polygon 1) and a part tag (polygon 2).
fn tagged() -> Mesh {
    let mut m = cube();
    let a = &mut *m.attributes;
    a.point_weights
        .insert("Weight".into(), [(0, 1.), (1, 0.5), (2, 3.)].into());
    a.vertex_sets.insert("Top".into(), [4, 5].into());
    a.polygon_sets.insert("Face".into(), [0].into());
    let faces = &mut *m.faces;
    faces[1].material = "Metal".into();
    faces[2].part = Some("Lid".into());
    m
}

/// The stack's result and statuses.
fn result(e: &Editor, item: u64) -> (Mesh, Vec<OpStatus>) {
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    ((*r.mesh).clone(), r.statuses.clone())
}

/// How far each point moved up.
fn lifts(base: &Mesh, out: &Mesh) -> Vec<f64> {
    out.vertices
        .iter()
        .zip(&base.vertices)
        .map(|(p, q)| p.y - q.y)
        .collect()
}

fn set(e: &mut Editor, op: OpRef, values: Value) {
    e.dispatch(Command::MeshOpSet {
        op,
        values: values.as_object().unwrap().clone(),
    })
    .unwrap();
}

/// DI-01: deformers have no Selection input; mesh ops keep theirs.
#[test]
fn deformers_take_no_selection() {
    for def in operandi_core::meshop_types::op_defs() {
        if def.has_influence() {
            assert!(!def.takes_selection(), "{}", def.id());
        }
    }
    let (mut e, id) = with_base(tagged());
    let op = add_effector(&mut e, id, MOVE, up());
    let refused = e.dispatch(Command::MeshOpSelOp {
        op,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Index {
            index: "0".into(),
            made_on: None,
        })),
    });
    assert!(refused.is_err());
    assert!(
        operandi_core::meshop_types::op_def("poly.bevel.item")
            .unwrap()
            .takes_selection()
    );
}

/// An Influence Type, its Name, and each point's expected weight.
type Case<'a> = (u64, &'a str, &'a dyn Fn(usize) -> f64);

/// DI-02, DI-Q2: each Type picks its points; weights scale the move,
/// clamped to 0..1.
#[test]
fn each_influence_type_picks_its_points() {
    let base = tagged();
    let cases: [Case; 6] = [
        (0, "", &|_| 1.),
        (1, "Weight", &|i| {
            [1., 0.5, 1.].get(i).copied().unwrap_or(0.)
        }),
        (2, "Top", &|i| f64::from(u8::from(i == 4 || i == 5))),
        (3, "Metal", &|i| {
            f64::from(u8::from(tagged().faces[1].vertices.contains(&(i as u32))))
        }),
        (4, "Lid", &|i| {
            f64::from(u8::from(tagged().faces[2].vertices.contains(&(i as u32))))
        }),
        (5, "Face", &|i| {
            f64::from(u8::from(tagged().faces[0].vertices.contains(&(i as u32))))
        }),
    ];
    for (kind, name, want) in cases {
        let (mut e, id) = with_base(base.clone());
        let op = add_effector(&mut e, id, MOVE, up());
        set(
            &mut e,
            op,
            json!({ "influenceType": kind, "influenceName": name }),
        );
        let (out, statuses) = result(&e, id);
        assert_eq!(statuses, vec![OpStatus::Ok], "type {kind}");
        for (i, l) in lifts(&base, &out).into_iter().enumerate() {
            assert!(
                (l - LIFT * want(i)).abs() < 1e-9,
                "type {kind}, point {i}: {l}"
            );
        }
    }
}

/// DI-03: an empty or missing name moves nothing and notes why; the stack
/// doesn't fail.
#[test]
fn a_missing_name_moves_nothing_with_a_note() {
    for (kind, name) in [(1, ""), (1, "Nope"), (2, "Nope"), (3, "Nope"), (4, "Nope")] {
        let (mut e, id) = with_base(tagged());
        let op = add_effector(&mut e, id, MOVE, up());
        set(
            &mut e,
            op,
            json!({ "influenceType": kind, "influenceName": name }),
        );
        let (out, statuses) = result(&e, id);
        assert_eq!(out.vertices, tagged().vertices, "type {kind} {name:?}");
        assert!(
            matches!(&statuses[0], OpStatus::Noted(n) if !n[0].problem),
            "{statuses:?}"
        );
    }
}

/// DI-04: the step's eye is its Enable.
#[test]
fn a_step_turned_off_passes_the_mesh_through() {
    let (mut e, id) = with_base(tagged());
    let op = add_effector(&mut e, id, MOVE, up());
    e.dispatch(Command::MeshOpEnable { op, on: false }).unwrap();
    let (out, statuses) = result(&e, id);
    assert_eq!(out.vertices, tagged().vertices);
    assert_eq!(statuses, vec![OpStatus::Off]);
}

/// Influence values save, reopen and undo like any value.
#[test]
fn influence_saves_reopens_and_undoes() {
    let (mut e, id) = with_base(tagged());
    let op = add_effector(&mut e, id, MOVE, up());
    set(
        &mut e,
        op,
        json!({ "influenceType": 2, "influenceName": "Top" }),
    );
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        back.item(id).unwrap().mesh_stack,
        e.scene.item(id).unwrap().mesh_stack
    );
    e.dispatch(Command::Undo).unwrap();
    let values = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0]
        .kind
        .values();
    assert_eq!(values["influenceType"], json!(0));
    // Out of range is refused, nothing changes.
    let bad = e.dispatch(Command::MeshOpSet {
        op,
        values: json!({ "influenceType": 9 }).as_object().unwrap().clone(),
    });
    assert!(bad.is_err());
}

/// DI-06, DI-08, DI-12: Vortex and Weight Influence aren't offered; the
/// rest stay together under Deformers with the spec's labels.
#[test]
fn the_add_browser_offers_the_specs_deformers() {
    let defs = operandi_core::meshop_types::op_defs();
    let deformers: Vec<&str> = defs
        .iter()
        .filter(|d| d.has_influence())
        .map(|d| d.label())
        .collect();
    for label in [
        "Bend",
        "Twist",
        "Magnet",
        "Lattice",
        "Spline Deformer",
        "Bezier Deformer",
        "Curve Constraint",
        "Wrap",
        "Push Influence",
        "Morph Influence",
        "Transform Effector",
        "Rotation Effector",
    ] {
        assert!(deformers.contains(&label), "{label}");
    }
    assert!(!deformers.contains(&"Vortex"));
    assert!(!deformers.contains(&"Weight Influence"));
    assert!(
        defs.iter()
            .filter(|d| d.has_influence())
            .all(|d| d.folder() == "Deformers")
    );
}

/// A saved scene whose one mesh (the tagged cube) has `ops` as its saved
/// stack.
fn old_scene(ops: Value) -> (Vec<u8>, u64) {
    let (mut e, id) = with_base(tagged());
    add(&mut e, id, MOVE, json!({}));
    let mut doc: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    let items = doc["scene"]["items"].as_array_mut().unwrap();
    let mesh = items.iter_mut().find(|i| i["id"] == json!(id)).unwrap();
    let n = ops.as_array().unwrap().len();
    mesh["mesh_ops"]["ops"] = ops;
    mesh["mesh_ops"]["next_id"] = json!(n + 1);
    (serde_json::to_vec(&doc).unwrap(), id)
}
fn opened(bytes: &[u8]) -> Editor {
    Editor {
        scene: persistence::decode(bytes).unwrap(),
        ..Default::default()
    }
}
/// A saved op; a type this build knows gets its defaults under `values`.
fn saved_op(id: u64, type_id: &str, version: u32, values: Value) -> Value {
    let mut all = match operandi_core::meshop_types::op_def(type_id) {
        Some(d) if version == d.version() => d.defaults(),
        _ => json!({}),
    };
    for (k, v) in values.as_object().unwrap() {
        all[k] = v.clone();
    }
    json!({ "type": type_id, "version": version, "id": id, "enabled": true, "values": all })
}

/// The settings op `op`'s effector item holds (EFX-01).
fn fx_settings(e: &Editor, op: &operandi_core::mesh_stack::MeshOp) -> Value {
    let fx = op.kind.values()["effector"].as_u64().unwrap();
    let own = e
        .scene
        .item(fx)
        .unwrap()
        .common
        .effector
        .as_deref()
        .unwrap();
    Value::Object(own.settings.clone())
}

/// DI-08: an old Vortex opens as Twist with its turn as the spiral.
#[test]
fn an_old_vortex_opens_as_twist() {
    let vortex = saved_op(
        1,
        "deform.vortex.item",
        1,
        json!({ "angle": 1.0, "centerX": 0., "centerY": 0., "centerZ": 0.,
                "axis": 1, "radius": 2.0, "strength": 1.0 }),
    );
    let (bytes, id) = old_scene(json!([vortex]));
    let e = opened(&bytes);
    let op = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0];
    assert_eq!(op.kind.type_id(), "deform.twist.item");
    let v = fx_settings(&e, op);
    assert_eq!(v["spiralAmount"], json!(1.0));
    assert_eq!(v["spiralRadius"], json!(2.0));
    let (out, statuses) = result(&e, id);
    assert_eq!(statuses, vec![OpStatus::Ok]);
    let base = tagged();
    for (p, q) in out.vertices.iter().zip(&base.vertices) {
        let d = DVec3::new(q.x, 0., q.z).length();
        assert!(p.distance(DQuat::from_rotation_y(d / 2.) * *q) < 1e-9);
    }
}

/// DI-06: an old Weight Influence opens as a Transform Effector moving by
/// its Offset, with Weight Map influence.
#[test]
fn an_old_weight_influence_opens_as_a_transform_effector() {
    let wi = saved_op(
        1,
        "deform.weightInfluence.item",
        1,
        json!({ "mapName": "Weight", "offsetX": 0., "offsetY": 0.25, "offsetZ": 0.,
                "strength": 1.0 }),
    );
    let (bytes, id) = old_scene(json!([wi]));
    let e = opened(&bytes);
    let op = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0];
    assert_eq!(op.kind.type_id(), MOVE);
    let (out, _) = result(&e, id);
    let l = lifts(&tagged(), &out);
    assert!(
        (l[0] - 0.25).abs() < 1e-9 && (l[1] - 0.125).abs() < 1e-9,
        "{l:?}"
    );
    assert!(l[3..].iter().all(|x| x.abs() < 1e-9));
}

/// Version 1 Twist and Bend values open in the DI-09/DI-10 rows.
#[test]
fn old_twist_and_bend_values_open_in_the_new_rows() {
    let twist = saved_op(
        1,
        "deform.twist.item",
        1,
        json!({ "angle": 1.0, "centerX": 0., "centerY": 0., "centerZ": 0.,
                "axis": 1, "length": 2.0, "strength": 1.0 }),
    );
    let bend = saved_op(
        2,
        "deform.bend.item",
        1,
        json!({ "angle": 0.5, "centerX": 0., "centerY": 0., "centerZ": 0.,
                "spineX": 0., "spineY": 0., "spineZ": 3., "axis": 1,
                "bothSides": false, "strength": 1.0 }),
    );
    let (bytes, id) = old_scene(json!([twist, bend]));
    let e = opened(&bytes);
    let ops = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops;
    assert_eq!(fx_settings(&e, &ops[0])["twistPerUnit"], json!(0.5));
    let b = fx_settings(&e, &ops[1]);
    assert_eq!(
        (b["axis"].clone(), b["length"].clone()),
        (json!(2), json!(3.0))
    );
    assert_eq!(b["angle"], json!(0.5));
}

/// DI-07: an old deformer's Selection becomes a vertex selection set when
/// only deformers are below it; otherwise it opens as Entire Mesh with a
/// note until its Influence is set.
#[test]
fn an_old_deformers_selection_converts_on_open() {
    let mut first = saved_op(1, MOVE, 1, up());
    first["selops"] = json!([{ "enable": true, "invert": false, "blendmode": "add",
                               "type": "index.selop.item", "index": "0-3" }]);
    let (bytes, id) = old_scene(json!([first]));
    let e = opened(&bytes);
    let item = e.scene.item(id).unwrap();
    let op = &item.mesh_stack.as_ref().unwrap().ops[0];
    assert!(op.selection.is_empty(), "{:?}", op.selection);
    assert_eq!(op.kind.values()["influenceType"], json!(2));
    let name = op.kind.values()["influenceName"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(item.mesh.attributes.vertex_sets[&name], [0, 1, 2, 3].into());
    assert!(e.scene.selection_items.items.is_empty(), "no stray items");
    let (out, _) = result(&e, id);
    let l = lifts(&tagged(), &out);
    assert!(l[..4].iter().all(|x| (x - LIFT).abs() < 1e-9));
    assert!(l[4..].iter().all(|x| x.abs() < 1e-9));

    // Above a step that changes the topology: Entire Mesh, with a note.
    let tri = saved_op(1, "pmodel.triangulate.item", 1, json!({}));
    let mut second = saved_op(2, MOVE, 1, up());
    second["selops"] = first["selops"].clone();
    let (bytes, id) = old_scene(json!([tri, second]));
    let mut e = opened(&bytes);
    let ops = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops;
    assert!(ops[1].selection.is_empty());
    assert_eq!(ops[1].kind.values()["influenceType"], json!(0));
    let op = OpRef {
        item: id,
        op: ops[1].id,
    };
    let (_, statuses) = result(&e, id);
    assert!(matches!(&statuses[1], OpStatus::Noted(_)), "{statuses:?}");
    // Setting its Influence (as the Properties panel does) clears it.
    set(
        &mut e,
        op,
        json!({ "influenceType": 0, "influenceSelectionDropped": false }),
    );
    let (_, statuses) = result(&e, id);
    assert_eq!(statuses[1], OpStatus::Ok);
}
