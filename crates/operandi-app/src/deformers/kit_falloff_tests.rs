//! A kit's `[[falloff]]` in the app: its command, Tool Properties, handles
//! and Mesh Stack rows. The kit here is a Rust closure; what a real one
//! weighs is tested in core, in operandi-python and with the app program
//! (kit_worker/jobs_tests.rs).
use crate::drag_anywhere_tests::Rig;
use crate::falloff_panel::FalloffFields;
use crate::tool_form::{Item, ToolFields};
use crate::*;
use operandi_core::MixMode;
use operandi_core::kit_falloff_weights::WeightsCall;
use operandi_core::kit_falloffs::{self, KitFalloff, KitFalloffs};
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_kit_worker::api::mesh_packet::{MAIN, Packet, stream};

/// The example kit's own manifest, under another id: the table of falloffs
/// is one for the whole program.
const BOX: &str = include_str!("../../../../examples/kits/box_falloff/kit.toml");

pub(crate) fn turn_on(kit: &str) -> (KitFalloffs, String) {
    let manifest = BOX
        .replace("[runtime]\npython = \"box.py\"\n", "")
        .replace("\"box_falloff\"", &format!("\"{kit}\""));
    let contract = KitContract::parse(&manifest).unwrap();
    let points = |call: &WeightsCall| -> Result<usize> {
        let bytes = call.input.packet()?;
        let packet = Packet::read(&bytes)?;
        let places = packet.find(MAIN, stream::POSITIONS).unwrap();
        Ok(packet.rows::<f64, 3>(places)?.count())
    };
    // Every point halfway.
    let half = move |call: &WeightsCall| Ok(0.5_f64.to_le_bytes().repeat(points(call)?));
    let falloffs = KitFalloffs::register(&contract.kit, &contract.falloffs, Box::new(half));
    (falloffs, format!("falloff.kit.{kit}.box"))
}

/// Move is live on a grid's polygon, under the kit's falloff.
fn started(kit: &str) -> (Rig, KitFalloffs, String) {
    let (kit, name) = turn_on(kit);
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.execute(&format!("Falloff {name}"));
    rig.activate(Tool::Move);
    (rig, kit, name)
}

fn active(a: &Operandi) -> KitFalloff {
    match a.editor.spatial_falloff {
        Some(Falloff::Kit(falloff)) => falloff,
        other => panic!("{other:?}, {}", a.status),
    }
}

fn number(a: &Operandi, key: &str) -> f64 {
    active(a).number(key).unwrap()
}

#[test]
fn the_command_picks_it_and_tool_properties_shows_it() {
    let (mut rig, kit, name) = started("app_box_form");
    let labels = |a: &Operandi| {
        let form = FalloffFields::form(a, &FalloffFields::params(a).unwrap());
        let mut sections = form.items.into_iter().filter_map(|item| match item {
            Item::Section { name, items, .. } => Some((name, items)),
            _ => None,
        });
        let (name, items) = sections.next().unwrap();
        let rows = items.into_iter().filter_map(|item| match item {
            Item::Field(field) => Some(field.row.label),
            _ => None,
        });
        (name, rows.collect::<Vec<String>>())
    };
    let (title, rows) = labels(&rig.a);
    assert_eq!(title, "Box Falloff");
    let expected = [
        "Center X",
        "Center Y",
        "Center Z",
        "Size X",
        "Size Y",
        "Size Z",
        "Soft Edge",
        "Use World Transforms",
        "Mix Mode",
    ];
    assert_eq!(rows, expected);
    // A typed line adds one on top, like the lines of Operandi's own.
    rig.a.execute(&format!("{name} sizeX:2 world:true mix:add"));
    assert_eq!(number(&rig.a, "sizeX"), 0.5);
    let [(Falloff::Kit(added), MixMode::Add)] = rig.a.editor.added_falloffs[..] else {
        panic!("{:?}", rig.a.editor.added_falloffs);
    };
    assert_eq!(added.number("sizeX"), Some(2.));
    rig.a.execute("Falloff none");
    rig.a.execute(&format!("{name} sizeX:2"));
    assert_eq!(number(&rig.a, "sizeX"), 2.);
    rig.a.execute(&format!("tool.set {name} ?"));
    assert_eq!(rig.a.status, "1");
    // Off, the values stay and the section says why it does nothing.
    drop(kit);
    let form = FalloffFields::form(&rig.a, &FalloffFields::params(&rig.a).unwrap());
    let said = form.items.iter().any(|item| match item {
        Item::Section { items, .. } => items.iter().any(
            |item| matches!(item, Item::Note(text) if text.contains("the kit Box Falloff is off")),
        ),
        _ => false,
    });
    assert!(said, "the section says the kit is off");
    rig.a.execute(&format!("tool.set {name} off"));
    assert_eq!(rig.a.editor.spatial_falloff, None, "{}", rig.a.status);
    rig.a.execute(&format!("Falloff {name}"));
    assert!(rig.a.status.contains("No kit that is on"));
}

#[test]
fn its_handles_move_under_the_pointer() {
    let (mut rig, _kit, _) = started("app_box_handles");
    let view = rig.a.viewport_rect;
    let place = |rig: &Rig, i: usize| {
        let (at, _) = rig.a.falloff_handles(view)[i];
        rig.a.camera.project(at, view).unwrap().0
    };
    let hit = |rig: &Rig, wanted: f64, key: &str| {
        let now = number(&rig.a, key);
        assert!((now - wanted).abs() < 1e-6, "{key}: {now} not {wanted}");
    };
    // The side to the right, seen from the front, goes right.
    let handles = rig.a.falloff_handles(view);
    let right = (0..handles.len())
        .find(|&i| (handles[i].0 - DVec3::X * 0.5).length() < 1e-9)
        .expect("a handle on the right side");
    let before = (number(&rig.a, "sizeX"), number(&rig.a, "sizeY"));
    let from = place(&rig, right);
    let steps = rig.a.editor.history.undo.len();
    rig.drag(from, vec2(70., 25.));
    let wide = number(&rig.a, "sizeX");
    assert!(wide > before.0, "{}", rig.a.status);
    hit(&rig, before.1, "sizeY");
    let off = place(&rig, right) - from - vec2(70., 0.);
    assert!(off.length() < 1., "it stays under the pointer: {off:?}");
    // One drag, one step back.
    rig.a.run(Command::Undo);
    hit(&rig, before.0, "sizeX");
    assert_eq!(rig.a.editor.history.undo.len(), steps);
}

#[test]
fn a_mesh_stack_operation_takes_it() {
    let (kit, name) = turn_on("app_box_stack");
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let mesh = rig.a.editor.scene.selection.item.unwrap();
    let stack = |a: &Operandi| {
        a.editor
            .scene
            .item(mesh)
            .unwrap()
            .mesh_stack
            .clone()
            .unwrap()
    };
    let op = operandi_core::mesh_stack_editor::OpRef {
        item: mesh,
        op: stack(&rig.a).ops.last().unwrap().id,
    };
    let kind = kit_falloffs::named(&name).unwrap();
    let entry = crate::items::mesh_stack_kit_falloff_ui::entries()
        .find(|entry| entry.id.ends_with(&name))
        .unwrap();
    assert_eq!(entry.label, "Box Falloff");
    let edit = crate::items::mesh_stack_kit_falloff_ui::picked_edit(&entry.id, op).unwrap();
    assert_eq!(edit, FalloffEdit::AddKit { op, kind });
    rig.a.run(Command::MeshOpFalloff(Box::new(edit)));
    let falloffs = rig.a.editor.scene.items.iter();
    let falloff = falloffs.filter(|i| i.falloff.is_some()).map(|i| i.id).max();
    let falloff = falloff.unwrap_or_else(|| panic!("{}", rig.a.status));
    let values = |a: &Operandi| {
        let item = a.editor.scene.item(falloff).unwrap();
        item.falloff.as_ref().unwrap().kit.unwrap()
    };
    // Its tab, with the values, on and off.
    rig.a.run(Command::SelectItem(Some(falloff)));
    rig.frame(vec![]);
    rig.a.execute(&format!(
        "meshop.falloffSet falloff:{falloff} values:{{{{\"sizeX\": 3}}}}"
    ));
    assert_eq!(values(&rig.a).number("sizeX"), Some(3.), "{}", rig.a.status);
    drop(kit);
    rig.frame(vec![]);
    assert_eq!(values(&rig.a).number("sizeX"), Some(3.));
}
