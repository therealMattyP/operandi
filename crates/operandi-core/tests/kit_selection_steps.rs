//! `[[selection_op]]`: a kit's rule on a Mesh Stack step's Selection. The
//! kits here are Rust that speaks the packet; a real one's Python is tested
//! with the interpreter.
use operandi_core::command_line::run_line;
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::kits::kit_meshop_bulk::{MeshCall, MeshRunner};
use operandi_core::kits::kit_selection_op::KitSelectionOps;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{Blend, SelKind};
use operandi_core::{Command, Editor, evaluate::Purpose};
use operandi_kit_api::mesh_packet::{Label, MAIN, Packet, Writer, domain, stream};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type Bytes = Box<dyn AsRef<[u8]>>;
type Answer = fn(&Packet<'_>) -> Result<Bytes, String>;

fn contract(kit: &str, op: &str) -> Result<KitContract, String> {
    KitContract::parse(&format!(
        r#"
[kit]
id = "{kit}"
name = "Sorter"
version = "1.0.0"
api_version = 4
licence = "MIT"
[[selection_op]]
id = "far"
label = "Select Far Ones"
callback = "far"
{op}
[[selection_op.field]]
key = "reach"
label = "Reach"
kind = "distance"
default = 1.5
"#
    ))
}

fn on(kit: &str, op: &str, run: Box<MeshRunner>) -> KitSelectionOps {
    let contract = contract(kit, op).unwrap();
    KitSelectionOps::register(&contract.kit, &contract.selection_ops, run)
}

fn picks(packet: &Packet<'_>, domain: u32, numbers: impl IntoIterator<Item = u32>) -> Bytes {
    let mut out = Writer::new(packet.basis, 1);
    let rows: Vec<[u32; 1]> = numbers.into_iter().map(|n| [n]).collect();
    out.write(Label::new(MAIN, stream::SELECTED, domain), rows);
    Box::new(out.finish())
}

/// The points further along X than Reach.
fn far(call: MeshCall<'_>) -> Result<Bytes, String> {
    assert_eq!(call.callback, "far");
    let packet = Packet::read(&call.packet)?;
    let reach = call.values["reach"].as_f64().unwrap();
    let points = packet.rows::<f64, 3>(packet.find(MAIN, stream::POSITIONS).unwrap())?;
    let far = (0..).zip(points).filter(|(_, p)| p[0] > reach);
    Ok(picks(&packet, domain::POINT, far.map(|(n, _)| n)))
}

const POINTS: &str = "picks = \"points\"";

/// Four squares in a row along X, with a step that turns the chosen ones
/// to the material "Picked".
fn row() -> (Editor, OpRef) {
    let mut e = Editor::default();
    run_line(&mut e, "mesh.new").unwrap().unwrap();
    let id = e.scene.selection.item.unwrap();
    let points = (0..5).flat_map(|x| [[f64::from(x), 0., 0.], [f64::from(x), 1., 0.]]);
    let squares = (0..4u32).map(|x| vec![2 * x, 2 * x + 2, 2 * x + 3, 2 * x + 1]);
    e.set_mesh_data(None, points.collect(), Some(squares.collect()))
        .unwrap();
    e.dispatch(Command::MeshOpCreate("pmodel.materialTag.item".into()))
        .unwrap();
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let op = OpRef {
        item: id,
        op: stack.ops[0].id,
    };
    e.dispatch(Command::MeshOpSet {
        op,
        values: [("materialName".into(), json!("Picked"))]
            .into_iter()
            .collect(),
    })
    .unwrap();
    (e, op)
}

fn line(e: &mut Editor, line: &str) {
    run_line(e, line).unwrap().unwrap();
}

/// `selop.edit` with new values for row `index`.
fn edit(e: &mut Editor, index: usize, values: serde_json::Value) -> Result<(), String> {
    let args = json!({ "index": index, "values": values });
    let args = args.as_object().unwrap();
    operandi_core::command_exec::run(e, "selop.edit", args).map(|_| ())
}

/// The squares the step worked on.
fn picked(e: &Editor, op: OpRef) -> Vec<usize> {
    let shown = e.evaluated(Purpose::Final);
    let mesh = shown.item(op.item).unwrap().mesh.open().clone();
    let on = |f: &usize| &*mesh.faces[*f].material == "Picked";
    (0..mesh.faces.len()).filter(on).collect()
}

fn failure(e: &Editor, op: OpRef) -> String {
    let item = e.scene.item(op.item).unwrap();
    let statuses = e.mesh_stack.current(&e.scene, item).unwrap().statuses;
    match &statuses[0] {
        OpStatus::Failed(why) => why.clone(),
        other => panic!("{other:?}"),
    }
}

fn kind(e: &Editor) -> SelKind {
    e.scene.selection_items.items[0].kind.clone()
}

#[test]
fn a_kits_rule_picks_what_a_step_works_on() {
    let _on = on("sorter", POINTS, Box::new(far));
    let (mut e, op) = row();
    line(&mut e, "selop.create type:sorter.far.selop");
    // Points at 2, 3 and 4: the squares with all their points there.
    assert_eq!(picked(&e, op), [2, 3]);
    edit(&mut e, 0, json!({"reach": 2.5})).unwrap();
    assert_eq!(picked(&e, op), [3]);
    edit(&mut e, 0, json!({"invert": true})).unwrap();
    assert_eq!(picked(&e, op), [0, 1, 2]);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(picked(&e, op), [2, 3]);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(picked(&e, op), [3]);

    // Wrong values and names are refused, and change nothing.
    let error = edit(&mut e, 0, json!({"reach": "far"})).unwrap_err();
    assert!(error.contains("reach must be a distance"), "{error}");
    for key in ["width", "op", "kit", "values", "type"] {
        let error = edit(&mut e, 0, json!({ key: "x" })).unwrap_err();
        assert!(error.contains("has no value"), "{error}");
    }
    assert_eq!(picked(&e, op), [3]);
}

#[test]
fn the_rule_is_told_the_selection_below_in_its_own_kind() {
    let grow = |call: MeshCall<'_>| {
        let packet = Packet::read(&call.packet)?;
        let below = packet.find(MAIN, stream::SELECTED).ok_or("no selection")?;
        assert_eq!(below.domain, domain::POLYGON);
        let below = packet.rows::<u32, 1>(below)?.map(|[f]| f);
        let next: Vec<u32> = below.filter(|&f| f < 3).map(|f| f + 1).collect();
        Ok(picks(&packet, domain::POLYGON, next))
    };
    let _on = on("grower", "blend = \"override\"", Box::new(grow));
    let (mut e, op) = row();
    line(&mut e, "selop.create type:grower.far.selop");
    let bottom = e.scene.item(op.item).unwrap().mesh_stack.as_ref().unwrap();
    assert_eq!(bottom.ops[0].selection[0].blend, Blend::Override);
    // Nothing is below it.
    assert_eq!(picked(&e, op), [0usize; 0]);
    line(&mut e, "selop.create type:index.selop.item");
    edit(&mut e, 1, json!({"index": "1"})).unwrap();
    line(&mut e, "selop.edit index:1 position:0");
    assert_eq!(picked(&e, op), [2]);
}

#[test]
fn a_scene_keeps_the_step_without_its_kit() {
    let kit = on("goes", POINTS, Box::new(far));
    let (mut e, op) = row();
    line(&mut e, "selop.create type:goes.far.selop");
    edit(&mut e, 0, json!({"reach": 2.5})).unwrap();
    assert_eq!(picked(&e, op), [3]);
    let version = operandi_core::scene_features::version_of("kit_selection_ops").unwrap();
    let bytes = operandi_core::persistence::encode(&e.scene).unwrap();
    let text: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(text["version"], json!(version));

    drop(kit);
    assert_eq!(picked(&e, op), [0usize; 0]);
    assert_eq!(failure(&e, op), "“Select Far Ones” needs the kit Sorter on");
    let opened = Editor {
        scene: operandi_core::persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(kind(&opened), kind(&e));
    let again = operandi_core::persistence::encode(&opened.scene).unwrap();
    assert_eq!(again, bytes, "saved as it was");

    let _on = on("goes", POINTS, Box::new(far));
    assert_eq!(picked(&opened, op), [3]);
    assert_eq!(picked(&e, op), [3], "it runs again by itself");
}

#[test]
fn the_kit_is_asked_once_and_never_while_drawing() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let counted = move |call: MeshCall<'_>| {
        count.fetch_add(1, Ordering::SeqCst);
        far(call)
    };
    let _on = on("counted", POINTS, Box::new(counted));
    let (mut e, op) = row();
    line(&mut e, "selop.create type:counted.far.selop");
    e.meshop_select_row(Some((op, 0)), false).unwrap();
    assert!(e.sel_row_result().is_none());
    assert_eq!(asked.load(Ordering::SeqCst), 0, "drawing doesn't wait");
    assert_eq!(picked(&e, op), [2, 3]);
    let once = asked.load(Ordering::SeqCst);
    assert_eq!(once, 1);
    for _ in 0..3 {
        let (item, _, polygons) = e.sel_row_result().unwrap();
        assert_eq!((item, polygons), (op.item, vec![2, 3]));
    }
    assert_eq!(asked.load(Ordering::SeqCst), once);
}

#[test]
fn a_rule_that_follows_time_runs_again_when_it_moves() {
    let timed = |call: MeshCall<'_>| {
        let packet = Packet::read(&call.packet)?;
        let n = call.time.ok_or("no time")?;
        Ok(picks(&packet, domain::POLYGON, [n as u32]))
    };
    let _on = on(
        "timed",
        "picks = \"polygons\"\ntime = true",
        Box::new(timed),
    );
    let (mut e, op) = row();
    line(&mut e, "selop.create type:timed.far.selop");
    assert_eq!(picked(&e, op), [0]);
    for second in [2, 3, 1] {
        line(&mut e, &format!("operandi.time.set time:{second}"));
        assert_eq!(picked(&e, op), [second as usize]);
    }

    // Without `time = true` it isn't told.
    let _on = on("untimed", "picks = \"polygons\"", Box::new(timed));
    let (mut e, op) = row();
    line(&mut e, "selop.create type:untimed.far.selop");
    picked(&e, op);
    assert!(failure(&e, op).contains("no time"));
}

#[test]
fn world_space_measures_the_mesh_where_it_stands() {
    let _on = on("placed", "picks = \"points\"\nspace = true", Box::new(far));
    let (mut e, op) = row();
    let item = e.scene.item_mut(op.item).unwrap();
    item.transform.translation.x = 1.;
    line(&mut e, "selop.create type:placed.far.selop");
    assert_eq!(picked(&e, op), [2, 3]);
    line(&mut e, "selop.edit index:0 space:world");
    assert_eq!(picked(&e, op), [1, 2, 3]);
}

#[test]
fn an_answer_that_makes_no_sense_fails_the_step_alone() {
    let cases: [(&str, Answer, &str); 4] = [
        (
            "outside",
            |p| Ok(picks(p, domain::POLYGON, [9])),
            "polygon 9, but its mesh has 4",
        ),
        (
            "otherkind",
            |p| Ok(picks(p, domain::POINT, [0])),
            "points, not polygons",
        ),
        (
            "nothing",
            |p| Ok(Box::new(Writer::new(p.basis, 1).finish())),
            "didn't say what it picks",
        ),
        ("raises", |_| Err("ValueError: no".into()), "ValueError: no"),
    ];
    for (id, run, expected) in cases {
        let run = move |call: MeshCall<'_>| run(&Packet::read(&call.packet)?);
        let _on = on(id, "", Box::new(run));
        let (mut e, op) = row();
        line(&mut e, &format!("selop.create type:{id}.far.selop"));
        assert_eq!(picked(&e, op), [0usize; 0]);
        let error = failure(&e, op);
        assert!(error.contains(expected), "{error}");
        assert!(error.starts_with("“Select Far Ones”"), "{error}");
    }
}

#[test]
fn a_rule_works_inside_a_selection_group() {
    let _on = on("grouped", POINTS, Box::new(far));
    let (mut e, op) = row();
    line(&mut e, "selop.create type:grouped.far.selop");
    e.dispatch(Command::MeshOpSelOp {
        op,
        edit: SelOpEdit::Group(None, vec![0]),
    })
    .unwrap();
    assert_eq!(picked(&e, op), [2, 3]);
}

#[test]
fn command_help_lists_the_rule_and_its_values() {
    let _on = on("helped", POINTS, Box::new(far));
    let help = operandi_core::command_exec::help(&row().0, Some("helped.far.selop"))
        .unwrap()
        .to_string();
    for word in ["Select Far Ones", "reach", "number, metres", "1.5"] {
        assert!(help.contains(word), "{word}: {help}");
    }
}

#[test]
fn a_manifest_that_is_wrong_says_why() {
    let cases = [
        ("picks = \"items\"", "unknown variant"),
        ("blend = \"mix\"", "unknown variant"),
        ("effect = \"mesh\"", "unknown field"),
        (
            "[[selection_op.field]]\nkey = \"invert\"\nlabel = \"I\"\nkind = \"check\"",
            "can't be named invert",
        ),
        (
            "[[selection_op.field]]\nkey = \"to\"\nlabel = \"To\"\nkind = \"item\"",
            "has kind \"item\"",
        ),
        (
            "[[selection_op]]\nid = \"far\"\nlabel = \"B\"\ncallback = \"b\"",
            "listed twice",
        ),
        (
            "[[selection_op]]\nid = \"Near\"\nlabel = \"B\"\ncallback = \"b\"",
            "lower-case",
        ),
        (
            "[[selection_op]]\nid = \"near\"\nlabel = \"\"\ncallback = \"b\"",
            "needs a label",
        ),
        (
            "[[selection_op]]\nid = \"near\"\nlabel = \"B\"\ncallback = \"b c\"",
            "callback name",
        ),
    ];
    for (more, expected) in cases {
        let error = contract("wrong", more).unwrap_err();
        assert!(error.contains(expected), "{more}: {error}");
    }
}
