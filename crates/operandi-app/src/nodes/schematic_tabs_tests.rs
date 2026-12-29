//! Node graph plan 4.7 (#1762): the Schematic panel's tabs (NG-450,
//! NG-451): pins, the Items list pick, close, reorder.
use super::schematic_instances::Domain;
use super::schematic_tabs::{Tab, Tabs};
use crate::tests::box_app;
use eframe::egui;
use operandi_core::Command;
use operandi_core::schematic_pages::PageId;

const CUBE: &str = "prim.cube.item";

/// The app with `n` meshes, each with a one-step stack, its panel drawn
/// once; their ids.
fn meshes(n: usize) -> (crate::Operandi, Vec<u64>) {
    let mut app = box_app();
    let mut ids = Vec::new();
    for _ in 0..n {
        app.editor.scene.new_mesh().unwrap();
        let id = app.editor.scene.items.last().unwrap().id;
        app.editor.scene.selection.item = Some(id);
        app.editor
            .dispatch(Command::MeshOpCreate(CUBE.into()))
            .unwrap();
        ids.push(id);
    }
    app.editor.scene.selection.item = None;
    app.schematic_tabs_frame();
    (app, ids)
}

fn tabs(app: &mut crate::Operandi) -> Tabs {
    app.schematics.current_mut().tabs.clone()
}

/// What the tabs show, with `*` on the active one and `+` on pinned ones.
fn strip(app: &mut crate::Operandi) -> Vec<String> {
    let t = tabs(app);
    (t.list.iter().enumerate())
        .map(|(i, e)| {
            let what = match &e.tab {
                Tab::Rig(_) => "rig".to_string(),
                Tab::Group(_, g) => format!("group {g}"),
                Tab::Stack(id) => format!("stack {id}"),
                Tab::Material(_) => "material".into(),
                Tab::Preset(id) => format!("preset {id}"),
            };
            format!(
                "{}{}{what}",
                if i == t.active { "*" } else { "" },
                if e.pinned { "+" } else { "" }
            )
        })
        .collect()
}

/// A pick in the Items list, then the panel's next frame.
fn list_pick(app: &mut crate::Operandi, item: Option<u64>) {
    app.editor.scene.selection.item = item;
    app.schematics.list_picked(item);
    app.schematic_tabs_frame();
}

#[test]
fn ng450_the_workspace_tab_is_there_pinned_and_no_stack_tab() {
    let (mut app, _) = meshes(2);
    assert_eq!(strip(&mut app), ["*+rig"]);
}

#[test]
fn ng451_a_list_pick_opens_one_unpinned_stack_tab_and_moves_it() {
    let (mut app, ids) = meshes(2);
    list_pick(&mut app, Some(ids[0]));
    assert_eq!(strip(&mut app), ["+rig", &format!("*stack {}", ids[0])]);
    assert_eq!(app.schematic.stack.item, Some(ids[0]));
    list_pick(&mut app, Some(ids[1]));
    assert_eq!(strip(&mut app), ["+rig", &format!("*stack {}", ids[1])]);
    assert_eq!(app.schematic.stack.item, Some(ids[1]));
}

#[test]
fn ng451_a_pinned_tab_stays_and_the_next_pick_opens_a_new_tab() {
    let (mut app, ids) = meshes(2);
    list_pick(&mut app, Some(ids[0]));
    app.schematics.current_mut().tabs.toggle_pin(1);
    list_pick(&mut app, Some(ids[1]));
    let (a, b) = (ids[0], ids[1]);
    assert_eq!(
        strip(&mut app),
        [
            "+rig".to_string(),
            format!("+stack {a}"),
            format!("*stack {b}")
        ]
    );
    // Picking the pinned one: its tab comes forward, never a second tab on
    // it, and the unpinned tab of the mesh no longer picked goes away.
    list_pick(&mut app, Some(a));
    assert_eq!(
        strip(&mut app),
        ["+rig".to_string(), format!("*+stack {a}")]
    );
    assert_eq!(app.schematic.stack.item, Some(a));
}

#[test]
fn ng451_picking_an_item_without_a_stack_closes_the_unpinned_stack_tab() {
    let (mut app, ids) = meshes(1);
    list_pick(&mut app, Some(ids[0]));
    let camera = app.editor.scene.items[0].id;
    assert!(!ids.contains(&camera));
    list_pick(&mut app, Some(camera));
    assert_eq!(strip(&mut app), ["*+rig"]);
    assert_eq!(app.schematics.current_mut().domain, Domain::Rig);
}

#[test]
fn ng451_picking_a_node_in_a_graph_changes_no_tab() {
    let (mut app, ids) = meshes(2);
    list_pick(&mut app, Some(ids[0]));
    // A pick that isn't the Items list's: the selection moves, the tabs don't.
    app.editor.scene.selection.item = Some(ids[1]);
    app.schematic_tabs_frame();
    assert_eq!(strip(&mut app), ["+rig", &format!("*stack {}", ids[0])]);
}

#[test]
fn ng451_one_unpinned_stack_tab_at_most() {
    let (mut app, ids) = meshes(2);
    list_pick(&mut app, Some(ids[0]));
    app.schematics.current_mut().tabs.toggle_pin(1);
    list_pick(&mut app, Some(ids[1]));
    // Unpinning the first pins the second.
    app.schematics.current_mut().tabs.toggle_pin(1);
    let t = tabs(&mut app);
    assert_eq!((t.list[1].pinned, t.list[2].pinned), (false, true));
}

#[test]
fn ng450_any_tab_closes_and_closing_them_all_leaves_the_panel_empty() {
    let (mut app, ids) = meshes(1);
    list_pick(&mut app, Some(ids[0]));
    let next = app.schematics.current_mut().tabs.close(1);
    assert_eq!(next, Some(Tab::Rig(PageId::All)));
    app.schematic_show_tab(&next.unwrap());
    app.schematic_tabs_frame();
    // The Workspace tab closes too, and the panel stays empty.
    assert_eq!(app.schematics.current_mut().tabs.close(0), None);
    app.schematic_tabs_frame();
    assert!(tabs(&mut app).list.is_empty());
    // A pick in the list opens the stack again.
    list_pick(&mut app, Some(ids[0]));
    assert_eq!(strip(&mut app), [format!("*stack {}", ids[0])]);
}

#[test]
fn ng450_plus_opens_a_pinned_tab_and_never_a_second_one_on_the_same_graph() {
    let (mut app, ids) = meshes(2);
    let t = &mut app.schematics.current_mut().tabs;
    t.open(Tab::Stack(ids[0]));
    t.open(Tab::Rig(PageId::All));
    assert_eq!(t.tabs(), [Tab::Rig(PageId::All), Tab::Stack(ids[0])]);
    assert_eq!(t.active, 0);
    assert!(t.list[1].pinned);
}

#[test]
fn ng450_tabs_drag_to_a_new_place() {
    let (mut app, ids) = meshes(2);
    let t = &mut app.schematics.current_mut().tabs;
    t.open(Tab::Stack(ids[0]));
    t.open(Tab::Stack(ids[1]));
    // The last tab to the front; the active one stays active.
    t.move_tab(2, 0);
    let rig = Tab::Rig(PageId::All);
    assert_eq!(
        t.tabs(),
        [Tab::Stack(ids[1]), rig.clone(), Tab::Stack(ids[0])]
    );
    assert_eq!(t.active_tab(), Some(&Tab::Stack(ids[1])));
    // The first to the end.
    t.move_tab(0, 3);
    assert_eq!(t.tabs(), [rig, Tab::Stack(ids[0]), Tab::Stack(ids[1])]);
}

#[test]
fn ng450_a_stack_thats_gone_loses_its_tab() {
    let (mut app, ids) = meshes(1);
    app.execute(&format!("operandi.graph.openLevel level:stack:{}", ids[0]));
    app.schematic_tabs_frame();
    app.execute(&format!("item.delete item:{}", ids[0]));
    assert!(app.editor.scene.item(ids[0]).is_none(), "{}", app.status);
    app.schematic_tabs_frame();
    assert_eq!(strip(&mut app), ["*+rig"]);
}

/// One frame of the tab strip alone, with `events`.
fn strip_frame(app: &mut crate::Operandi, ctx: &egui::Context, events: Vec<egui::Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900., 300.),
        )),
        events,
        focused: true,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.schematic_tab_strip(ui));
    });
}

#[test]
fn ng450_dragging_a_tab_with_the_mouse_moves_it() {
    use crate::tests::pointer;
    let (mut app, ids) = meshes(2);
    let t = &mut app.schematics.current_mut().tabs;
    t.open(Tab::Stack(ids[0]));
    t.open(Tab::Stack(ids[1]));
    let ctx = egui::Context::default();
    strip_frame(&mut app, &ctx, vec![]);
    let rects = tabs(&mut app).rects;
    assert_eq!(rects.len(), 3);
    // Grab the last tab by its name and let go left of the first tab's middle.
    let from = rects[2].center();
    let to = egui::pos2(rects[0].left() + 4., rects[0].center().y);
    let none = egui::Modifiers::NONE;
    strip_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(from)]);
    strip_frame(&mut app, &ctx, vec![pointer(from, true, none)]);
    for k in 1..=8 {
        let p = from + (to - from) * (k as f32 / 8.);
        strip_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(p)]);
    }
    strip_frame(&mut app, &ctx, vec![pointer(to, false, none)]);
    strip_frame(&mut app, &ctx, vec![]);
    let rig = Tab::Rig(PageId::All);
    assert_eq!(
        tabs(&mut app).tabs(),
        [Tab::Stack(ids[1]), rig, Tab::Stack(ids[0])]
    );
}

const WOOD: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/material-graph/painted-wood.mtlx"
);
const BRICK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/materialx-examples/StandardSurface/standard_surface_brick_procedural.mtlx"
);

/// Imports `file`, opens its graph in a tab, and returns the graph's id.
fn material(app: &mut crate::Operandi, file: &str) -> u64 {
    app.execute(&format!("operandi.materialx.import filename:\"{file}\""));
    let graphs = &app.editor.scene.shader_tree.node_graphs.graphs;
    let id = graphs.last().expect("imported").id;
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
    app.schematic_tabs_frame();
    id
}

fn labels(app: &mut crate::Operandi) -> Vec<String> {
    let all = tabs(app).tabs();
    all.iter().map(|t| app.schematic_tab_label(t)).collect()
}

/// Sylvain, 2026-12-28: every material tab had the name of the one shown.
#[test]
fn ng450_each_material_tab_keeps_its_own_name() {
    let mut app = box_app();
    app.schematic_tabs_frame();
    material(&mut app, WOOD);
    material(&mut app, BRICK);
    let before = labels(&mut app);
    assert_eq!(before.len(), 3, "{before:?}");
    assert_ne!(before[1], before[2]);
    let first = tabs(&mut app).tabs()[1].clone();
    app.schematic_show_tab(&first);
    app.schematic_tabs_frame();
    assert_eq!(labels(&mut app), before);
    assert_eq!(tabs(&mut app).active, 1);
}

#[test]
fn ng450_a_material_thats_gone_loses_its_tab() {
    let mut app = box_app();
    app.schematic_tabs_frame();
    material(&mut app, WOOD);
    assert_eq!(strip(&mut app), ["+rig", "*+material"]);
    app.editor.scene.shader_tree = Default::default();
    app.schematic_tabs_frame();
    assert_eq!(strip(&mut app), ["*+rig"]);
}

/// Sylvain, 2026-12-28: ids start again in each scene, so a tab kept from
/// one scene opened another scene's material, or none.
#[test]
fn each_open_scene_has_its_own_tabs() {
    let mut app = box_app();
    app.schematic_tabs_frame();
    let wood = material(&mut app, WOOD);
    app.new_scene_tab();
    app.schematic_tabs_frame();
    assert_eq!(strip(&mut app), ["*+rig"]);
    assert_eq!(app.graph_window.graph, None);
    material(&mut app, BRICK);
    let brick = labels(&mut app);
    // A pick made here isn't for the other scene.
    app.schematics.list_picked(Some(1));
    app.switch_scene_now(0);
    app.schematic_tabs_frame();
    assert_eq!(strip(&mut app), ["+rig", "*+material"]);
    assert_eq!(app.graph_window.graph, Some(wood));
    assert_ne!(labels(&mut app), brick);
    app.switch_scene_now(1);
    app.schematic_tabs_frame();
    assert_eq!(labels(&mut app), brick);
}

/// A Schematic window's tabs, parked while another panel is current.
#[test]
fn a_parked_panels_tabs_stay_with_their_scene_too() {
    let mut app = box_app();
    app.schematic_tabs_frame();
    material(&mut app, WOOD);
    let docked = app.schematics.current();
    app.schematic_new_window();
    assert_ne!(app.schematics.current(), docked);
    app.new_scene_tab();
    app.schematic_checkout(docked);
    app.schematic_tabs_frame();
    assert_eq!(strip(&mut app), ["*+rig"]);
}

#[test]
fn closing_the_last_scene_starts_the_tabs_afresh() {
    let mut app = box_app();
    app.schematic_tabs_frame();
    material(&mut app, WOOD);
    app.close_active_scene();
    app.schematic_tabs_frame();
    assert_eq!(strip(&mut app), ["*+rig"]);
    assert_eq!(app.graph_window.graph, None);
}
