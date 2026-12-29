//! A kit's falloff on Mesh Stack operations (`meshop_kit_falloff.rs`), and
//! in files.
//!
//! Acceptance criteria:
//! 1. An added row weighs the operation; adding and editing are one undo
//!    step each, by command too.
//! 2. Invert, Blend and Enable are the row's, and moving the falloff item
//!    moves the shape.
//! 3. While the kit is off the row is left out, and the operation says so.
//! 4. A function that fails is the operation's error.
//! 5. Save and reopen keep every value, also while the kit is missing.
use crate::kit_falloffs::{on, ramp};
use crate::mesh_stack_tools::{add, cube, with_base};
use glam::DVec3;
use operandi_core::kit_falloff_weights::WeightsRunner;
use operandi_core::kit_falloffs::{KitFalloff, KitFalloffs};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_core::*;
use serde_json::{Value, json};

/// Push 0.1·√3: a cube corner at weight w moves 0.1·√3·w outward.
const PUSH: f64 = 0.1 * 1.732_050_807_568_877_2;

struct Pushed {
    e: Editor,
    id: u64,
    op: OpRef,
    falloff: u64,
}

/// A Push on a cube from -0.5 to 0.5 or so, under the kit's ramp.
fn pushed(kit: KitFalloff) -> Pushed {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, "xfrm.push.item", json!({ "dist": PUSH }));
    let line = format!(
        "meshop.falloffAdd op:op:{}:{} type:{}",
        op.item,
        op.op,
        kit.info().name
    );
    run(&mut e, &line).unwrap();
    let added = e.scene.items.iter().filter(|i| i.falloff.is_some());
    let falloff = added.map(|i| i.id).max().unwrap();
    Pushed { e, id, op, falloff }
}

fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("a headless command")
        .map(drop)
}

impl Pushed {
    fn set(&mut self, values: Value) -> Result<()> {
        let falloff = self.falloff;
        run(
            &mut self.e,
            &format!("meshop.falloffSet falloff:{falloff} values:{{{values}}}"),
        )
    }

    fn row(&mut self, invert: Option<bool>, enable: Option<bool>) {
        let edit = FalloffEdit::SetRow {
            op: self.op,
            falloff: self.falloff,
            enable,
            invert,
            blend: None,
        };
        self.e
            .dispatch(Command::MeshOpFalloff(Box::new(edit)))
            .unwrap();
    }

    fn value(&self, key: &str) -> Value {
        let item = self.e.scene.item(self.falloff).unwrap();
        item.falloff
            .as_ref()
            .unwrap()
            .kit
            .unwrap()
            .get(key)
            .unwrap()
    }
}

/// How far the Push moved the low corners and the high ones.
fn weights(e: &Editor, id: u64) -> (f64, f64) {
    let item = e.scene.item(id).unwrap();
    let made = e.mesh_stack.current(&e.scene, item).unwrap();
    let was = cube();
    let mut found = (f64::NAN, f64::NAN);
    for (now, was) in made.mesh.vertices.iter().zip(&was.vertices) {
        let weight = (now.length() - was.length()) / PUSH;
        let weight = (weight * 1e9).round() / 1e9;
        let side = if was.y > 0. {
            &mut found.1
        } else {
            &mut found.0
        };
        assert!(side.is_nan() || *side == weight, "one weight a side");
        *side = weight;
    }
    found
}

fn problems(e: &Editor, id: u64) -> String {
    let item = e.scene.item(id).unwrap();
    let made = e.mesh_stack.current(&e.scene, item).unwrap();
    format!("{:?}", made.statuses)
}

#[test]
fn a_row_weighs_the_operation_and_undoes() {
    let (_kit, falloff) = on("row_ramp", "", Box::new(ramp));
    let mut p = pushed(falloff);
    let name = p.e.scene.item(p.falloff).unwrap().name.clone();
    assert_eq!(name, "Ramp Falloff");
    p.set(json!({"top": 0.5})).unwrap();
    assert_eq!(weights(&p.e, p.id), (0., 1.));
    let steps = p.e.history.undo.len();
    p.set(json!({"most": 0.25})).unwrap();
    assert_eq!(p.e.history.undo.len(), steps + 1);
    assert_eq!(weights(&p.e, p.id), (0., 0.25));
    p.set(json!({"most": 0.25})).unwrap();
    assert_eq!(p.e.history.undo.len(), steps + 1, "nothing changed");
    assert!(p.set(json!({"width": 1})).is_err());
    p.e.dispatch(Command::Undo).unwrap();
    assert_eq!(p.value("most"), json!(1.0));
    assert_eq!(weights(&p.e, p.id), (0., 1.));
    p.e.dispatch(Command::Undo).unwrap();
    p.e.dispatch(Command::Undo).unwrap();
    assert!(
        p.e.scene.item(p.falloff).is_none(),
        "undo takes the item too"
    );
    assert_eq!(weights(&p.e, p.id), (1., 1.));
}

#[test]
fn the_row_and_the_item_place_it() {
    let (_kit, falloff) = on("placed_row", "", Box::new(ramp));
    let mut p = pushed(falloff);
    p.row(Some(true), None);
    p.set(json!({"top": 0.5})).unwrap();
    assert_eq!(weights(&p.e, p.id), (1., 0.));
    p.row(None, Some(false));
    assert_eq!(weights(&p.e, p.id), (1., 1.));
    p.row(Some(false), Some(true));
    // Half a metre down, the ramp starts at the cube's low side.
    let item = p.e.scene.item_mut(p.falloff).unwrap();
    item.transform.translation = DVec3::Y * -0.5;
    p.set(json!({"top": 1.0, "most": 1.0})).unwrap();
    assert_eq!(weights(&p.e, p.id), (0., 1.));
    p.set(json!({"top": 2.0})).unwrap();
    assert_eq!(weights(&p.e, p.id), (0., 0.5));
}

#[test]
fn a_kit_that_is_off_is_left_out_and_said() {
    let (kit, falloff) = on("off_row", "", Box::new(ramp));
    let mut p = pushed(falloff);
    p.set(json!({"top": 0.5, "most": 0.5})).unwrap();
    assert_eq!(weights(&p.e, p.id), (0., 0.5));
    drop(kit);
    assert_eq!(weights(&p.e, p.id), (1., 1.));
    let said = problems(&p.e, p.id);
    assert!(said.contains("the kit Test Kit is off"), "{said}");
    // On again: the same values, without touching the scene.
    let (_kit, _) = on("off_row", "", Box::new(ramp));
    assert_eq!(weights(&p.e, p.id), (0., 0.5));
    assert!(!problems(&p.e, p.id).contains("is off"));
}

#[test]
fn a_failing_function_is_the_operations_error() {
    let (_kit, falloff) = on("failing_row", "", Box::new(ramp));
    let mut p = pushed(falloff);
    p.set(json!({"top": 1000.0})).unwrap();
    let said = problems(&p.e, p.id);
    assert!(said.contains("Ramp: too high"), "{said}");
}

#[test]
fn only_operations_that_weigh_points_take_it() {
    let (_kit, falloff) = on("refused_row", "", Box::new(ramp));
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, "prim.cube.item", json!({}));
    let kind = falloff.kind();
    let before = (e.scene.items.len(), e.history.undo.len());
    let edit = FalloffEdit::AddKit { op, kind };
    let refused = e
        .dispatch(Command::MeshOpFalloff(Box::new(edit)))
        .unwrap_err();
    assert!(refused.contains("weighs points by number"), "{refused}");
    assert_eq!((e.scene.items.len(), e.history.undo.len()), before);
}

/// Every value, whether or not the kit is there when the scene opens.
#[test]
fn save_and_reopen_keep_it_with_or_without_the_kit() {
    let (kit, falloff) = on("saved_ramp", "", Box::new(ramp));
    let mut p = pushed(falloff);
    p.set(json!({"top": 0.5, "most": 0.75, "flip": false}))
        .unwrap();
    let bytes = persistence::encode(&p.e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    let version = commands_version("kit_falloffs");
    assert_eq!(doc["version"].as_u64(), Some(version));
    let mut older = doc.clone();
    older["version"] = (version - 1).into();
    let refused = persistence::decode(&serde_json::to_vec(&older).unwrap()).unwrap_err();
    assert!(refused.contains("a falloff from a kit"), "{refused}");

    drop(kit);
    let mut missing = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(weights(&missing, p.id), (1., 1.));
    assert_eq!(
        persistence::encode(&missing.scene).unwrap(),
        bytes,
        "saved without the kit, nothing is lost"
    );
    let _back: (KitFalloffs, _) = on("saved_ramp", "", Box::new(ramp) as Box<WeightsRunner>);
    assert_eq!(weights(&missing, p.id), (0., 0.75));
    let line = format!(
        "meshop.falloffSet falloff:{} values:{{{}}}",
        p.falloff,
        json!({"most": 0.5})
    );
    run(&mut missing, &line).unwrap();
    assert_eq!(weights(&missing, p.id), (0., 0.5));
}

fn commands_version(feature: &str) -> u64 {
    u64::from(scene_features::version_of(feature).expect("in scene-features/"))
}
