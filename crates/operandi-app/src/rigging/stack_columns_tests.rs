//! A Mesh Stack's port columns in its own tab (`stack_columns.rs`) and the
//! list of what feeds a step (`stack_feed.rs`): NG-467.
use super::stack_columns::{COLUMNS, Columns};
use super::stack_feed::FeedPick;
use super::stack_ports::RigView;
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{CanvasModel, PortDrag, PortRef, Side};
use crate::tests::box_app;
use eframe::egui::{Pos2, Rect, pos2, vec2};
use operandi_core::Command;
use operandi_core::rigging::rig_node_maps::map_of;
use operandi_core::schematic_layout::ADD;
use operandi_core::stack_level::{self, StackGraph};

/// The canvas the columns are shown on.
const PANEL: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(900., 600.),
};

struct Tab {
    app: crate::Operandi,
    mesh: u64,
    steps: [u64; 2],
    locator: u64,
    /// Two number values of a step.
    keys: [String; 2],
}

/// A mesh with two Cube steps, its stack open in its tab, and a locator.
fn tab() -> Tab {
    let mut app = box_app();
    app.editor.scene.new_mesh().unwrap();
    let mesh = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.selection.item = Some(mesh);
    for _ in 0..2 {
        let kind = "prim.cube.item".to_owned();
        app.editor.dispatch(Command::MeshOpCreate(kind)).unwrap();
    }
    let stack = app.editor.scene.item(mesh).unwrap().mesh_stack.clone();
    let ops = stack.unwrap().ops;
    let steps = [ops[0].id, ops[1].id];
    let locator = app.editor.scene.add_locator().unwrap();
    app.execute(&format!("operandi.graph.openLevel level:stack:{mesh}"));
    let own = format!("op{}.", steps[0]);
    let keys: Vec<String> = operandi_core::animation::keyable_channels(&app.editor.scene, mesh)
        .iter()
        .filter_map(|c| Some(c.strip_prefix(&own)?.to_owned()))
        .filter(|k| {
            let ty = operandi_core::stack_values::value_type(
                &app.editor.scene,
                mesh,
                &format!("{own}{k}"),
            );
            ty == operandi_core::nodes::graph_model::PortType::Number
        })
        .take(2)
        .collect();
    Tab {
        app,
        mesh,
        steps,
        locator,
        keys: keys.try_into().expect("two number values"),
    }
}

impl Tab {
    fn graph(&self) -> StackGraph {
        stack_level::build(&self.app.editor, self.mesh).unwrap()
    }

    fn columns(&self) -> Columns {
        let rig = RigView::new();
        let mut c = Columns::new(&self.app.editor.scene, &rig, &self.graph());
        c.placed(PANEL, 1.);
        c
    }

    /// The tab's model, as drawn.
    fn model(&self) -> CanvasModel {
        let g = self.graph();
        let out = std::cell::RefCell::new(None);
        eframe::egui::__run_test_ui(|ui| {
            let none = Default::default();
            let mut m = super::stack_canvas::stack_model(ui, &g, &none, None, None, &[]);
            self.columns().draw(&g, &[], &mut m);
            out.replace(Some(m));
        });
        out.into_inner().unwrap()
    }

    /// An event on the tab with the pointer at `at`.
    fn event_at(&mut self, at: Pos2, e: CanvasEvent) {
        self.app.schematic.stack.columns = Some(self.columns());
        self.app.schematic.stack.shell.pointer = at;
        let g = self.graph();
        let mut lines = Vec::new();
        let level = stack_level::address(self.mesh);
        self.app
            .stack_level_event(&g, &level, self.mesh, e, &mut lines);
        self.app.stack_run(lines);
    }

    fn event(&mut self, e: CanvasEvent) {
        self.event_at(PANEL.center(), e);
    }

    fn drop(&mut self, from: PortRef, lifted: Option<PortRef>, to: Option<PortRef>, at: Pos2) {
        let drop = to.map_or(WireDrop::Empty, |to| WireDrop::Compatible { to });
        self.event_at(at, CanvasEvent::WireDropped { from, lifted, drop });
    }

    /// Links the locator's position X into value `key` of step `i`.
    fn feed(&mut self, i: usize, key: &str) {
        let (mesh, op, locator) = (self.mesh, self.steps[i], self.locator);
        self.app.execute(&format!(
            "operandi.graph.connect level:stack:{mesh} from:item:{locator}.pos.X to:op:{op}.{key}"
        ));
        assert!(self.fed(i, key), "{}", self.app.status);
    }

    /// Whether the locator's position X drives value `key` of step `i`.
    fn fed(&self, i: usize, key: &str) -> bool {
        let (from, to) = (
            format!("item:{}", self.locator),
            format!("op:{}", self.steps[i]),
        );
        self.graph()
            .wires
            .iter()
            .any(|w| w.from == from && w.from_port == "pos.X" && w.to == to && w.to_port == key)
    }

    fn step(&self, i: usize, port: &str, side: Side) -> PortRef {
        PortRef::new(format!("op:{}", self.steps[i]), port, side)
    }

    fn value(&self, i: usize, key: &str, side: &str) -> String {
        format!("{side}:op{}.{key}", self.steps[i])
    }

    /// Maps value `key` of step `i` as an input or output.
    fn map(&mut self, i: usize, key: &str, side: &str) {
        let (mesh, op) = (self.mesh, self.steps[i]);
        self.app.execute(&format!(
            "operandi.graph.map level:stack:{mesh} node:op:{op} channel:{{{key}}} as:{side}"
        ));
    }

    fn undo_steps(&self) -> usize {
        self.app.editor.history.undo.len()
    }

    /// A mesh item with a Cube step, and a Merge Meshes step on this one
    /// reading it: the linked mesh and the step that reads it.
    fn link_mesh(&mut self) -> (u64, String, String) {
        self.app.editor.scene.new_mesh().unwrap();
        let other = self.app.editor.scene.items.last().unwrap().id;
        self.app.editor.scene.selection.item = Some(other);
        let kind = "prim.cube.item".to_owned();
        self.app
            .editor
            .dispatch(Command::MeshOpCreate(kind))
            .unwrap();
        self.app.editor.scene.selection.item = Some(self.mesh);
        let kinds = operandi_core::stack_steps::kinds();
        let merge = kinds
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|k| k["kind"].as_str())
            .find(|k| k.to_lowercase().contains("merge"))
            .expect("a Merge Meshes step")
            .to_owned();
        self.app.execute(&format!(
            "operandi.graph.add level:stack:{} kind:{merge}",
            self.mesh
        ));
        let (step, field) = super::stack_frames::mesh_fields(&self.graph())
            .pop()
            .expect("a mesh field");
        self.app.execute(&format!(
            "operandi.graph.connect level:stack:{} from:item:{other}.mesh to:{step}.{field}",
            self.mesh
        ));
        (other, step, field)
    }
}

/// Screen points in the empty part of each column.
const LEFT: Pos2 = pos2(10., 20.);
const RIGHT: Pos2 = pos2(890., 20.);

#[test]
fn ng467_result_is_always_wired_to_the_mesh_output() {
    let mut t = tab();
    let c = t.columns();
    let names: Vec<&str> = c.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["out:mesh"]);
    let m = t.model();
    let w = m.wires.iter().find(|w| w.to.node.0 == COLUMNS).unwrap();
    assert_eq!((w.from.node.0.as_str(), w.dashed), ("result", false));
    // Cutting or deleting it changes nothing, and says why.
    let (id, undo) = (w.id.clone(), t.undo_steps());
    t.event(CanvasEvent::Cut {
        wires: vec![id.clone()],
    });
    assert!(t.app.status.contains("always wired"), "{}", t.app.status);
    t.app.status.clear();
    t.app.schematic.stack.shell.selected_wires = [id].into();
    t.event(CanvasEvent::DeleteKey { backspace: false });
    assert!(t.app.status.contains("always wired"), "{}", t.app.status);
    assert_eq!(t.undo_steps(), undo);
}

#[test]
fn ng467_the_left_column_replaces_the_items_that_feed_the_stack() {
    let mut t = tab();
    let key = t.keys[0].clone();
    t.feed(0, &key);
    let m = t.model();
    let item = format!("item:{}", t.locator);
    assert!(!m.boxes.iter().any(|b| b.id.0 == item), "no item node");
    let port = PortRef::new(COLUMNS, t.value(0, &key, "in"), Side::Output);
    let step = t.step(0, &key, Side::Input);
    let w = m.wires.iter().find(|w| w.to == step).unwrap();
    assert_eq!((&w.from, w.dashed), (&port, false));
    // Lifting the wire off the step takes it from the column.
    let b = m.boxes.iter().find(|b| b.id == step.node).unwrap();
    let drag = &b.port(&key, Side::Input).unwrap().drag;
    assert_eq!(*drag, PortDrag::LiftWire { from: port });
    // Fit has room for the columns on both sides of the nodes.
    let nodes = m.page_bounds(|b| b.id.0 != COLUMNS);
    let all = m.page_bounds(|_| true);
    assert!(all.left() < nodes.left() - 60. && all.right() > nodes.right() + 60.);
    let hint = t.columns().port(&t.value(0, &key, "in")).unwrap().hint();
    let name = &t.app.editor.scene.item(t.locator).unwrap().name;
    assert_eq!(hint, format!("Fed by {name} pos.X"));
}

#[test]
fn ng467_a_port_with_nothing_linked_outside_has_a_dashed_wire() {
    let mut t = tab();
    let key = t.keys[0].clone();
    t.map(0, &key, "input");
    t.map(1, &key, "output");
    let dashed = |t: &Tab, name: &str| {
        let m = t.model();
        let ends = |w: &&crate::node_canvas::model::Wire| w.from.port == name || w.to.port == name;
        m.wires.iter().find(ends).map(|w| w.dashed)
    };
    let (input, output) = (t.value(0, &key, "in"), t.value(1, &key, "out"));
    assert_eq!(dashed(&t, &input), Some(true));
    assert_eq!(dashed(&t, &output), Some(true));
    // Driving the locator with the output makes its wire solid; deleting
    // that wire removes the link only.
    let (mesh, op, locator) = (t.mesh, t.steps[1], t.locator);
    t.app.execute(&format!(
        "operandi.rig.linkAdd driven:{locator}:pos.Y driver:{mesh}:op{op}.{key}"
    ));
    assert_eq!(dashed(&t, &output), Some(false), "{}", t.app.status);
    t.event(CanvasEvent::Cut {
        wires: vec![format!("col/{output}")],
    });
    assert_eq!(dashed(&t, &output), Some(true), "{}", t.app.status);
    // Deleting a dashed one takes the port off.
    t.event(CanvasEvent::Cut {
        wires: vec![format!("col/{output}"), format!("col/{input}")],
    });
    assert_eq!((dashed(&t, &output), dashed(&t, &input)), (None, None));
    t.app.editor.dispatch(Command::Undo).unwrap();
    assert_eq!(dashed(&t, &input), Some(true), "one undo step");
    assert_eq!(dashed(&t, &output), Some(true), "one undo step");
}

#[test]
fn ng467_a_value_another_step_drives_stays_inside() {
    let mut t = tab();
    let key = t.keys[0].clone();
    let (a, b) = (t.steps[0], t.steps[1]);
    t.app.execute(&format!(
        "operandi.graph.connect level:stack:{} from:op:{a}.{key} to:op:{b}.{key}",
        t.mesh
    ));
    assert_eq!(t.columns().ports.len(), 1, "{}", t.app.status);
}

#[test]
fn ng467_deleting_a_fed_wire_unlinks_and_undo_brings_it_back() {
    let mut t = tab();
    let key = t.keys[0].clone();
    t.feed(0, &key);
    let step = t.step(0, &key, Side::Input);
    let wire = |t: &Tab| {
        let m = t.model();
        m.wires.iter().find(|w| w.to == step).map(|w| w.id.clone())
    };
    let id = wire(&t).unwrap();
    let undo = t.undo_steps();
    t.app.schematic.stack.shell.selected_wires = [id].into();
    t.event(CanvasEvent::DeleteKey { backspace: false });
    assert!(!t.fed(0, &key), "{}", t.app.status);
    assert_eq!(t.undo_steps(), undo + 1);
    t.app.editor.dispatch(Command::Undo).unwrap();
    assert!(t.fed(0, &key));
}

#[test]
fn ng467_a_drag_from_a_fed_port_feeds_another_step_from_the_same_source() {
    let mut t = tab();
    let [key, other] = t.keys.clone();
    t.feed(0, &key);
    let port = PortRef::new(COLUMNS, t.value(0, &key, "in"), Side::Output);
    let to = t.step(1, &key, Side::Input);
    t.map(1, &key, "input");
    assert!(t.columns().accepts(&t.graph(), &port, &to));
    t.drop(port.clone(), None, Some(to), PANEL.center());
    assert!(t.fed(0, &key) && t.fed(1, &key), "{}", t.app.status);
    // Onto + IN: the menu wires the picked value from the same source.
    let plus = t.step(1, ADD, Side::Input);
    assert!(t.columns().accepts(&t.graph(), &port, &plus));
    t.drop(port, None, Some(plus), PANEL.center());
    let pick = t.app.schematic.pick.take().expect("the menu opened");
    let line = super::schematic_channel_pick::pick_line(&pick, &other);
    t.app.stack_run(vec![line]);
    assert!(t.fed(1, &other), "{}", t.app.status);
}

#[test]
fn ng467_a_lifted_wire_moves_or_comes_off() {
    let mut t = tab();
    let key = t.keys[0].clone();
    t.feed(0, &key);
    t.map(1, &key, "input");
    let port = |t: &Tab, i| PortRef::new(COLUMNS, t.value(i, &key, "in"), Side::Output);
    let (a, b) = (t.step(0, &key, Side::Input), t.step(1, &key, Side::Input));
    let undo = t.undo_steps();
    t.drop(port(&t, 0), Some(a), Some(b.clone()), PANEL.center());
    assert!(!t.fed(0, &key) && t.fed(1, &key), "{}", t.app.status);
    assert_eq!(t.undo_steps(), undo + 1);
    t.drop(port(&t, 1), Some(b), None, PANEL.center());
    assert!(!t.fed(1, &key), "{}", t.app.status);
}

#[test]
fn ng467_a_step_input_let_go_on_a_fed_port_shares_its_source() {
    let mut t = tab();
    let key = t.keys[0].clone();
    t.feed(0, &key);
    let to = PortRef::new(COLUMNS, t.value(0, &key, "in"), Side::Output);
    let from = t.step(1, &key, Side::Input);
    t.map(1, &key, "input");
    t.drop(from, None, Some(to), LEFT);
    assert!(t.fed(1, &key), "{}", t.app.status);
}

#[test]
fn ng467_a_step_input_let_go_on_the_empty_column_asks_what_feeds_it() {
    let mut t = tab();
    let key = t.keys[0].clone();
    t.map(0, &key, "input");
    let from = t.step(0, &key, Side::Input);
    t.drop(from.clone(), None, None, LEFT);
    let feed = t.app.schematic.stack.feed.clone().expect("the list opened");
    assert_eq!(feed.to, Some((from.node.0, key.clone())));
    // On empty canvas nothing opens.
    t.app.schematic.stack.feed = None;
    let from = t.step(0, &key, Side::Input);
    t.drop(from, None, None, PANEL.center());
    assert!(t.app.schematic.stack.feed.is_none());
}

#[test]
fn ng467_a_step_output_let_go_on_the_right_column_becomes_an_output() {
    let mut t = tab();
    let key = t.keys[0].clone();
    let from = t.step(0, &key, Side::Output);
    let mapped = |t: &Tab| {
        let own = format!("op{}.{key}", t.steps[0]);
        map_of(&t.app.editor.scene, t.mesh).is_some_and(|m| m.outputs.contains(&own))
    };
    // As a wire dragged out of the "+" OUT list: the port is on the graph
    // while it's drawn.
    let mut g = t.graph();
    super::stack_ports::show_menu_port(&mut g, &t.app.editor.scene, &from);
    t.app.schematic.stack.columns = Some(t.columns());
    t.app.schematic.stack.shell.pointer = RIGHT;
    let e = CanvasEvent::WireDropped {
        from: from.clone(),
        lifted: None,
        drop: WireDrop::Empty,
    };
    let (mut lines, mesh) = (Vec::new(), t.mesh);
    let level = stack_level::address(mesh);
    t.app.stack_event(&g, &level, mesh, e, &mut lines);
    t.app.stack_run(lines);
    assert!(mapped(&t), "{}", t.app.status);
    let undo = t.undo_steps();
    t.drop(from, None, None, RIGHT);
    assert!(t.app.status.contains("already"), "{}", t.app.status);
    assert_eq!(t.undo_steps(), undo);
    // The chain doesn't go there: only Result does.
    let chain = t.step(0, stack_level::MESH, Side::Output);
    t.drop(chain, None, None, RIGHT);
    assert!(t.app.status.contains("Only Result"), "{}", t.app.status);
    assert!(t.app.schematic.stack.add_to.is_none(), "no Add browser");
}

/// The keys of the open list's lines that can be picked.
fn keys(t: &Tab, pick: &FeedPick) -> Vec<String> {
    let rows = pick.rows(&t.app.editor, &t.graph());
    let fits = rows.into_iter().filter(|r| r.row.refused.is_none());
    fits.map(|r| r.key).collect()
}

fn right_click(t: &mut Tab, at: Pos2) {
    t.event_at(
        at,
        CanvasEvent::ContextMenu {
            hits: Hits::default(),
            page: at,
            screen: at,
        },
    );
}

#[test]
fn ng467_right_click_on_the_empty_column_picks_item_channel_then_step() {
    let mut t = tab();
    let key = t.keys[0].clone();
    right_click(&mut t, LEFT);
    assert!(t.app.schematic.stack.add_to.is_none(), "no Add browser");
    let mut pick = t.app.schematic.stack.feed.take().expect("the list opened");
    assert_eq!(pick.to, None);
    let (g, level) = (t.graph(), stack_level::address(t.mesh));
    let items = keys(&t, &pick);
    assert!(items.contains(&t.locator.to_string()));
    assert!(!items.contains(&t.mesh.to_string()), "not its own mesh");
    assert_eq!(pick.choose(&g, &level, &t.locator.to_string()), None);
    assert!(keys(&t, &pick).contains(&"pos.X".to_owned()));
    assert_eq!(pick.choose(&g, &level, "pos.X"), None);
    let step = format!("op:{}.{key}", t.steps[1]);
    assert!(keys(&t, &pick).contains(&step));
    let line = pick.choose(&g, &level, &step).expect("the link");
    let undo = t.undo_steps();
    t.app.stack_run(vec![line]);
    assert!(t.fed(1, &key), "{}", t.app.status);
    assert_eq!(t.undo_steps(), undo + 1);
    // The right column is wired on the rig: no list, no browser.
    right_click(&mut t, RIGHT);
    let stack = &t.app.schematic.stack;
    assert!(stack.feed.is_none() && stack.add_to.is_none());
    assert!(t.app.status.contains("rig page"), "{}", t.app.status);
}

#[test]
fn ng467_right_click_on_a_port_changes_what_feeds_it() {
    let mut t = tab();
    let key = t.keys[0].clone();
    t.feed(0, &key);
    // The only left port: in the middle of the column.
    right_click(&mut t, pos2(10., PANEL.center().y));
    let mut pick = t.app.schematic.stack.feed.take().expect("the list opened");
    let step = format!("op:{}", t.steps[0]);
    assert_eq!(pick.to, Some((step.clone(), key.clone())));
    let (g, level) = (t.graph(), stack_level::address(t.mesh));
    assert_eq!(pick.choose(&g, &level, &t.locator.to_string()), None);
    let line = pick.choose(&g, &level, "pos.Y").expect("the step is known");
    let undo = t.undo_steps();
    t.app.stack_run(vec![line]);
    assert_eq!(t.undo_steps(), undo + 1, "replaced in one undo step");
    let g = t.graph();
    let into: Vec<&str> = g
        .wires
        .iter()
        .filter(|w| w.to == step && w.to_port == key)
        .map(|w| w.from_port.as_str())
        .collect();
    assert_eq!(into, ["pos.Y"], "{}", t.app.status);
}

#[test]
fn ng467_a_linked_mesh_is_a_port_with_a_go_in_mark() {
    let mut t = tab();
    let (other, step, field) = t.link_mesh();
    let c = t.columns();
    let p = c.port(&super::stack_frames::field_port(&step, &field));
    let p = p.unwrap_or_else(|| panic!("{}", t.app.status));
    assert_eq!((p.label.as_str(), p.opens), (field.as_str(), Some(other)));
    let (mark, _) = c.go_ins()[0];
    t.event_at(mark.center(), CanvasEvent::Clicked(Hits::default()));
    assert_eq!(t.app.schematic.stack.item, Some(other), "{}", t.app.status);
    // Deleting its wire unlinks it.
    t.app
        .execute(&format!("operandi.graph.openLevel level:stack:{}", t.mesh));
    let into = PortRef::new(&step, &field, Side::Input);
    let find = |t: &Tab| {
        let m = t.model();
        m.wires.iter().find(|w| w.to == into).map(|w| w.id.clone())
    };
    let id = find(&t).expect("the mesh's wire");
    t.event(CanvasEvent::Cut { wires: vec![id] });
    assert_eq!(find(&t), None, "{}", t.app.status);
    // A mesh that reads this one can't be picked for it.
    let to = Some((step, field));
    let pick = FeedPick::new(to, LEFT);
    assert!(keys(&t, &pick).contains(&other.to_string()));
    assert!(!keys(&t, &pick).contains(&t.locator.to_string()));
}

#[test]
fn ng467_two_meshes_into_one_field_are_one_port_and_one_wire() {
    let mut t = tab();
    let (_, step, field) = t.link_mesh();
    t.app.editor.scene.new_mesh().unwrap();
    let third = t.app.editor.scene.items.last().unwrap().id;
    t.app.execute(&format!(
        "operandi.graph.connect level:stack:{} from:item:{third}.mesh to:{step}.{field}",
        t.mesh
    ));
    let c = t.columns();
    let name = super::stack_frames::field_port(&step, &field);
    assert_eq!(c.port(&name).unwrap().feeds.len(), 2, "{}", t.app.status);
    let into = PortRef::new(&step, &field, Side::Input);
    let wires = |t: &Tab| {
        let m = t.model();
        let ids = m.wires.iter().filter(|w| w.to == into);
        ids.map(|w| w.id.clone()).collect::<Vec<_>>()
    };
    let ids = wires(&t);
    assert_eq!(ids.len(), 1);
    let undo = t.undo_steps();
    t.event(CanvasEvent::Cut { wires: ids });
    assert!(wires(&t).is_empty(), "{}", t.app.status);
    assert_eq!(t.undo_steps(), undo + 1);
}

#[test]
fn ng467_the_columns_are_never_selected_or_deleted() {
    let mut t = tab();
    let boxes = t.model().boxes.iter().map(|b| b.id.clone()).collect();
    t.event(CanvasEvent::Marked {
        boxes,
        wires: Vec::new(),
        op: crate::node_canvas::marking::SelectOp::Replace,
    });
    let selected = &t.app.schematic.stack.shell.selected;
    assert!(selected.contains("result") && !selected.contains(COLUMNS));
}

#[test]
fn ng467_the_columns_rows_match_where_the_canvas_draws_the_ports() {
    let mut t = tab();
    let [a, b] = t.keys.clone();
    t.map(0, &a, "input");
    t.map(0, &b, "input");
    let c = t.columns();
    let rect = super::stack_columns::pin(PANEL).1;
    // Two ports, half a step each side of the middle.
    let half = operandi_core::rigging::graph_group_arrange::PORT_STEP / 2.;
    for (key, off) in [(&a, -half), (&b, half)] {
        let at = rect.left_center() + vec2(5., off);
        let (input, port) = c.at(at).unwrap();
        assert!(input);
        assert_eq!(port.unwrap().name, t.value(0, key, "in"));
    }
    assert!(c.at(rect.center()).is_none());
}

/// The tab drawn for one frame with `events`.
fn frame(t: &mut Tab, ctx: &eframe::egui::Context, events: Vec<eframe::egui::Event>) {
    let raw = eframe::egui::RawInput {
        // A window wider than the graph, as in the app.
        screen_rect: Some(PANEL.with_max_x(1300.)),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        let side = eframe::egui::SidePanel::right("beside").resizable(false);
        side.frame(eframe::egui::Frame::NONE)
            .exact_width(1300. - PANEL.width())
            .show(ctx, |_| {});
        let panel = eframe::egui::CentralPanel::default();
        panel
            .frame(eframe::egui::Frame::NONE)
            .show(ctx, |ui| t.app.stack_level_body(ui));
    });
}

/// Sylvain's QA, 2026-12-28: with the real mouse, a wire dragged from a fed
/// left port to another step's port, then to its + IN.
#[test]
fn ng467_the_mouse_drags_from_the_left_column_to_a_step() {
    use crate::tests::pointer;
    use eframe::egui::{Event, Modifiers};
    let mut t = tab();
    let key = t.keys[0].clone();
    t.feed(0, &key);
    t.map(1, &key, "input");
    let ctx = eframe::egui::Context::default();
    frame(&mut t, &ctx, vec![]);
    frame(&mut t, &ctx, vec![]);
    // Where the canvas drew the two ports.
    let model = t.model();
    let anchor = std::cell::Cell::new(None);
    eframe::egui::__run_test_ui(|ui| {
        anchor.set(Some(super::schematic_canvas::rig_style(ui).anchor));
    });
    let view = t.app.schematic.stack.shell.view;
    let shown = view.transform(PANEL, anchor.get().unwrap()).snapped();
    let b = |k: &str| model.boxes.iter().find(|b| b.id.0 == k).unwrap();
    let step = b(&format!("op:{}", t.steps[1]));
    let rect = shown.rect_to_screen(step.page_rect());
    // The fed port is the upper of the two: half a row above the middle.
    let banks = b(COLUMNS).banks.unwrap();
    let off = vec2(banks.depth[0], -banks.step / 2.) * shown.zoom;
    let from = super::stack_columns::pin(PANEL).1.left_center() + off;
    let y = step.port(&key, Side::Input).unwrap().y * shown.zoom;
    let to = rect.left_top() + vec2(0., y);
    let drag = |t: &mut Tab, to: Pos2| {
        frame(t, &ctx, vec![Event::PointerMoved(from)]);
        frame(t, &ctx, vec![pointer(from, true, Modifiers::NONE)]);
        for k in 1..=6 {
            let p = from + (to - from) * (k as f32 / 6.);
            frame(t, &ctx, vec![Event::PointerMoved(p)]);
        }
        frame(t, &ctx, vec![Event::PointerMoved(to)]);
        frame(t, &ctx, vec![pointer(to, false, Modifiers::NONE)]);
        frame(t, &ctx, vec![]);
    };
    drag(&mut t, to);
    assert!(t.fed(0, &key) && t.fed(1, &key), "{}", t.app.status);
    // Its + IN shows under it while the wire is drawn, and opens the menu.
    let flow = crate::node_canvas::dots::Orientation::Horizontal;
    let (plus, _) = crate::node_canvas::dots::button_spot(rect, flow, true, 0);
    drag(&mut t, plus);
    let pick = t.app.schematic.pick.as_ref().expect("the + IN menu");
    let line = pick.line.as_deref().unwrap_or_default();
    assert!(pick.input && line.contains("pos.X"), "{line}");
}

/// Sylvain's QA, 2026-12-28: with the real mouse, a value dragged out of a
/// step's + OUT list to the right column becomes an output.
#[test]
fn ng467_the_mouse_drags_from_the_out_list_to_the_right_column() {
    use crate::tests::pointer;
    use eframe::egui::{Event, Id, Modifiers};
    // The list opens clear of the column, then over it (a graph narrower
    // than the window), from a "+" beside the right edge.
    let drops = [
        (400., RIGHT),
        (400., pos2(890., 580.)),
        (400., pos2(870., PANEL.center().y)),
        (780., pos2(885., 280.)),
    ];
    for (plus, to) in drops {
        let mut t = tab();
        let ctx = eframe::egui::Context::default();
        frame(&mut t, &ctx, vec![]);
        frame(&mut t, &ctx, vec![]);
        t.event_at(
            pos2(plus, 300.),
            CanvasEvent::Clicked(Hits {
                port: Some(t.step(0, ADD, Side::Output)),
                ..Hits::default()
            }),
        );
        for _ in 0..3 {
            frame(&mut t, &ctx, vec![]);
        }
        let menu = ctx
            .memory(|m| m.area_rect(Id::new("schematic-pick")))
            .expect("the + OUT list");
        assert_eq!(menu.contains(to), plus > 700., "{menu:?}");
        // Down the list's dots until one starts a wire.
        let mut y = menu.top() + 30.;
        while t.app.schematic.menu_wire.is_none() && y < menu.bottom() {
            let dot = pos2(menu.right() - 15., y);
            frame(&mut t, &ctx, vec![Event::PointerMoved(dot)]);
            frame(&mut t, &ctx, vec![pointer(dot, true, Modifiers::NONE)]);
            frame(&mut t, &ctx, vec![Event::PointerMoved(dot + vec2(9., 0.))]);
            y += 6.;
        }
        assert!(t.app.schematic.menu_wire.is_some(), "a wire from a dot");
        for k in 1..=6 {
            let p = pos2(600., 300.) + (to - pos2(600., 300.)) * (k as f32 / 6.);
            frame(&mut t, &ctx, vec![Event::PointerMoved(p)]);
        }
        frame(&mut t, &ctx, vec![pointer(to, false, Modifiers::NONE)]);
        frame(&mut t, &ctx, vec![]);
        let outs = t.columns().ports.len();
        assert_eq!(outs, 2, "let go at {to:?}: {}", t.app.status);
    }
}
