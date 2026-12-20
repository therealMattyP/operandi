//! Curve items as deformer sources (deformer sources step 5): Spline
//! Deformer, Bezier Deformer and Curve Constraint can follow a curve of
//! another mesh item, live where it sits and as its own stack shapes it.
use crate::mesh_stack_tools::{add, add_effector, cube, with_base};
use glam::DVec3;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::*;
use serde_json::{Value, json};

/// A 0.2 x 2 x 0.2 column standing on the origin (no curves of its own).
fn column() -> Mesh {
    let mut m = cube();
    for p in &mut m.vertices {
        *p = DVec3::new(p.x * 0.2, p.y * 2. + 1., p.z * 0.2);
    }
    m
}

/// The column, a separate curve item running through `curve`, and a
/// Spline Deformer (or `type_id`) on the column following it.
fn setup(type_id: &str, curve: &[DVec3]) -> (Editor, u64, u64, OpRef) {
    let (mut e, id) = with_base(column());
    e.scene.new_mesh().unwrap();
    let c = e.scene.items.last().unwrap().id;
    let points = Mesh {
        vertices: curve.to_vec(),
        ..Default::default()
    };
    let ids: Vec<u32> = (0..curve.len() as u32).collect();
    let made = curve_commands::make_curve(&points, &ids, false).unwrap().0;
    e.scene.item_mut(c).unwrap().mesh = made.into();
    let op = add(&mut e, id, type_id, json!({ "curveItem": c }));
    (e, id, c, op)
}

fn shown(e: &Editor, item: u64) -> Mesh {
    let s = e.evaluated(evaluate::Purpose::Final);
    s.item(item).unwrap().mesh.open().clone()
}

fn statuses(e: &Editor, item: u64) -> Vec<OpStatus> {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
        .statuses
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn query(e: &Editor) -> Value {
    let text = command_exec::answer(e, "operandi.curveDeformer.query", &Default::default())
        .expect("a query")
        .expect("it answers");
    serde_json::from_str(&text).unwrap()
}

/// Where the column lies along a curve on the X axis moved by `by`.
fn along_x(by: DVec3) -> Vec<DVec3> {
    column()
        .vertices
        .iter()
        .map(|was| DVec3::new(was.y, was.x, -was.z) + by)
        .collect()
}

fn near(got: &Mesh, want: &[DVec3]) {
    assert_eq!(got.vertices.len(), want.len());
    for (p, w) in got.vertices.iter().zip(want) {
        assert!(p.distance(*w) < 1e-9, "{p} vs {w}");
    }
}

const X_LINE: [DVec3; 2] = [DVec3::ZERO, DVec3::new(3., 0., 0.)];

#[test]
fn spline_deformer_follows_another_items_curve() {
    let (e, id, _, _) = setup("deform.spline.item", &X_LINE);
    near(&shown(&e, id), &along_x(DVec3::ZERO));
    assert_eq!(statuses(&e, id), vec![OpStatus::Ok]);
}

#[test]
fn bezier_deformer_takes_a_curve_item_too() {
    let (e, id, _, _) = setup("deform.bezier.item", &X_LINE);
    // The item's curve isn't a Bezier curve: Bezier Deformer leaves the
    // mesh alone and says why.
    assert_eq!(shown(&e, id), column());
    assert!(
        matches!(&statuses(&e, id)[0], OpStatus::Noted(n) if n[0].text.contains("no such curves"))
    );
}

#[test]
fn moving_the_curve_item_moves_the_mesh_with_it() {
    let (mut e, id, c, _) = setup("deform.spline.item", &X_LINE);
    let by = DVec3::new(0.5, 1., -2.);
    e.scene.item_mut(c).unwrap().transform.translation = by;
    near(&shown(&e, id), &along_x(by));
    // The deformed item's own place doesn't matter: the curve is read
    // where it sits relative to it.
    e.scene.item_mut(id).unwrap().transform.translation = by;
    near(&shown(&e, id), &along_x(DVec3::ZERO));
}

#[test]
fn an_animated_curve_item_is_followed_frame_by_frame() {
    let (mut e, id, c, _) = setup("deform.spline.item", &X_LINE);
    ok(&mut e, "operandi.time.set frame:0");
    ok(&mut e, &format!("operandi.key.set channels:{c}:pos.Y"));
    ok(&mut e, "operandi.time.set frame:10");
    let mut transform = e.scene.item(c).unwrap().transform.clone();
    transform.translation.y = 2.;
    e.dispatch(Command::ItemTransform { item: c, transform })
        .unwrap();
    near(&shown(&e, id), &along_x(DVec3::Y * 2.));
    ok(&mut e, "operandi.time.set frame:0");
    near(&shown(&e, id), &along_x(DVec3::ZERO));
}

#[test]
fn the_curve_items_own_stack_counts() {
    let (mut e, id, c, _) = setup("deform.spline.item", &X_LINE);
    add_effector(&mut e, c, "deform.transform.item", json!({ "posZ": 1.5 }));
    near(&shown(&e, id), &along_x(DVec3::Z * 1.5));
}

#[test]
fn curve_constraint_pulls_onto_another_items_curve() {
    // A curve up the Y axis, as the batch 13 test, but in its own item,
    // then moved 1 m along X: the column is pulled half way onto it.
    let (mut e, id, c, op) = setup("deform.curveConstraint.item", &[DVec3::ZERO, DVec3::Y * 3.]);
    e.dispatch(Command::MeshOpSet {
        op,
        values: json!({ "strength": 0.5 }).as_object().unwrap().clone(),
    })
    .unwrap();
    e.scene.item_mut(c).unwrap().transform.translation = DVec3::X;
    let out = shown(&e, id);
    for (p, was) in out.vertices.iter().zip(&column().vertices) {
        let onto = DVec3::new(1., was.y, 0.);
        assert!(p.distance(was.lerp(onto, 0.5)) < 1e-9, "{p}");
    }
}

#[test]
fn own_curves_still_work_and_their_points_stay() {
    // The old way, no Curve Item: a column with its own curve.
    let mut m = column();
    let n = m.vertices.len();
    m.vertices.extend_from_slice(&X_LINE);
    let m = curve_commands::make_curve(&m, &[n as u32, n as u32 + 1], false)
        .unwrap()
        .0;
    let (mut e, id) = with_base(m.clone());
    add(&mut e, id, "deform.spline.item", json!({}));
    let out = shown(&e, id);
    near(
        &Mesh {
            vertices: out.vertices[..n].to_vec(),
            ..Default::default()
        },
        &along_x(DVec3::ZERO),
    );
    assert_eq!(out.vertices[n..], m.vertices[n..], "the curve stays");
}

#[test]
fn deleting_the_curve_item_passes_the_mesh_through() {
    let (mut e, id, c, _) = setup("deform.spline.item", &X_LINE);
    e.scene.select_item(Some(c));
    e.dispatch(Command::DeleteItems(Default::default()))
        .unwrap();
    assert!(e.scene.item(c).is_none());
    assert_eq!(shown(&e, id), column(), "no crash, the mesh as it was");
    let q = query(&e);
    assert_eq!(q["steps"][0]["item"], id);
    // Undo brings the curve item, and the bend, back.
    e.dispatch(Command::Undo).unwrap();
    near(&shown(&e, id), &along_x(DVec3::ZERO));
}

#[test]
fn a_missing_curve_item_notes_the_problem() {
    let (mut e, id, c, op) = setup("deform.spline.item", &X_LINE);
    e.scene.items.retain(|i| i.id != c);
    assert_eq!(shown(&e, id), column());
    assert!(
        matches!(&statuses(&e, id)[0], OpStatus::Noted(n) if n[0].problem),
        "{:?}",
        statuses(&e, id)
    );
    let q = query(&e);
    assert_eq!(q["steps"][0]["source"], "missing");
    assert_eq!(q["steps"][0]["deformer"], op.text());
}

#[test]
fn the_curve_item_survives_save_and_reopen() {
    let (mut e, id, c, _) = setup("deform.spline.item", &X_LINE);
    e.scene.item_mut(c).unwrap().transform.translation = DVec3::Y;
    let before = shown(&e, id);
    let scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    let values = scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0]
        .kind
        .values();
    assert_eq!(values["curveItem"], c);
    let reopened = Editor {
        scene,
        ..Default::default()
    };
    near(&shown(&reopened, id), &before.vertices);
}

#[test]
fn scenes_saved_before_curve_items_still_load() {
    // A file from before the Curve Item: its values have no curveItem.
    let mut m = column();
    let n = m.vertices.len();
    m.vertices.extend_from_slice(&X_LINE);
    let m = curve_commands::make_curve(&m, &[n as u32, n as u32 + 1], false)
        .unwrap()
        .0;
    let (mut e, id) = with_base(m);
    add(&mut e, id, "deform.spline.item", json!({}));
    let before = shown(&e, id);
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    // Take every curveItem back out, as a file from before it.
    fn strip(v: &mut Value) -> usize {
        match v {
            Value::Object(m) => {
                let here = usize::from(m.remove("curveItem").is_some());
                here + m.values_mut().map(strip).sum::<usize>()
            }
            Value::Array(a) => a.iter_mut().map(strip).sum(),
            _ => 0,
        }
    }
    let mut file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(strip(&mut file), 1, "the step wrote its curveItem");
    let old = serde_json::to_vec(&file).unwrap();
    let reopened = Editor {
        scene: persistence::decode(&old).unwrap(),
        ..Default::default()
    };
    let values = reopened
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .kind
        .values();
    assert_eq!(values["curveItem"], 0, "read as none");
    assert_eq!(shown(&reopened, id), before);
}

#[test]
fn commands_set_clear_and_query_the_curve_item() {
    let (mut e, id, c, op) = setup("deform.spline.item", &X_LINE);
    let deformer = op.text();
    ok(
        &mut e,
        &format!("operandi.curveDeformer.clearCurve deformer:{deformer}"),
    );
    assert_eq!(shown(&e, id), column(), "own curves: none, so nothing");
    let q = query(&e);
    assert_eq!(q["steps"][0]["source"], "own");
    ok(
        &mut e,
        &format!("operandi.curveDeformer.setCurve deformer:{deformer} curve:{c}"),
    );
    near(&shown(&e, id), &along_x(DVec3::ZERO));
    let q = query(&e);
    let step = &q["steps"][0];
    assert_eq!(step["source"], "item");
    assert_eq!(step["curveItem"], c);
    assert_eq!(step["curves"], 1);
    assert_eq!(step["type"], "deform.spline.item");
    // Each is one undo step.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(query(&e)["steps"][0]["source"], "own");
    // Refusals: itself, a non-mesh, a non-curve deformer.
    let refused = |e: &mut Editor, line: &str| {
        command_line::run_line(e, line)
            .expect("headless")
            .expect_err(line)
    };
    let own = refused(
        &mut e,
        &format!("operandi.curveDeformer.setCurve deformer:{deformer} curve:{id}"),
    );
    assert!(own.contains("another item"), "{own}");
    ok(&mut e, "item.create camera");
    let loc = e.scene.selection.item.unwrap();
    assert!(e.scene.item(loc).is_some_and(|i| !i.is_mesh()));
    let not_mesh = refused(
        &mut e,
        &format!("operandi.curveDeformer.setCurve deformer:{deformer} curve:{loc}"),
    );
    assert!(not_mesh.contains("isn't a mesh"), "{not_mesh}");
    let other = add(&mut e, id, "deform.transform.item", json!({}));
    let wrong = refused(
        &mut e,
        &format!(
            "operandi.curveDeformer.clearCurve deformer:{}",
            other.text()
        ),
    );
    assert!(wrong.contains("Only a Spline Deformer"), "{wrong}");
}
