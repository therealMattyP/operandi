//! A kit updated while a scene uses its Mesh Stack step: the new version's
//! fields work without a restart, and the scene's values stay.
use operandi_core::kits::kit_manifest::KitManifest;
use operandi_core::kits::kit_meshop::{register_kit_ops, set_kit_on, set_runner, type_id};
use operandi_core::mesh_stack::OpKind;
use operandi_core::meshop_types::{op_def, op_defs};
use operandi_core::{Command, Editor, evaluate::Purpose};
use serde_json::json;

fn manifest(kit: &str, meshops: &str) -> KitManifest {
    KitManifest::parse(&format!(
        "[kit]\nid = \"{kit}\"\nname = \"Test\"\nversion = \"1.0.0\"\napi_version = 2\n\
         licence = \"MIT\"\n[python]\n{meshops}"
    ))
    .unwrap()
}

const HEIGHT: &str =
    "[[meshop.field]]\nkey = \"height\"\nlabel = \"Height\"\nkind = \"distance\"\ndefault = 2.0\n";
const STRENGTH: &str = "[[meshop.field]]\nkey = \"strength\"\nlabel = \"Strength\"\nkind = \"percent\"\ndefault = 0.5\n";

fn step(name: &str, label: &str, fields: &str) -> String {
    format!("[[meshop]]\nname = \"{name}\"\nlabel = \"{label}\"\n{fields}")
}

fn install(kit: &str, meshops: &str) {
    let problems = register_kit_ops(kit, "Test", &manifest(kit, meshops).meshops);
    assert!(problems.is_empty(), "{problems:?}");
}

/// Lifts every point by height times strength; without a strength, by height.
fn lift() {
    set_runner(Box::new(|call| {
        let height = call.values["height"].as_f64().ok_or("no height")?;
        let strength = call.values.get("strength").and_then(|v| v.as_f64());
        let mut mesh = call.mesh.clone();
        for p in &mut mesh.points {
            p[1] += height * strength.unwrap_or(1.0);
        }
        Ok(mesh)
    }));
}

fn triangle() -> (Editor, u64) {
    let mut e = Editor::default();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .unwrap()
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    e.set_mesh_data(None, points, Some(vec![vec![0, 1, 2]]))
        .unwrap();
    (e, id)
}

fn kind(e: &Editor, id: u64) -> OpKind {
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    stack.ops[0].kind.clone()
}

fn height(e: &Editor, id: u64) -> f64 {
    e.mesh_stack.forget_results();
    let shown = e.evaluated(Purpose::Final);
    shown.item(id).unwrap().mesh.open().vertices[0].y
}

#[test]
fn an_updated_kit_brings_its_new_fields_to_steps_already_in_the_scene() {
    let kit = "test_update_fields";
    lift();
    install(kit, &step("lift", "Lift", HEIGHT));
    set_kit_on(kit, true);
    let (mut e, id) = triangle();
    let lift = type_id(kit, "lift");
    e.dispatch(Command::MeshOpCreate(lift.clone())).unwrap();
    assert_eq!(height(&e, id), 2.0);

    install(
        kit,
        &step("lift", "Lift Up", &format!("{HEIGHT}{STRENGTH}")),
    );
    let def = op_def(&lift).unwrap();
    assert_eq!(def.label(), "Lift Up");
    assert_eq!(def.fields().len(), 2);
    assert_eq!(op_defs().iter().filter(|d| d.id() == lift).count(), 1);
    let now = kind(&e, id);
    assert_eq!(now.values(), json!({"height": 2.0, "strength": 0.5}));
    assert_eq!(height(&e, id), 1.0, "runs with the new field's default");
    let changes = json!({"strength": 1.0});
    let set = now.with_values(changes.as_object().unwrap()).unwrap();
    assert_eq!(set.values(), json!({"height": 2.0, "strength": 1.0}));
    set_kit_on(kit, false);
}

#[test]
fn a_step_whose_value_is_gone_says_so_and_keeps_its_values() {
    let kit = "test_update_removed";
    let both = step("lift", "Lift", &format!("{HEIGHT}{STRENGTH}"));
    install(kit, &both);
    let (mut e, id) = triangle();
    e.dispatch(Command::MeshOpCreate(type_id(kit, "lift")))
        .unwrap();
    let before = kind(&e, id).values();

    install(kit, &step("lift", "Lift", HEIGHT));
    let now = kind(&e, id);
    let OpKind::Placeholder { reason, .. } = now.revived().into_owned() else {
        panic!("reads as if nothing was lost");
    };
    assert!(reason.contains("strength"), "{reason}");
    assert_eq!(now.values(), before);

    install(kit, &both);
    assert!(matches!(kind(&e, id).revived().as_ref(), OpKind::Op { .. }));
}

#[test]
fn an_updated_kit_adds_and_drops_steps_and_leaves_other_kits_alone() {
    let (kit, other) = ("test_update_list", "test_update_other");
    let two = [step("one", "One", HEIGHT), step("two", "Two", HEIGHT)].concat();
    install(kit, &two);
    install(other, &step("one", "Other", HEIGHT));
    install(
        kit,
        &[step("two", "Two", HEIGHT), step("three", "Three", HEIGHT)].concat(),
    );
    assert!(op_def(&type_id(kit, "one")).is_none());
    assert!(op_def(&type_id(kit, "two")).is_some());
    assert!(op_def(&type_id(kit, "three")).is_some());
    assert_eq!(op_def(&type_id(other, "one")).unwrap().label(), "Other");
    install(kit, "");
    assert!(op_defs().iter().all(|d| !d.id().starts_with(kit)));
}
