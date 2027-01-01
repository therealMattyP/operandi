//! Item kinds from kits (`[[item]]`, kits::kit_items; renderer kits
//! slice C): a turned-on kit's kind can be added with item.create, its
//! values set with item.channel (one undo step each), saved and reopened,
//! and listed in operandi.scene.snapshot. Without the kit the item keeps
//! its values read-only (KIT-1).
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_items::{self, KitItemKind};
use operandi_core::*;
use serde_json::json;

/// The kit id these tests use (no other test turns it on).
const KIT: &str = "octtest";

const MANIFEST: &str = r#"
[kit]
id = "octtest"
name = "Octane Test"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"

[[item]]
name = "light"
label = "Octane Light"
size = [0.5, 0.5, 0.5]

  [[item.field]]
  key = "power"
  label = "Power"
  kind = "number"
  default = 10.0

  [[item.field]]
  key = "kind"
  label = "Kind"
  kind = "choice"
  choices = ["Quad", "Sphere"]

  [[item.field]]
  key = "visible"
  label = "Visible to Camera"
  kind = "check"
  default = true
"#;

fn kinds() -> Vec<KitItemKind> {
    let m = KitManifest::parse(MANIFEST).unwrap();
    m.items
        .iter()
        .map(|d| KitItemKind::new(KIT, &m.kit.name, d))
        .collect()
}

/// Turn the test kit's kinds on (the table is shared, so every test sets
/// the same one).
fn kit_on() {
    kit_items::set_kit_item_kinds(kinds());
}

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a command line")
}

fn light(e: &Editor) -> &Item {
    e.scene
        .items
        .iter()
        .find(|i| i.kit.as_ref().is_some_and(|k| k.kind == "octtest.light"))
        .expect("the kit item")
}

#[test]
fn item_create_adds_the_kits_kind_with_defaults() {
    kit_on();
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    line(&mut e, "item.create octtest.light").unwrap();
    let item = light(&e);
    assert_eq!(item.name, "Octane Light");
    assert_eq!(e.scene.selection.item, Some(item.id));
    let k = item.kit.as_deref().unwrap();
    assert!(k.installed());
    assert_eq!(k.version, 1);
    assert_eq!(k.values, json!({"power": 10.0, "kind": 0, "visible": true}));
    assert!(item.mesh.vertices.is_empty());
    // One undo step takes it away.
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.items.iter().all(|i| i.kit.is_none()));
}

#[test]
fn unknown_kit_types_are_refused() {
    kit_on();
    let mut e = Editor::default();
    assert!(line(&mut e, "item.create octtest.nothing").is_err());
}

#[test]
fn item_channel_sets_a_value_as_one_undo_step() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "item.create octtest.light").unwrap();
    let id = light(&e).id;
    line(&mut e, &format!("item.channel power 25 item:{id}")).unwrap();
    line(&mut e, &format!("item.channel kind Sphere item:{id}")).unwrap();
    let values = &light(&e).kit.as_deref().unwrap().values;
    assert_eq!(values["power"], json!(25.0));
    assert_eq!(values["kind"], json!(1));
    // Values that don't fit their field are refused, and change nothing.
    assert!(line(&mut e, &format!("item.channel kind Cone item:{id}")).is_err());
    assert!(line(&mut e, &format!("item.channel power lots item:{id}")).is_err());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(light(&e).kit.as_deref().unwrap().values["kind"], json!(0));
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(light(&e).kit.as_deref().unwrap().values["kind"], json!(1));
    // Readable as a channel too.
    let read = line(&mut e, &format!("item.channel power ? item:{id}")).unwrap();
    assert_eq!(read.as_deref(), Some("25.0"));
}

#[test]
fn a_kit_item_saves_and_reopens_with_its_values() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "item.create octtest.light").unwrap();
    let id = light(&e).id;
    line(&mut e, &format!("item.channel power 3.5 item:{id}")).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.item(id).unwrap().kit, light(&e).kit);
}

#[test]
fn the_snapshot_lists_kit_items() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "item.create octtest.light").unwrap();
    let id = light(&e).id;
    line(&mut e, &format!("item.channel power 7 item:{id}")).unwrap();
    let text = scene_snapshot::answer(&e, "operandi.scene.snapshot", &Default::default())
        .unwrap()
        .unwrap();
    let s: serde_json::Value = serde_json::from_str(&text).unwrap();
    let item = &s["kit_items"][0];
    assert_eq!(item["id"], json!(id));
    assert_eq!(item["kit"], json!("octtest"));
    assert_eq!(item["kind"], json!("octtest.light"));
    assert_eq!(item["values"]["power"], json!(7.0));
    assert_eq!(item["visible"], json!(true));
    assert!(item["world"].is_array());
}

#[test]
fn manifests_with_bad_item_kinds_are_refused() {
    let bad = |from: &str, to: &str| KitManifest::parse(&MANIFEST.replace(from, to)).is_err();
    assert!(bad("api_version = 3", "api_version = 2"));
    assert!(bad("name = \"light\"", "name = \"Light\""));
    assert!(bad("size = [0.5, 0.5, 0.5]", "size = [0.5, 0.0, 0.5]"));
    assert!(bad(
        "kind = \"choice\"\n  choices = [\"Quad\", \"Sphere\"]",
        "kind = \"choice\""
    ));
    assert!(bad("default = 10.0", "default = \"bright\""));
}

#[test]
fn a_kit_value_change_settles_a_dragged_tool() {
    // UIC-307: the kit item's Properties fields are lit with a tool on.
    // The change settles the drag as its own step, runs as the next, and
    // the tool starts again.
    kit_on();
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = e.scene.selection.item.unwrap();
    line(&mut e, "item.create octtest.light").unwrap();
    let id = light(&e).id;
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItem(Some(mesh))).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let start = e.history.undo.len();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = glam::DVec3::X;
    e.dispatch(Command::Preview(p)).unwrap();
    let moved = e.scene.item(mesh).unwrap().transform.clone();
    e.dispatch(Command::SetKitItemValue {
        item: id,
        key: "power".into(),
        value: json!(25.0),
    })
    .unwrap();
    let live = e.session.live.as_ref().expect("Move starts again");
    assert_eq!(live.tool, Tool::Move);
    assert_eq!(live.params.delta, glam::DVec3::ZERO);
    assert_eq!(e.history.undo.len(), start + 2);
    assert_eq!(e.scene.item(mesh).unwrap().transform, moved);
    assert_eq!(
        light(&e).kit.as_deref().unwrap().values["power"],
        json!(25.0)
    );
    // Undo takes back the value only, then the move.
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        light(&e).kit.as_deref().unwrap().values["power"],
        json!(10.0)
    );
    assert_eq!(e.scene.item(mesh).unwrap().transform, moved);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(mesh).unwrap().transform != moved);
}

#[test]
fn an_api3_item_kind_cant_draw_itself() {
    let drawn = MANIFEST.replace(
        "size = [0.5, 0.5, 0.5]",
        "size = [0.5, 0.5, 0.5]\ndraw = \"draw_light\"",
    );
    let error = KitManifest::parse(&drawn).unwrap_err();
    assert!(error.contains("API 4"), "{error}");
    let timed = MANIFEST.replace(
        "size = [0.5, 0.5, 0.5]",
        "size = [0.5, 0.5, 0.5]\ndraw_time = true",
    );
    assert!(KitManifest::parse(&timed).is_err());
    let inputs = MANIFEST.replace(
        "size = [0.5, 0.5, 0.5]",
        "size = [0.5, 0.5, 0.5]\ndraw_inputs = [\"children\"]",
    );
    assert!(KitManifest::parse(&inputs).is_err());
}

#[test]
fn an_api4_kits_kinds_join_the_table_while_its_worker_is_on() {
    let m = KitManifest::parse(MANIFEST).unwrap();
    let kinds: Vec<_> = m
        .items
        .iter()
        .map(|d| KitItemKind::new("worker_kinds_test", "Worker", d))
        .collect();
    kit_items::set_worker_item_kinds("worker_kinds_test", kinds);
    assert!(kit_items::kind("worker_kinds_test.light").is_some());
    assert!(
        kit_items::kit_item_kinds()
            .iter()
            .any(|k| k.id == "worker_kinds_test.light")
    );
    kit_items::set_worker_item_kinds("worker_kinds_test", Vec::new());
    assert!(kit_items::kind("worker_kinds_test.light").is_none());
}
