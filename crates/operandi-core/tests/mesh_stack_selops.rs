//! Mesh Stack suite batch 3: selection operations (MO-50..53) and Select by
//! Previous Operation groups (PG-xx).
use crate::mesh_stack_tools::picks_nothing;
use operandi_core::mesh_stack::{OpStatus, Runtime};
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::mesh_stack_items::BOOLEAN_OP;
use operandi_core::meshop_selection::{Blend, SelKind, SelOp};
use operandi_core::{Command, Editor, Mesh, persistence};
use serde_json::{Value, json};

fn editor() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items[0].id;
    (e, id)
}
fn add(e: &mut Editor, item: u64, type_id: &str, values: Value) -> OpRef {
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate(type_id.into())).unwrap();
    let op = OpRef {
        item,
        op: e
            .scene
            .item(item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops
            .last()
            .unwrap()
            .id,
    };
    let values = values.as_object().unwrap().clone();
    if !values.is_empty() {
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    }
    op
}
fn selop(e: &mut Editor, op: OpRef, s: SelOp) -> operandi_core::Result<()> {
    e.dispatch(Command::MeshOpSelOp {
        op,
        edit: SelOpEdit::Add(s),
    })
}
fn previous(source: OpRef, name: &str) -> SelOp {
    SelOp::new(SelKind::Previous {
        source: source.op,
        name: name.into(),
    })
}
fn result(e: &Editor, item: u64) -> operandi_core::mesh_stack::Evaluated {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
}
fn faces(e: &Editor, item: u64) -> usize {
    result(e, item).mesh.faces.len()
}
const BEVEL: &str = "poly.bevel.item";
const TRI: &str = "pmodel.triangulate.item";

#[test]
fn pg_03_a_cube_s_groups_pick_by_short_id_case_sensitive() {
    for (name, expect) in [
        ("capA", 6 + 4),   // the top bevelled: 4 side polygons more
        ("capB", 6 + 4),   // the bottom
        ("caps", 6 + 8),   // both
        ("sides", 6 + 16), // the four sides
        ("all", 6 + 24),   // every polygon
        ("Top", 6),        // a label selects nothing (PG-03)
        ("Caps", 6),       // case-sensitive
        ("bogus", 6),      // unknown: nothing, no error (PG-04)
    ] {
        let (mut e, id) = editor();
        let cube = add(&mut e, id, "prim.cube.item", json!({}));
        let bevel = add(
            &mut e,
            id,
            BEVEL,
            json!({ "inset": 0.1, "shift": 0.1, "group": false }),
        );
        selop(&mut e, bevel, previous(cube, name)).unwrap();
        let r = result(&e, id);
        assert_eq!(r.statuses[0], OpStatus::Ok, "{name}");
        assert_eq!(picks_nothing(&r.statuses[1]), expect == 6, "{name}");
        assert_eq!(r.mesh.faces.len(), expect, "{name}");
    }
}

#[test]
fn groups_never_leak_into_the_result() {
    let (mut e, id) = editor();
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    let bevel = add(&mut e, id, BEVEL, json!({ "inset": 0.1 }));
    selop(&mut e, bevel, previous(cube, "caps")).unwrap();
    let r = result(&e, id);
    assert!(
        r.mesh.attributes.polygon_sets.is_empty(),
        "{:?}",
        r.mesh.attributes.polygon_sets.keys()
    );
    // Freeze bakes the same clean mesh.
    e.dispatch(Command::MeshOpFreeze {
        op: bevel,
        duplicate: false,
    })
    .unwrap();
    assert!(
        e.scene
            .item(id)
            .unwrap()
            .mesh
            .attributes
            .polygon_sets
            .is_empty()
    );
}

#[test]
fn groups_follow_the_polygons_through_ops_in_between() {
    let (mut e, id) = editor();
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    // Triangulating the sides first renumbers everything.
    let tri = add(&mut e, id, TRI, json!({}));
    selop(&mut e, tri, previous(cube, "sides")).unwrap();
    assert_eq!(faces(&e, id), 2 + 8);
    let bevel = add(
        &mut e,
        id,
        BEVEL,
        json!({ "inset": 0.1, "shift": 0.1, "group": false }),
    );
    selop(&mut e, bevel, previous(cube, "capA")).unwrap();
    // Only the top quad bevels: its 4 new side polygons.
    assert_eq!(faces(&e, id), 10 + 4);
}

#[test]
fn array_copies_are_clone1_to_clone_n() {
    let (mut e, id) = editor();
    add(&mut e, id, "prim.cube.item", json!({}));
    let array = add(
        &mut e,
        id,
        "array.clone.item",
        json!({ "numX": 4, "numY": 1, "numZ": 1, "offX": 2.0 }),
    );
    let tri = add(&mut e, id, TRI, json!({}));
    for (name, expect) in [
        ("clone2", 24 + 6),
        ("clone", 24 + 18),
        ("clone0", 24),
        ("clone4", 24),
    ] {
        let s = previous(array, name);
        e.dispatch(Command::MeshOpSelOp {
            op: tri,
            edit: SelOpEdit::Remove(0),
        })
        .ok();
        selop(&mut e, tri, s).unwrap();
        assert_eq!(faces(&e, id), expect, "{name}");
    }
}

#[test]
fn boolean_groups_geometry_and_driver() {
    let (mut e, a) = editor();
    e.scene.item_mut(a).unwrap().mesh =
        operandi_core::cube_geometry(glam::DVec3::ZERO, glam::DVec3::splat(2.))
            .unwrap()
            .into();
    e.scene.new_mesh().unwrap();
    let b = e.scene.items[1].id;
    e.scene.item_mut(b).unwrap().mesh =
        operandi_core::cube_geometry(glam::DVec3::ONE, glam::DVec3::splat(2.))
            .unwrap()
            .into();
    let boolean = add(&mut e, a, BOOLEAN_OP, json!({ "mode": 2, "driver": b }));
    let tri = add(&mut e, a, TRI, json!({}));
    selop(&mut e, tri, previous(boolean, "driver")).unwrap();
    // 9 after Subtract; the 3 driver quads become 6 triangles.
    assert_eq!(faces(&e, a), 12);
    let s = SelOp::new(SelKind::Previous {
        source: boolean.op,
        name: "geometry".into(),
    });
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Set(0, s),
    })
    .unwrap();
    // 6 from A: 3 whole quads and 3 L-shaped hexagons.
    assert!(faces(&e, a) > 12);
}

#[test]
fn range_pattern_invert_and_blend_modes() {
    let (mut e, id) = editor();
    add(&mut e, id, "prim.cube.item", json!({}));
    let tri = add(&mut e, id, TRI, json!({}));
    // Pattern 1,0: polygons 0, 2, 4.
    selop(
        &mut e,
        tri,
        SelOp::new(SelKind::Pattern {
            pattern: "1,0".into(),
        }),
    )
    .unwrap();
    assert_eq!(faces(&e, id), 3 + 6);
    // + Range 1..=1 added: 0, 1, 2, 4.
    let mut range = SelOp::new(SelKind::Range {
        start: 1,
        end: 1,
        step: 1,
    });
    range.blend = Blend::Add;
    selop(&mut e, tri, range.clone()).unwrap();
    assert_eq!(faces(&e, id), 2 + 8);
    // Range 0..=5 step 2, subtracted: 1 only.
    let mut sub = SelOp::new(SelKind::Range {
        start: 0,
        end: 5,
        step: 2,
    });
    sub.blend = Blend::Subtract;
    selop(&mut e, tri, sub).unwrap();
    assert_eq!(faces(&e, id), 5 + 2);
    // Inverted Index 1, multiplied: nothing left, the op does nothing.
    let mut mul = SelOp::new(SelKind::Index {
        index: "1".into(),
        made_on: None,
    });
    mul.invert = true;
    mul.blend = Blend::Multiply;
    selop(&mut e, tri, mul).unwrap();
    assert!(picks_nothing(&result(&e, id).statuses[1]));
    assert_eq!(faces(&e, id), 6);
    // Turning that one off brings polygon 1 back.
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Set(3, {
            let mut m = SelOp::new(SelKind::Index {
                index: "1".into(),
                made_on: None,
            });
            m.enable = false;
            m
        }),
    })
    .unwrap();
    assert_eq!(faces(&e, id), 5 + 2);
}

#[test]
fn previous_must_name_an_op_lower_in_the_stack() {
    let (mut e, id) = editor();
    let tri = add(&mut e, id, TRI, json!({}));
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    let before = e.scene.clone();
    assert!(selop(&mut e, tri, previous(cube, "caps")).is_err());
    assert_eq!(e.scene, before);
    // A primitive has no Selection input.
    assert!(selop(&mut e, cube, previous(tri, "x")).is_err());
}

#[test]
fn scripts_add_edit_and_remove_selection_ops() {
    let (mut e, id) = editor();
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    let tri = add(&mut e, id, TRI, json!({}));
    let run = |e: &mut Editor, name: &str, a: Value| {
        operandi_core::command_exec::run(e, name, a.as_object().unwrap())
    };
    run(
        &mut e,
        "selop.create",
        json!({ "type": "previous.selop", "item": tri.text() }),
    )
    .unwrap();
    run(
        &mut e,
        "selop.edit",
        json!({ "item": tri.text(), "index": 0, "values": { "source": cube.op, "name": "caps" } }),
    )
    .unwrap();
    assert_eq!(faces(&e, id), 4 + 4);
    assert!(
        run(
            &mut e,
            "selop.edit",
            json!({ "item": tri.text(), "index": 0, "values": { "nope": 1 } })
        )
        .is_err()
    );
    run(
        &mut e,
        "selop.edit",
        json!({ "item": tri.text(), "index": 0, "remove": true }),
    )
    .unwrap();
    assert_eq!(faces(&e, id), 12);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(faces(&e, id), 8);
}

#[test]
fn selection_items_save_as_version_75_and_reopen_identical() {
    let (mut e, id) = editor();
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    let bevel = add(&mut e, id, BEVEL, json!({ "inset": 0.1 }));
    selop(&mut e, bevel, previous(cube, "capA")).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    // Selection items and links (meshop_selection_items.rs).
    assert_eq!(doc["version"], 75);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    let theirs = Runtime::default()
        .current(&back, back.item(id).unwrap())
        .unwrap();
    assert_eq!(*theirs.mesh, *result(&e, id).mesh);
    let _ = Mesh::default();
}

/// A 4x4x4 cube (96 polygons) with Triangulate on the randomly picked
/// ones: each picked quad becomes two triangles, so the result has
/// 96 + picked polygons.
fn random_cube(seed: u32, probability: f32) -> (Editor, u64) {
    let (mut e, id) = editor();
    add(
        &mut e,
        id,
        "prim.cube.item",
        json!({ "segmentsX": 4, "segmentsY": 4, "segmentsZ": 4 }),
    );
    let tri = add(&mut e, id, TRI, json!({}));
    selop(
        &mut e,
        tri,
        SelOp::new(SelKind::Random { seed, probability }),
    )
    .unwrap();
    (e, id)
}

#[test]
fn select_randomly_none_at_0_and_all_at_100() {
    let (e, id) = random_cube(7, 0.0);
    assert_eq!(faces(&e, id), 96);
    let (e, id) = random_cube(7, 100.0);
    assert_eq!(faces(&e, id), 192);
}

#[test]
fn select_randomly_same_seed_same_polygons() {
    let (a, id) = random_cube(42, 50.0);
    let (b, _) = random_cube(42, 50.0);
    assert_eq!(*result(&a, id).mesh, *result(&b, id).mesh);
    let picked = faces(&a, id) - 96;
    assert!((20..=76).contains(&picked), "picked {picked} of 96");
    // Another seed picks other polygons.
    let (c, _) = random_cube(43, 50.0);
    assert_ne!(*result(&a, id).mesh, *result(&c, id).mesh);
    // The picks are fixed for good: a saved scene must reopen with the
    // same polygons on every version. Update this only on purpose.
    let mesh = Mesh::box_mesh(Default::default(), glam::DVec3::ONE, 0).unwrap();
    let picks = operandi_core::meshop_selection::resolve(
        &[SelOp::new(SelKind::Random {
            seed: 42,
            probability: 50.0,
        })],
        &mesh,
        operandi_core::meshop_types::SelElement::Polygon,
    )
    .unwrap()
    .unwrap();
    assert_eq!(picks, GOLDEN_42);
}
const GOLDEN_42: &[u32] = &[1, 2, 4, 5];

#[test]
fn select_randomly_saves_and_reopens_identical() {
    let (e, id) = random_cube(1234, 30.0);
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    let theirs = Runtime::default()
        .current(&back, back.item(id).unwrap())
        .unwrap();
    assert_eq!(*theirs.mesh, *result(&e, id).mesh);
}

/// Issue #7: the first op in a new stack got id 0, the same as Source
/// Item's "(none)", so picking it showed "(none)". Ids start at 1, and a
/// stack saved with an op 0 reads back with that op given a fresh id.
#[test]
fn the_first_op_can_be_a_previous_operation_source() {
    let (mut e, id) = editor();
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    assert_ne!(cube.op, 0, "0 means no source");
    let tri = add(&mut e, id, TRI, json!({}));
    selop(&mut e, tri, previous(cube, "caps")).unwrap();
    let stack = e.scene.item(id).unwrap().mesh_stack.clone().unwrap();
    assert_eq!(
        stack.ops[1].selection_rows(&e.scene.selection_items)[0]
            .clone()
            .unwrap()
            .kind,
        SelKind::Previous {
            source: cube.op,
            name: "caps".into()
        }
    );

    // An older save: the cube is op 0, the triangulate op 1.
    let mut saved = serde_json::to_value(&stack).unwrap();
    saved["ops"][0]["id"] = json!(0);
    saved["ops"][1]["id"] = json!(1);
    // Saves that old kept the selection op inside the op.
    saved["ops"][1].as_object_mut().unwrap().remove("selection");
    saved["ops"][1]["selops"] = json!([{
        "enable": true, "invert": false, "blendmode": "override",
        "type": "previous.selop", "source": 0, "name": "caps"
    }]);
    saved["next_id"] = json!(2);
    let read: operandi_core::mesh_stack::MeshStack = serde_json::from_value(saved).unwrap();
    assert_eq!(read.ops[0].id, 2);
    assert_eq!(read.ops[1].id, 1);
    assert_eq!(read.next_id, 3);
    // It picked the cube's groups before, and still does.
    assert_eq!(
        **read.ops[1].selection[0].legacy.as_ref().unwrap(),
        SelKind::Previous {
            source: 2,
            name: "caps".into()
        }
    );
    read.validate().unwrap();
}

#[test]
fn geometric_selection_space_tracks_world_and_preserves_legacy_results() {
    use glam::DVec3;
    use operandi_core::meshop_selection::SelectionSpace;

    let (mut e, id) = editor();
    add(&mut e, id, "prim.cube.item", json!({}));
    let tri = add(&mut e, id, TRI, json!({}));
    let row = SelOp::new(SelKind::Distance {
        x: 0.,
        y: 0.,
        z: 0.,
        min: 0.,
        max: 2.,
    });
    assert_eq!(row.space, Some(SelectionSpace::Model));
    selop(&mut e, tri, row.clone()).unwrap();
    let picked_faces = faces(&e, id);
    assert!(picked_faces > 6);
    let host = &mut e.scene.item_mut(id).unwrap().transform;
    host.translation = DVec3::splat(10.);
    host.rotation = DVec3::new(0., 0., 0.7);
    host.scale = DVec3::new(2., 3., 4.);
    assert_eq!(faces(&e, id), picked_faces);

    let before = persistence::encode(&e.scene).unwrap();
    let line = format!("selop.edit item:{} index:0 space:world", tri.text());
    operandi_core::command_line::run_line(&mut e, &line)
        .expect("registered")
        .unwrap();
    assert_eq!(faces(&e, id), 6);
    let after = persistence::encode(&e.scene).unwrap();
    assert_eq!(
        persistence::encode(&persistence::decode(&after).unwrap()).unwrap(),
        after
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(persistence::encode(&e.scene).unwrap(), before);
    assert_eq!(faces(&e, id), picked_faces);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(persistence::encode(&e.scene).unwrap(), after);
    assert_eq!(faces(&e, id), 6);

    // An older saved row has no field and the original evaluator measured
    // local points, even for a translated, rotated and scaled host.
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Set(0, SelOp { space: None, ..row }),
    })
    .unwrap();
    e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(faces(&e, id), picked_faces);
}

#[test]
fn operation_names_suffix_clashes_and_shared_selection_keeps_its_type() {
    use operandi_core::{command_line::run_line, mesh_stack::op_labels};

    let (mut e, id) = editor();
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    let tri = add(&mut e, id, TRI, json!({}));
    for _ in 0..2 {
        selop(&mut e, tri, SelOp::new(SelKind::Border {})).unwrap();
    }
    let stack = |e: &Editor| {
        e.scene
            .item(id)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .clone()
    };
    let first = stack(&e).ops[1].selection[0].item;
    let second = stack(&e).ops[1].selection[1].item;
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Link(first),
    })
    .unwrap();

    for (target, name) in [
        (cube.text(), "Pass"),
        (tri.text(), "Pass"),
        (format!("selop:{first}"), "Rim"),
        (format!("selop:{second}"), "Rim"),
    ] {
        run_line(&mut e, &format!("item.name {name} item:{target}"))
            .unwrap()
            .unwrap();
    }
    let renamed = stack(&e);
    assert_eq!(op_labels(&renamed.ops), ["Pass", "Pass 2"]);
    assert_eq!(renamed.ops[0].kind.label(), "Cube");
    assert_eq!(renamed.ops[1].kind.label(), "Triangulate");
    let items = &e.scene.selection_items;
    assert_eq!(items.get(first).unwrap().name, "Rim");
    assert_eq!(items.get(second).unwrap().name, "Rim 2");
    assert_eq!(renamed.ops[1].selection[2].item, first);
    assert!(matches!(
        items.get(first).unwrap().kind,
        SelKind::Border { .. }
    ));

    let before = e.scene.clone();
    for line in ["item.name { } item:selop:1", "item.name Rim item:selop:999"] {
        assert!(run_line(&mut e, line).unwrap().is_err());
    }
    assert_eq!(e.scene, before);

    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 100);
    assert_eq!(persistence::decode(&bytes).unwrap(), e.scene);

    // The parity branch wrote the same stack fields at version 97.
    doc["version"] = json!(97);
    assert_eq!(
        persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap(),
        e.scene
    );
    doc["version"] = json!(96);
    assert!(persistence::decode(&serde_json::to_vec(&doc).unwrap()).is_err());

    e.dispatch(Command::AddItem(
        operandi_core::item_list::AddItemKind::SurfaceGenerator,
    ))
    .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    // A new Surface Generator carries Max Points (#1168), which needs 120.
    assert_eq!(doc["version"], 120);
    assert_eq!(persistence::decode(&bytes).unwrap(), e.scene);
}

#[test]
fn geometric_space_inside_a_group_uses_the_parent_transform_before_conversion() {
    use glam::DVec3;
    use operandi_core::meshop_selection::SelectionSpace;
    use operandi_core::meshop_types::SelElement;

    let (mut e, host) = editor();
    add(&mut e, host, "prim.cube.item", json!({}));
    let tri = add(&mut e, host, TRI, json!({}));
    selop(
        &mut e,
        tri,
        SelOp::new(SelKind::Group {
            rows: Vec::new(),
            resolved: Vec::new(),
        }),
    )
    .unwrap();
    let group = e.scene.item(host).unwrap().mesh_stack.as_ref().unwrap().ops[1].selection[0].item;
    let mut rule = SelOp::new(SelKind::Distance {
        x: 0.,
        y: 0.,
        z: 0.,
        min: 0.,
        max: 2.,
    });
    rule.convert = Some(SelElement::Edge);
    rule.space = Some(SelectionSpace::World);
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::InGroup(group, Box::new(SelOpEdit::Add(rule))),
    })
    .unwrap();

    e.scene.new_mesh().unwrap();
    let parent = e.scene.items.last().unwrap().id;
    e.scene.item_mut(host).unwrap().parent = Some(parent);
    assert!(faces(&e, host) > 6);
    e.scene.item_mut(parent).unwrap().transform.translation = DVec3::splat(10.);
    assert_eq!(faces(&e, host), 6);
}

#[test]
fn grow_pattern_commands_and_scene_round_trip() {
    let (mut e, id) = editor();
    let cube = add(&mut e, id, "prim.cube.item", json!({}));
    let tri = add(&mut e, id, TRI, json!({}));
    selop(&mut e, tri, previous(cube, "capA")).unwrap();
    let run = |e: &mut Editor, name: &str, args: Value| {
        operandi_core::command_exec::run(e, name, args.as_object().unwrap()).unwrap();
    };
    run(
        &mut e,
        "selop.create",
        json!({"type":"operandi.growPattern.selop", "item":tri.text()}),
    );
    // The default keeps the starting cap and the opposite cap.
    assert_eq!(faces(&e, id), 8);
    run(
        &mut e,
        "selop.edit",
        json!({"item":tri.text(), "index":1,
        "values":{"steps":1, "offset":-1, "pattern":"100"}}),
    );
    // Only the four sides now triangulate.
    assert_eq!(faces(&e, id), 10);
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        doc["version"],
        operandi_core::scene_features::version_of("grow_pattern").unwrap()
    );
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    let reopened = Runtime::default()
        .current(&back, back.item(id).unwrap())
        .unwrap();
    assert_eq!(*reopened.mesh, *result(&e, id).mesh);
}
