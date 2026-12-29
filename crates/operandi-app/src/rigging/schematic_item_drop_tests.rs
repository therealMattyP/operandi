//! Items dropped from the Items list onto the rig Schematic (node graph
//! 2.2b): new nodes at the drop, spaced on a line across the flow.
use super::schematic_canvas_tests::{Rig, button};
use super::schematic_item_drop::drop_places;
use crate::node_canvas::dots::Orientation;
use crate::render::pass_group_tree_ui::ItemsDrag;
use eframe::egui::{self, Event, Modifiers, PointerButton};
use operandi_core::schematic_layout::Metrics;

fn keys(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("item:{i}")).collect()
}

#[test]
fn several_items_line_up_across_a_left_to_right_flow() {
    let m = Metrics::default();
    let p = drop_places(&keys(3), [100., 200.], Orientation::Horizontal, &m);
    let xs: Vec<f32> = p.iter().map(|(_, a)| a[0]).collect();
    let ys: Vec<f32> = p.iter().map(|(_, a)| a[1]).collect();
    assert_eq!(xs, [100., 100., 100.], "one column");
    assert_eq!(ys[1], 200., "centred on the drop");
    assert!(
        (ys[1] - ys[0] - (ys[2] - ys[1])).abs() < 1e-3,
        "evenly spaced"
    );
    assert!(ys[1] - ys[0] > m.head_h + m.row_h, "no overlap");
}

#[test]
fn several_items_line_up_across_a_top_to_bottom_flow() {
    let m = Metrics::default();
    let p = drop_places(&keys(2), [100., 200.], Orientation::Vertical, &m);
    assert_eq!(p[0].1[1], p[1].1[1], "one row");
    assert!(p[1].1[0] - p[0].1[0] > m.node_w, "side by side, no overlap");
    assert_eq!(p[0].1[0] + p[1].1[0], 200., "centred on the drop");
}

#[test]
fn dropping_items_from_the_items_list_adds_their_nodes_in_one_step() {
    let mut rig = Rig::new();
    let before: Vec<u64> = rig.s.a.editor.scene.items.iter().map(|i| i.id).collect();
    rig.s.a.editor.scene.new_mesh().unwrap();
    rig.s.a.editor.scene.new_mesh().unwrap();
    let new: Vec<u64> = rig
        .s
        .a
        .editor
        .scene
        .items
        .iter()
        .map(|i| i.id)
        .filter(|id| !before.contains(id))
        .collect();
    let (a, b) = (new[0], new[1]);
    let on_page = rig.s.ids[0];
    let at = rig.canvas().center();
    // The pointer goes down in the Items list, outside the canvas
    // (simulated here by the payload set while it is held), and comes up
    // over the canvas.
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![button(
        at,
        PointerButton::Primary,
        true,
        Modifiers::NONE,
    )]);
    egui::DragAndDrop::set_payload(&rig.ctx, ItemsDrag(vec![a, b, on_page]));
    let (_, lines) = rig.frame(vec![button(
        at,
        PointerButton::Primary,
        false,
        Modifiers::NONE,
    )]);
    rig.frame(vec![]);
    let lines: Vec<String> = lines
        .into_iter()
        .filter(|l| l.starts_with("operandi.rig."))
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("operandi.rig.schematicPlace"),
        "{lines:?}"
    );
    // Only the two new items: the one already on the page stays put.
    assert!(lines[0].contains(&format!("item:{a}@")), "{lines:?}");
    assert!(lines[0].contains(&format!("item:{b}@")), "{lines:?}");
    assert!(!lines[0].contains(&format!("item:{on_page}@")), "{lines:?}");
    let page = rig.s.a.schematic.page.expect("a page");
    let view = rig.s.a.schematic_page(page);
    let (pa, pb) = (
        view.positions[&format!("item:{a}")],
        view.positions[&format!("item:{b}")],
    );
    assert_eq!(pa[0], pb[0], "one column in a left-to-right flow");
    assert!(pb[1] > pa[1]);
}

/// Lets a channel drag go at `at`, as if it came from Properties.
fn drop_channel(rig: &mut Rig, channel: String, at: egui::Pos2) -> Vec<String> {
    let drag = crate::form::rows::ChannelDrag {
        channels: vec![channel],
        selected: false,
    };
    drop_payload(rig, drag, at)
}

#[test]
fn ng177_a_channel_dropped_on_its_node_s_left_half_maps_as_an_input() {
    let mut rig = Rig::new();
    let (id, key) = (rig.s.ids[0], rig.item(0));
    let corner = rig.node_screen(&key).expect("on the page");
    let lines = drop_channel(
        &mut rig,
        format!("{id}:scl.Y"),
        corner + egui::vec2(8., 12.),
    );
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].ends_with("as:input"), "{lines:?}");
    let map = operandi_core::rigging::rig_node_maps::map_of(&rig.s.a.editor.scene, id).unwrap();
    assert_eq!(map.inputs, vec!["scl.Y".to_owned()]);
    // On empty space: an output.
    let empty = rig.canvas().max - egui::vec2(30., 30.);
    let lines = drop_channel(&mut rig, format!("{id}:scl.X"), empty);
    assert!(!lines[0].contains("as:input"), "{lines:?}");
}

/// The Schematic with its only workspace removed, and the middle of its
/// canvas (which an empty Schematic fills the same way).
fn empty_rig() -> (Rig, egui::Pos2) {
    let mut rig = Rig::new();
    let at = rig.canvas().center();
    // Back to the plain items: no rig pieces, links or pages.
    rig.s.a.editor.scene.animation = Default::default();
    rig.frame(vec![]);
    assert_eq!(rig.s.a.schematic.page, None, "no page left");
    (rig, at)
}

/// Presses at `at`, takes up `payload` and lets go; the lines that ran.
fn drop_payload<T: std::any::Any + Send + Sync>(
    rig: &mut Rig,
    payload: T,
    at: egui::Pos2,
) -> Vec<String> {
    rig.frame(vec![Event::PointerMoved(at)]);
    let press = |down| button(at, PointerButton::Primary, down, Modifiers::NONE);
    rig.frame(vec![press(true)]);
    egui::DragAndDrop::set_payload(&rig.ctx, payload);
    let (_, lines) = rig.frame(vec![press(false)]);
    rig.frame(vec![]);
    lines
        .into_iter()
        .filter(|l| l.starts_with("operandi.rig."))
        .collect()
}

/// How far a node may land from the pointer: places are whole page points.
const ROUNDING: f32 = 1.;

#[test]
fn items_dropped_on_an_empty_schematic_start_a_workspace_in_one_step() {
    let (mut rig, at) = empty_rig();
    let (a, b) = (rig.s.ids[0], rig.s.ids[1]);
    let steps = rig.s.a.editor.history.undo.len();
    let gone = u64::MAX;
    let lines = drop_payload(&mut rig, ItemsDrag(vec![a, gone, b]), at);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("operandi.rig.workspaceAdd"),
        "{lines:?}"
    );
    assert_eq!(rig.s.a.editor.history.undo.len(), steps + 1);
    let nodes = &rig.s.a.editor.scene.animation.rig.workspaces[0].nodes;
    assert_eq!(nodes.len(), 2, "only items in the scene");
    let (pa, pb) = (
        rig.node_screen(&format!("item:{a}")).expect("a's node"),
        rig.node_screen(&format!("item:{b}")).expect("b's node"),
    );
    let mid = pa + (pb - pa) / 2.;
    assert!((mid - at).length() <= ROUNDING, "{mid:?} at {at:?}");
    rig.s.a.execute("app.undo");
    assert!(rig.s.a.editor.scene.animation.rig.workspaces.is_empty());
}

#[test]
fn items_no_longer_in_the_scene_start_no_workspace() {
    let (mut rig, at) = empty_rig();
    let lines = drop_payload(&mut rig, ItemsDrag(vec![u64::MAX]), at);
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn a_channel_dropped_on_an_empty_schematic_lands_at_the_drop() {
    let (mut rig, at) = empty_rig();
    let (id, key) = (rig.s.ids[0], rig.item(0));
    drop_channel(&mut rig, format!("{id}:pos.X"), at);
    assert_eq!(rig.s.a.editor.scene.animation.rig.workspaces.len(), 1);
    let node = rig.node_screen(&key).expect("the item's node");
    assert!((node - at).length() <= ROUNDING, "{node:?} at {at:?}");
}

#[test]
fn a_drop_after_undoing_the_page_lands_at_the_drop_again() {
    let (mut rig, at) = empty_rig();
    let (id, key) = (rig.s.ids[0], rig.item(0));
    drop_payload(&mut rig, ItemsDrag(vec![id]), at);
    // The first page is panned, then undone.
    let page = rig.s.a.schematic.page.expect("a page");
    rig.s.a.schematic.set_view(page, egui::vec2(70., -40.), 1.);
    rig.s.a.execute("app.undo");
    rig.frame(vec![]);
    assert_eq!(rig.s.a.schematic.page, None, "undone");
    drop_payload(&mut rig, ItemsDrag(vec![id]), at);
    let node = rig.node_screen(&key).expect("the item's node");
    assert!((node - at).length() <= ROUNDING, "{node:?} at {at:?}");
}
