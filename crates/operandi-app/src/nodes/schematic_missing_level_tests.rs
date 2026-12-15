//! A Schematic panel goes back to a material level that left the scene
//! and came back (schematic_missing_level.rs), unless Schematic: Open at
//! Top Level is on.
use crate::nodes::schematic_missing_level::MissingLevel;
use crate::tests::box_app;
use crate::*;
use operandi_core::shader_tree::{NewLayer, ShaderTreeEdit};

const GRAPH_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/node-graphs/noise_ramp.json"
);

/// One frame of the Node View tab's Schematic panel.
fn draw(a: &mut Operandi, ctx: &Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 600.))),
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.node_view_tab(ui));
    });
}

/// A box scene with a Material Group shown in the Node View tab's panel,
/// which doesn't follow the selection (so only the level rules move it).
fn group_shown() -> (Operandi, Context, u64) {
    let ctx = Context::default();
    let mut a = box_app();
    a.editor
        .dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::Group,
            selected: None,
        }))
        .unwrap();
    let group = a.editor.scene.shader_tree.next_id - 1;
    a.shading.selected = vec![group];
    a.execute("operandi.window.nodeView");
    a.execute("operandi.graph.followSelection on:false");
    draw(&mut a, &ctx);
    assert_eq!(a.graph_window.group, Some(group), "{}", a.status);
    (a, ctx, group)
}

fn at_top(a: &Operandi) -> bool {
    a.graph_window.group.is_none() && a.graph_window.graph.is_none()
}

#[test]
fn a_group_undone_and_redone_comes_back_in_its_panel() {
    let (mut a, ctx, group) = group_shown();
    a.run(Command::Undo);
    draw(&mut a, &ctx);
    assert!(at_top(&a), "the panel is at the top level while it is gone");
    assert_eq!(a.schematic_path().text(), "Scene");
    a.run(Command::Redo);
    draw(&mut a, &ctx);
    assert_eq!(a.graph_window.group, Some(group));
    assert!(a.graph_window.missing.is_none());
}

#[test]
fn a_node_graph_and_its_layer_come_back_after_undo_and_redo() {
    let ctx = Context::default();
    let mut a = box_app();
    a.execute(&format!(
        "operandi.nodeMaterial.import filename:{GRAPH_FIXTURE}"
    ));
    let layer = *a.shading.selected.last().expect("the imported layer");
    let graph = a.editor.scene.shader_tree.node_graphs.graphs[0].id;
    a.execute("operandi.window.nodeView");
    a.execute("operandi.graph.followSelection on:false");
    a.execute(&format!("operandi.graph.openLevel level:mtlx:{graph}"));
    draw(&mut a, &ctx);
    assert_eq!(a.graph_window.graph, Some(graph), "{}", a.status);
    a.run(Command::Undo);
    draw(&mut a, &ctx);
    assert!(at_top(&a));
    a.run(Command::Redo);
    draw(&mut a, &ctx);
    assert_eq!(a.graph_window.graph, Some(graph));
    assert_eq!(a.graph_window.layer, Some(layer));
}

#[test]
fn open_at_top_level_keeps_the_panel_at_the_top() {
    let (mut a, ctx, _) = group_shown();
    a.execute("pref.value ui.graph_open_at_top true");
    assert!(a.ui_preferences.graph_open_at_top, "{}", a.status);
    a.run(Command::Undo);
    draw(&mut a, &ctx);
    a.run(Command::Redo);
    draw(&mut a, &ctx);
    assert!(
        at_top(&a),
        "the level came back but the panel stays at the top"
    );
}

#[test]
fn a_different_level_with_the_same_id_is_not_taken_for_it() {
    let (mut a, ctx, _) = group_shown();
    a.run(Command::Undo);
    draw(&mut a, &ctx);
    // As if another scene had a group under the same id, named otherwise.
    match a.graph_window.missing.as_mut() {
        Some(MissingLevel::Group { name, .. }) => *name = Some("Another group".into()),
        other => panic!("the group is remembered: {other:?}"),
    }
    a.run(Command::Redo);
    draw(&mut a, &ctx);
    assert!(at_top(&a));
}

#[test]
fn going_somewhere_else_forgets_the_missing_level() {
    let (mut a, ctx, _) = group_shown();
    a.run(Command::Undo);
    draw(&mut a, &ctx);
    a.execute("operandi.graph.openLevel level:rig");
    a.run(Command::Redo);
    draw(&mut a, &ctx);
    assert!(at_top(&a));
    assert!(a.graph_window.missing.is_none());
}

#[test]
fn open_at_top_level_is_off_by_default() {
    assert!(!crate::ui_preferences::UiPreferences::default().graph_open_at_top);
}
