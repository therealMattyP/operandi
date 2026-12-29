//! Node graph plan 4.10 and 6.1 (#1858, #1411): value ports on a Mesh
//! Stack graph (`stack_ports.rs`; NG-288b..288d).
use super::schematic_channel_pick::{pick_line, pick_rows};
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{PortRef, Side};
use crate::tests::box_app;
use operandi_core::Command;
use operandi_core::rigging::rig_node_maps::map_of;
use operandi_core::schematic_layout::ADD;
use operandi_core::stack_level;

const CUBE: &str = "prim.cube.item";

/// The app with a mesh holding one Cube step, and a locator: the mesh,
/// the step and the locator.
fn setup() -> (crate::Operandi, u64, u64, u64) {
    let mut app = box_app();
    app.editor.scene.new_mesh().unwrap();
    let mesh = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.selection.item = Some(mesh);
    app.editor
        .dispatch(Command::MeshOpCreate(CUBE.into()))
        .unwrap();
    let op = app
        .editor
        .scene
        .item(mesh)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .id;
    let locator = app.editor.scene.add_locator().unwrap();
    app.execute(&format!("operandi.graph.openLevel level:stack:{mesh}"));
    (app, mesh, op, locator)
}

fn event(app: &mut crate::Operandi, mesh: u64, e: CanvasEvent) {
    let g = stack_level::build(&app.editor, mesh).unwrap();
    let mut lines = Vec::new();
    app.stack_event(&g, &stack_level::address(mesh), mesh, e, &mut lines);
    app.stack_run(lines);
}

fn plus(node: &str, side: Side) -> PortRef {
    PortRef::new(node, ADD, side)
}

fn click(node: &str, side: Side) -> CanvasEvent {
    CanvasEvent::Clicked(Hits {
        port: Some(plus(node, side)),
        ..Hits::default()
    })
}

#[test]
fn ng288c_a_step_has_in_and_out_buttons_and_an_item_none() {
    let (mut app, mesh, op, locator) = setup();
    app.execute(&format!(
        "operandi.graph.place level:stack:{mesh} nodes:{{item:{locator}}} along:{{40}} across:{{0}}"
    ));
    let g = stack_level::build(&app.editor, mesh).unwrap();
    let sides = |key: &str| -> Vec<Side> {
        super::stack_ports::add_ports(g.node(key).unwrap())
            .iter()
            .map(|p| p.side)
            .collect()
    };
    assert_eq!(sides(&format!("op:{op}")), [Side::Input, Side::Output]);
    assert!(sides(&format!("item:{locator}")).is_empty(), "NG-467");
    assert!(sides(stack_level::BASE).is_empty());
    assert!(
        super::stack_ports::add_ports(g.node(&format!("op:{op}")).unwrap())
            .iter()
            .all(|p| p.button && p.label.as_deref().is_some_and(|l| l == "IN" || l == "OUT"))
    );
}

#[test]
fn ng288c_the_plus_menu_lists_the_steps_values_and_maps_the_pick() {
    let (mut app, mesh, op, _) = setup();
    let step = format!("op:{op}");
    event(&mut app, mesh, click(&step, Side::Input));
    let pick = app.schematic.pick.clone().expect("the menu opened");
    let rows = pick_rows(&app.editor.scene, &pick);
    assert!(!rows.is_empty());
    // A step's values, by key: no `op<id>.` prefix, no item channels.
    assert!(
        rows.iter()
            .all(|r| !r.name.starts_with("op") && r.name != "pos.X")
    );
    let name = rows[0].name.clone();
    app.schematic.pick = None;
    app.stack_run(vec![pick_line(&pick, &name)]);
    let map = map_of(&app.editor.scene, mesh).expect("mapped on the mesh");
    assert_eq!(map.inputs, [format!("op{op}.{name}")]);
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(g.node(&step).unwrap().input(&name).is_some());
    // Unwired, it has its ✕, and the ✕ unmaps it (one undo step).
    let n = g.node(&step).unwrap();
    assert!(super::stack_ports::removable(&g, n, &name, Side::Input));
    event(
        &mut app,
        mesh,
        CanvasEvent::RemovePort(PortRef::new(&step, &name, Side::Input)),
    );
    assert!(map_of(&app.editor.scene, mesh).is_none(), "{}", app.status);
    app.editor.dispatch(Command::Undo).unwrap();
    assert!(map_of(&app.editor.scene, mesh).is_some());
}

#[test]
fn ng288b_a_wire_let_go_on_a_steps_plus_links_the_picked_value() {
    let (mut app, mesh, op, locator) = setup();
    app.execute(&format!(
        "operandi.graph.place level:stack:{mesh} nodes:{{item:{locator}}} along:{{40}} across:{{0}}"
    ));
    app.execute(&format!(
        "operandi.graph.map level:stack:{mesh} node:item:{locator} channel:pos.X as:output"
    ));
    let step = format!("op:{op}");
    event(
        &mut app,
        mesh,
        CanvasEvent::WireDropped {
            from: PortRef::new(format!("item:{locator}"), "pos.X", Side::Output),
            lifted: None,
            drop: WireDrop::Incompatible {
                to: plus(&step, Side::Input),
            },
        },
    );
    let pick = app.schematic.pick.clone().expect("the menu opened");
    let name = pick_rows(&app.editor.scene, &pick)
        .into_iter()
        .find(|r| r.refused.is_none())
        .expect("a value that fits")
        .name;
    app.schematic.pick = None;
    app.stack_run(vec![pick_line(&pick, &name)]);
    let link = app
        .editor
        .scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| p.kind == "link")
        .unwrap_or_else(|| panic!("a rig link: {}", app.status));
    assert_eq!(link.item, mesh);
    assert_eq!(link.names["driven"], format!("op{op}.{name}"));
    assert_eq!(link.names["driver"], "pos.X");
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(g.wires.iter().any(|w| w.to == step && w.to_port == name));
}

/// Plan 4.11 (#1859, NG-178c / NG-288c): Add Node Port In / Out on a
/// step value's menu, in the Channels list or Properties, maps it on the
/// step node with the step's own `graph.map` line, in one undo step.
#[test]
fn ng288c_a_step_value_maps_on_its_step_from_the_panels_menus() {
    use crate::anim::channels_list_menu::{Action, Entry};
    use crate::form::node_ports::{node_port_line, port_target};
    use operandi_core::animation::ChannelKey;
    let (mut app, mesh, op, _) = setup();
    let prefix = format!("op{op}.");
    let all = operandi_core::meshop_channels::names(&app.editor.scene, mesh);
    let channel = all
        .iter()
        .find(|c| c.strip_prefix(&prefix).is_some_and(|k| !k.contains('.')))
        .expect("the step has a plain value")
        .clone();
    let key = channel.strip_prefix(&prefix).unwrap().to_owned();
    let row = vec![ChannelKey::new(mesh, &channel)];
    let line = format!("operandi.graph.map level:stack:{mesh} node:op:{op} channel:{key} as:input");
    // The Channels list's entry runs the step's own line.
    assert_eq!(app.node_port_why(&row, true), None);
    let action = app.channels_menu_action(Entry::AddNodePortIn, &row);
    assert_eq!(action, Action::Lines(vec![line.clone()]));
    app.channels_menu_run(action);
    let inputs = |app: &crate::Operandi| {
        map_of(&app.editor.scene, mesh)
            .map(|m| m.inputs.clone())
            .unwrap_or_default()
    };
    assert_eq!(inputs(&app), vec![channel.clone()], "{}", app.status);
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(g.node(&format!("op:{op}")).unwrap().input(&key).is_some());
    let why = app.node_port_why(&row, true).expect("greyed once mapped");
    assert!(why.contains("already mapped"), "{why}");
    app.run(Command::Undo);
    assert!(inputs(&app).is_empty());
    // Properties: the same line, outputs too.
    assert_eq!(
        node_port_line(&row, false),
        Some(line.replace("as:input", "as:output"))
    );
    // A row holding a value's parts maps the value, not the step.
    if let Some(part) = all
        .iter()
        .find(|c| c.starts_with(&prefix) && c.ends_with(".X"))
    {
        let group = part.strip_suffix(".X").unwrap();
        let parts: Vec<ChannelKey> = ["X", "Y", "Z"]
            .iter()
            .map(|a| ChannelKey::new(mesh, &format!("{group}.{a}")))
            .collect();
        assert_eq!(port_target(&parts), Some((mesh, group.to_owned())));
    }
}

/// Sylvain's QA: a middle-drag cut across a value wire on the Mesh Stack
/// graph removes its link, as Delete on the selected wire does.
#[test]
fn ng288c_a_cut_across_a_value_wire_removes_its_link() {
    let (mut app, mesh, op, locator) = setup();
    let prefix = format!("op{op}.");
    let key = operandi_core::meshop_channels::names(&app.editor.scene, mesh)
        .into_iter()
        .find_map(|c| {
            c.strip_prefix(&prefix)
                .filter(|k| !k.contains('.'))
                .map(str::to_owned)
        })
        .expect("a plain value");
    app.execute(&format!(
        "operandi.graph.connect level:stack:{mesh} from:item:{locator}.pos.X to:op:{op}.{key}"
    ));
    let g = stack_level::build(&app.editor, mesh).unwrap();
    let wire = g
        .wires
        .iter()
        .find(|w| w.to_port == key)
        .map(super::stack_add::wire_id)
        .unwrap_or_else(|| panic!("no value wire: {}", app.status));
    event(&mut app, mesh, CanvasEvent::Cut { wires: vec![wire] });
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(!g.wires.iter().any(|w| w.to_port == key), "{}", app.status);
    app.run(Command::Undo);
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(g.wires.iter().any(|w| w.to_port == key));
}

/// Whether the stack graph offers the ✕ on `step`'s port `name`.
fn offers_remove(app: &crate::Operandi, mesh: u64, step: &str, name: &str) -> bool {
    let g = stack_level::build(&app.editor, mesh).unwrap();
    let found = std::cell::Cell::new(false);
    eframe::egui::__run_test_ui(|ui| {
        let none = Default::default();
        let mut model = super::stack_canvas::stack_model(ui, &g, &none, None, None, &[]);
        let rig = super::stack_ports::RigView::new();
        super::stack_ports::keep_wired(&app.editor.scene, &rig, &g, &mut model);
        let node = model.boxes.iter().find(|b| b.id.0 == step).unwrap();
        let port = node.ports.iter().find(|p| p.name == name);
        found.set(port.expect("the port shows").removable);
    });
    found.get()
}

/// Jason's review of #2456: the ✕ unmaps a port and deletes its wires, so
/// a value driving something outside the stack doesn't offer it.
#[test]
fn ng288c_a_value_wired_outside_the_stack_has_no_remove_button() {
    let (mut app, mesh, op, locator) = setup();
    let step = format!("op:{op}");
    event(&mut app, mesh, click(&step, Side::Output));
    let pick = app.schematic.pick.take().expect("the menu opened");
    let name = pick_rows(&app.editor.scene, &pick)[0].name.clone();
    app.stack_run(vec![pick_line(&pick, &name)]);
    assert!(
        offers_remove(&app, mesh, &step, &name),
        "mapped with no wire: it can be removed"
    );
    app.execute(&format!(
        "operandi.rig.linkAdd driven:{locator}:pos.X driver:{mesh}:op{op}.{name}"
    ));
    let wired = |app: &crate::Operandi| {
        let pieces = &app.editor.scene.animation.rig.pieces;
        pieces.iter().any(|p| p.kind == "link")
    };
    assert!(wired(&app), "{}", app.status);
    assert!(
        !offers_remove(&app, mesh, &step, &name),
        "wired outside the stack"
    );
}

/// A Math modifier drives a value that is also mapped as an output, with
/// no wire there: the ✕ takes off that side only, so it may stay, and the
/// modifier's wire, not drawn on the stack graph, isn't touched.
#[test]
fn ng288c_removing_a_values_unwired_side_keeps_the_modifier_driving_it() {
    let (mut app, mesh, op, locator) = setup();
    let step = format!("op:{op}");
    event(&mut app, mesh, click(&step, Side::Output));
    let pick = app.schematic.pick.take().expect("the menu opened");
    let name = pick_rows(&app.editor.scene, &pick)[0].name.clone();
    app.stack_run(vec![pick_line(&pick, &name)]);
    assert!(offers_remove(&app, mesh, &step, &name));
    app.execute(&format!(
        "operandi.rig.modifierAdd kind:math output:{mesh}:op{op}.{name} \
         inputs:a={locator}:pos.X,b={locator}:pos.Y op:add"
    ));
    let pieces = &app.editor.scene.animation.rig.pieces;
    assert!(
        pieces.iter().any(|p| p.kind == "mod.math"),
        "{}",
        app.status
    );
    assert!(offers_remove(&app, mesh, &step, &name));
    let port = PortRef::new(&step, &name, Side::Output);
    event(&mut app, mesh, CanvasEvent::RemovePort(port));
    assert!(map_of(&app.editor.scene, mesh).is_none_or(|m| m.outputs.is_empty()));
    let driven = format!("op{op}.{name}");
    let model = operandi_core::rig_schematic::build(&app.editor.scene);
    let wired = operandi_core::rigging::rig_node_maps::is_wired(&model, mesh, &driven, true);
    assert!(wired, "the modifier still drives it: {}", app.status);
}

/// Sylvain's QA, 2026-12-27: a wire drawn on the stack's own graph never
/// brought up the "+" of the step it was held over (NG-178d).
#[test]
fn ng178d_a_value_may_end_on_another_steps_plus() {
    let (mut app, mesh, op, _) = setup();
    app.editor
        .dispatch(Command::MeshOpCreate(CUBE.into()))
        .unwrap();
    let mut g = stack_level::build(&app.editor, mesh).unwrap();
    let steps: Vec<String> = (g.nodes.iter())
        .filter(|n| n.role == "step")
        .map(|n| n.key.clone())
        .collect();
    let one = format!("op:{op}");
    let two = steps.iter().find(|k| **k != one).expect("a second step");
    let key = operandi_core::meshop_channels::names(&app.editor.scene, mesh)
        .iter()
        .find_map(|n| n.strip_prefix(&format!("op{op}.")).map(str::to_owned))
        .expect("a value");
    let from = PortRef::new(&one, &key, Side::Output);
    let accepts = super::stack_ports::accepts;
    assert!(!accepts(&g, &from, &plus(two, Side::Input)), "no port yet");
    super::stack_ports::show_menu_port(&mut g, &app.editor.scene, &from);
    assert!(accepts(&g, &from, &plus(two, Side::Input)));
    assert!(!accepts(&g, &from, &plus(two, Side::Output)), "same side");
    assert!(!accepts(&g, &from, &plus(&one, Side::Input)), "itself");
    // The mesh wire isn't a value.
    let mesh_out = PortRef::new(&one, "mesh", Side::Output);
    assert!(!accepts(&g, &mesh_out, &plus(two, Side::Input)));

    // Dragged out of the first step's OUT menu and let go on that "+",
    // the second step's menu opens to finish the wire (NG-178b).
    let wire = super::schematic_menu_wire::MenuWire::new(from, eframe::egui::Pos2::ZERO);
    app.schematic.menu_wire = Some(wire);
    app.schematic.wire_target = Some(plus(two, Side::Input));
    let mut lines = vec![];
    assert!(app.stack_drop_menu_wire(false, None, &mut lines));
    assert!(lines.is_empty(), "{lines:?}");
    let pick = app.schematic.pick.take().expect("the other step's menu");
    app.stack_run(vec![pick_line(&pick, &key)]);
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(
        g.wires
            .iter()
            .any(|w| w.from == one && w.from_port == key && w.to == *two && w.to_port == key),
        "{}",
        app.status
    );
}
