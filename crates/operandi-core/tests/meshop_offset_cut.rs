//! Offset Cut as a Mesh Stack step (GitHub #928), and Select by Boolean
//! Seam, which hands its seam to a step above.
use crate::mesh_stack_tools::{add, ok, with_base};
use crate::offset_cut_shapes::{ball, cube, cylinder};
use glam::DVec3;
use operandi_core::mesh_stack::Evaluated;
use operandi_core::mesh_stack_editor::SelOpEdit;
use operandi_core::mesh_stack_items::BOOLEAN_OP;
use operandi_core::meshop_offset_cut::OFFSET_CUT_ID;
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::offset_cut::{OffsetCutSettings, offset_cut};
use operandi_core::scene_features::version_of;
use operandi_core::slicing::boolean_seam::boolean_seam;
use operandi_core::*;
use serde_json::json;

const WIDTH: f64 = 0.03;

/// A pillar with a pipe put through its side by a Boolean step.
fn drilled() -> (Editor, u64, u64) {
    let (mut e, pillar) = with_base(cylinder(48, 0.5, 2., 8));
    e.scene.new_mesh().unwrap();
    let ball_item = e.scene.items.last().unwrap().id;
    let cutter = ball(32, 16, 0.25);
    e.scene.item_mut(ball_item).unwrap().mesh = cutter.into();
    e.scene.item_mut(ball_item).unwrap().transform.translation = DVec3::X * 0.5;
    let values = json!({ "mode": 2, "driver": ball_item });
    add(&mut e, pillar, BOOLEAN_OP, values);
    (e, pillar, ball_item)
}
fn evaluated(e: &Editor, item: u64) -> Evaluated {
    (e.mesh_stack)
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
}
fn closed(m: &Mesh) -> bool {
    m.edge_counts().values().all(|&n| n == 2)
}
fn seam(m: &Mesh) -> Vec<(u32, u32)> {
    boolean_seam(m).unwrap().iter().copied().collect()
}
fn middle_of_seam(m: &Mesh) -> DVec3 {
    let seam = seam(m);
    let sum: DVec3 = seam.iter().map(|&(a, _)| m.vertices[a as usize]).sum();
    sum / seam.len() as f64
}

#[test]
fn the_step_cuts_the_tools_strip_along_the_seam() {
    let (mut e, item, _) = drilled();
    let before = ok(&e, item);
    let op = add(&mut e, item, OFFSET_CUT_ID, json!({}));
    assert_eq!(ok(&e, item).faces, before.faces, "no width, no strip");
    let values = json!({ "width": WIDTH, "rows": 3 })
        .as_object()
        .unwrap()
        .clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let settings = OffsetCutSettings {
        width: WIDTH,
        rows: 3,
        ..Default::default()
    };
    let tool = offset_cut(&before, &seam(&before), &settings).unwrap();
    let step = ok(&e, item);
    assert_eq!(step.faces, tool.mesh.faces);
    assert_eq!(step.vertices, tool.mesh.vertices);
    assert_eq!(seam(&step), tool.seam);
    assert!(closed(&step));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(ok(&e, item).faces, before.faces);
}

#[test]
fn the_strip_and_a_bevel_follow_the_cutter() {
    let (mut e, item, cutter) = drilled();
    add(&mut e, item, OFFSET_CUT_ID, json!({ "width": WIDTH }));
    let strip = ok(&e, item);
    let bevel = add(
        &mut e,
        item,
        "edge.bevel.item",
        json!({ "inset": WIDTH / 2. }),
    );
    let edit = SelOpEdit::Add(SelOp::new(SelKind::BooleanSeam {}));
    (e.dispatch(Command::MeshOpSelOp { op: bevel, edit })).unwrap();
    let bevelled = ok(&e, item);
    assert!(closed(&bevelled));
    // A round seam gives one new polygon for each of its edges.
    let made = bevelled.faces.len() - strip.faces.len();
    assert_eq!(made, seam(&strip).len());
    let at = |e: &Editor| middle_of_seam(&ok(e, item)).z;
    e.dispatch(Command::MeshOpDelete(vec![bevel])).unwrap();
    assert!(at(&e).abs() < 0.02);
    e.dispatch(Command::Undo).unwrap();
    e.scene.item_mut(cutter).unwrap().transform.translation.z = 0.4;
    assert!(closed(&ok(&e, item)));
    e.dispatch(Command::MeshOpDelete(vec![bevel])).unwrap();
    assert!((at(&e) - 0.4).abs() < 0.02, "{}", at(&e));
}

#[test]
fn without_a_seam_it_says_so_and_changes_nothing() {
    let base = cube(DVec3::ZERO, DVec3::ONE);
    let (mut e, item) = with_base(base.clone());
    let op = add(&mut e, item, OFFSET_CUT_ID, json!({ "width": WIDTH }));
    let out = evaluated(&e, item);
    assert_eq!(out.mesh.faces, base.faces);
    let said = format!("{:?}", out.statuses);
    assert!(said.contains("run a Boolean first"), "{said}");
    // Chosen edges need no Boolean: here the loop round the top.
    let top: Vec<String> = (base.edges().iter().enumerate())
        .filter(|&(_, &(a, b))| {
            base.vertices[a as usize].z > 0. && base.vertices[b as usize].z > 0.
        })
        .map(|(k, _)| k.to_string())
        .collect();
    crate::mesh_stack_tools::only(&mut e, op, &top.join(","));
    assert!(ok(&e, item).faces.len() > base.faces.len());
    let edit = |rows: u32| Command::MeshOpSet {
        op,
        values: json!({ "rows": rows }).as_object().unwrap().clone(),
    };
    assert!(e.dispatch(edit(0)).is_err());
    assert!(e.dispatch(edit(33)).is_err());
}

#[test]
fn a_tight_place_shows_a_note() {
    let (mut e, item, _) = drilled();
    add(&mut e, item, OFFSET_CUT_ID, json!({ "width": WIDTH }));
    let said = format!("{:?}", evaluated(&e, item).statuses);
    assert!(!said.contains("The strip is only"));
    // Two holes side by side, with room for only part of each strip.
    let mut pipes = cylinder(24, 0.1, 1., 1);
    let second = pipes.vertices.len() as u32;
    let beside: Vec<DVec3> = (pipes.vertices.iter())
        .map(|&p| p + DVec3::Y * 0.23)
        .collect();
    let again = (pipes.faces.iter()).map(|f| Face {
        vertices: f.vertices.iter().map(|v| v + second).collect(),
        ..f.clone()
    });
    let faces: Vec<Face> = pipes.faces.iter().cloned().chain(again).collect();
    pipes.vertices.extend(beside);
    pipes.faces = faces.into();
    let mut item_of = |m: Mesh| {
        e.scene.new_mesh().unwrap();
        let id = e.scene.items.last().unwrap().id;
        e.scene.item_mut(id).unwrap().mesh = m.into();
        id
    };
    let pipes = item_of(pipes);
    let slab = item_of(cube(DVec3::ZERO, DVec3::new(1., 1., 0.4)));
    let holes = json!({ "mode": 2, "driver": pipes });
    add(&mut e, slab, BOOLEAN_OP, holes);
    add(&mut e, slab, OFFSET_CUT_ID, json!({ "width": WIDTH }));
    let out = evaluated(&e, slab);
    assert!(closed(&out.mesh));
    let said = format!("{:?}", out.statuses);
    assert!(said.contains("The strip is only"), "{said}");
}

#[test]
fn a_saved_scene_keeps_the_step_and_its_version() {
    let (mut e, item, _) = drilled();
    let plain = persistence::encode(&e.scene).unwrap();
    let version = |text: &[u8]| -> u64 {
        let doc: serde_json::Value = serde_json::from_slice(text).unwrap();
        doc["version"].as_u64().unwrap()
    };
    let needs = u64::from(version_of("offset_cut_step").unwrap());
    assert!(version(&plain) < needs);
    let values = json!({ "width": WIDTH, "sides": 1, "flip": true, "rows": 2 });
    add(&mut e, item, OFFSET_CUT_ID, values);
    let saved = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&saved), needs);
    let opened = persistence::decode(&saved).unwrap();
    let stack = |s: &Scene| s.item(item).unwrap().mesh_stack.clone();
    assert_eq!(stack(&opened), stack(&e.scene));
}
