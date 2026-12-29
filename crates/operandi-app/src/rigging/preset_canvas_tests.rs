//! Node graph 5.2 (#1732): a tool preset's graph on the Schematic panel
//! (`preset_canvas.rs`; spec page 05, NG-292..299). The user preset table
//! is the app's, shared by every test, so each test copies a factory
//! preset no other test copies.
use crate::node_canvas::events::{CanvasEvent, MoveEnd};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::BoxId;
use crate::node_canvas::value_cell::{CellEdit, CellKind, ValueCell};
use crate::nodes::schematic_instances::Domain;
use crate::nodes::schematic_tabs::Tab;
use crate::tests::box_app;
use eframe::egui::Pos2;
use operandi_core::Command;
use operandi_core::tool_preset_graph as pg;
use operandi_core::tool_preset_user as user;

fn domain(app: &crate::Operandi) -> Domain {
    app.schematics.get(app.schematics.current()).unwrap().domain
}

/// A user copy of factory preset `from`, shown on the Schematic.
fn copy_shown(app: &mut crate::Operandi, from: &str) -> String {
    app.execute(&format!("operandi.toolPreset.duplicate preset:{from}"));
    let id = app.tool_presets.selected.clone().expect("the copy");
    app.execute(&format!("operandi.graph.openLevel level:preset:{id}"));
    id
}

/// Runs one canvas event the way the level's body does.
fn event(app: &mut crate::Operandi, id: &str, e: CanvasEvent) {
    let g = pg::build(id).unwrap();
    let table = user::source(id).unwrap();
    app.preset_event(&g, &table, e);
}

fn slots(id: &str) -> Vec<String> {
    pg::layers(&user::source(id).unwrap())
        .iter()
        .map(|l| l["slot"].as_str().unwrap().to_owned())
        .collect()
}

fn hits_node(key: &str) -> Hits {
    Hits {
        node: Some(BoxId::new(key)),
        ..Hits::default()
    }
}

#[test]
fn ng295_a_preset_opens_as_a_level_with_its_breadcrumb() {
    let mut app = box_app();
    app.execute("operandi.graph.openLevel level:preset:Flex");
    assert_eq!(domain(&app), Domain::Preset, "{}", app.status);
    assert_eq!(
        app.schematic_path().text(),
        "Scene › Tool Presets › Flex (read only)"
    );
    assert_eq!(app.schematic_tab_here(), Tab::Preset("Flex".into()));
    assert_eq!(app.tool_presets.selected.as_deref(), Some("Flex"));
    app.execute("operandi.graph.openLevel level:preset:NoSuchPreset");
    assert_eq!(app.status, "There is no level preset:NoSuchPreset");
}

#[test]
fn ng295_a_list_pick_goes_in_the_unpinned_preset_tab() {
    let mut app = box_app();
    app.schematic_tabs_frame();
    let tabs = |app: &mut crate::Operandi| app.schematics.current_mut().tabs.clone();
    app.schematics.preset_picked("Flex");
    app.schematic_tabs_frame();
    assert_eq!(app.schematic_tab_here(), Tab::Preset("Flex".into()));
    let count = tabs(&mut app).list.len();
    // Another pick: the same unpinned tab takes it.
    app.schematics.preset_picked("xfrm.magnet");
    app.schematic_tabs_frame();
    assert_eq!(app.schematic_tab_here(), Tab::Preset("xfrm.magnet".into()));
    assert_eq!(tabs(&mut app).list.len(), count);
    // Pinned, it keeps its preset; the next pick opens a new tab.
    let t = tabs(&mut app);
    let i = t.active;
    app.schematics.current_mut().tabs.toggle_pin(i);
    app.schematics.preset_picked("Flex");
    app.schematic_tabs_frame();
    let t = tabs(&mut app);
    assert_eq!(t.list.len(), count + 1);
    assert!(t.list[i].pinned && t.list[i].tab == Tab::Preset("xfrm.magnet".into()));
    // Picking the pinned one's preset brings its tab forward: never two.
    app.schematics.preset_picked("xfrm.magnet");
    app.schematic_tabs_frame();
    let t = tabs(&mut app);
    assert_eq!(t.active, i);
    assert_eq!(t.list.len(), count + 1);
}

#[test]
fn ng297_drop_on_a_chain_wire_moves_a_layer_and_undo_brings_it_back() {
    let mut app = box_app();
    let id = copy_shown(&mut app, "SoftSelectionMove");
    assert_eq!(slots(&id), ["action_center", "action_axis", "falloff"]);
    app.schematic.preset.drop_wire = Some(0);
    event(
        &mut app,
        &id,
        CanvasEvent::MoveEnded {
            id: BoxId::new("layer:falloff"),
            from: [0., 0.],
            to: [10., 10.],
            end: MoveEnd::Finished,
        },
    );
    assert_eq!(
        slots(&id),
        ["falloff", "action_center", "action_axis"],
        "{}",
        app.status
    );
    app.run(Command::Undo);
    assert_eq!(slots(&id), ["action_center", "action_axis", "falloff"]);
    app.run(Command::Redo);
    assert_eq!(slots(&id)[0], "falloff");
    // A move off the chain keeps the place (NG-296).
    event(
        &mut app,
        &id,
        CanvasEvent::MoveEnded {
            id: BoxId::new("tool"),
            from: [0., 0.],
            to: [-40., 30.],
            end: MoveEnd::Finished,
        },
    );
    assert_eq!(
        pg::place(&user::source(&id).unwrap(), "tool"),
        Some([-40., 30.])
    );
    app.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn ng297_add_and_delete_layers_and_the_ends_stay() {
    let mut app = box_app();
    let id = copy_shown(&mut app, "SoftSelectionRotate");
    let before = slots(&id);
    assert!(!before.contains(&"snapping".to_owned()));
    let g = pg::build(&id).unwrap();
    let table = user::source(&id).unwrap();
    // Right-click empty space: the Add menu, adding at the end.
    app.preset_event(
        &g,
        &table,
        CanvasEvent::ContextMenu {
            hits: Hits::default(),
            page: Pos2::ZERO,
            screen: Pos2::new(5., 5.),
        },
    );
    assert_eq!(app.schematic.preset.menu.map(|m| m.0), Some(None));
    app.schematic.preset.menu = None;
    app.preset_change_for_test(&id, |t| pg::add_layer(t, "snapping", None));
    assert_eq!(slots(&id).last().map(String::as_str), Some("snapping"));
    // Delete on the Preset node: the ends stay.
    event(&mut app, &id, CanvasEvent::Clicked(hits_node("preset")));
    event(&mut app, &id, CanvasEvent::DeleteKey { backspace: false });
    assert!(app.status.contains("two ends"), "{}", app.status);
    // Delete on the layer removes it; undo puts it back.
    event(
        &mut app,
        &id,
        CanvasEvent::Clicked(hits_node("layer:snapping")),
    );
    event(&mut app, &id, CanvasEvent::DeleteKey { backspace: false });
    assert_eq!(slots(&id), before);
    app.run(Command::Undo);
    assert!(slots(&id).contains(&"snapping".to_owned()));
    app.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn ng292_a_value_click_opens_its_editor_and_expose_is_a_step() {
    let mut app = box_app();
    let id = copy_shown(&mut app, "SoftSelectionScale");
    let port = crate::node_canvas::model::PortRef::new(
        "falloff",
        "v:falloff.shape",
        crate::node_canvas::model::Side::Input,
    );
    event(
        &mut app,
        &id,
        CanvasEvent::Clicked(Hits {
            node: Some(BoxId::new("falloff")),
            port: Some(port),
            ..Hits::default()
        }),
    );
    let edit = app.schematic.preset.edit.clone().map(|e| e.0);
    assert_eq!(edit.as_deref(), Some("falloff.shape"));
    let steps = app.editor.history.undo.len();
    app.preset_change_for_test(&id, |t| {
        pg::toggle_exposed(t, "falloff.shape");
        Ok(())
    });
    assert_eq!(pg::exposed(&user::source(&id).unwrap()), ["falloff.shape"]);
    assert_eq!(app.editor.history.undo.len(), steps + 1);
    let g = pg::build(&id).unwrap();
    let notes = &g.node(pg::PRESET).unwrap().notes;
    assert_eq!(notes[1], "Exposed: Shape");
    app.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn ng298_a_factory_presets_graph_refuses_every_edit() {
    let mut app = box_app();
    app.execute("operandi.graph.openLevel level:preset:Flex");
    let before = user::source("Flex").unwrap();
    event(
        &mut app,
        "Flex",
        CanvasEvent::Clicked(hits_node("layer:falloff")),
    );
    event(
        &mut app,
        "Flex",
        CanvasEvent::DeleteKey { backspace: false },
    );
    assert_eq!(app.status, pg::READ_ONLY);
    // The banner lights up, and the node stays selected (Sylvain's QA,
    // 2026-12-27).
    assert!(std::mem::take(&mut app.schematic.preset.refused));
    assert!(
        app.schematic
            .preset
            .shell
            .selected
            .contains("layer:falloff")
    );
    app.status.clear();
    event(&mut app, "Flex", CanvasEvent::Refused(pg::READ_ONLY.into()));
    assert_eq!(app.status, pg::READ_ONLY);
    assert!(app.schematic.preset.refused);
    event(
        &mut app,
        "Flex",
        CanvasEvent::ContextMenu {
            hits: Hits::default(),
            page: Pos2::ZERO,
            screen: Pos2::ZERO,
        },
    );
    assert!(app.schematic.preset.menu.is_none());
    assert_eq!(user::source("Flex").unwrap(), before);
}

#[test]
fn ng290_the_canvas_draws_the_chain_with_its_value_rows() {
    let g = pg::build("Flex").unwrap();
    let table = user::source("Flex").unwrap();
    let ctx = eframe::egui::Context::default();
    let mut model = None;
    let _ = ctx.run(Default::default(), |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            model = Some(super::preset_canvas::preset_model(
                ui,
                &g,
                &table,
                &super::preset_canvas::PresetLevel::default(),
            ));
        });
    });
    let model = model.unwrap();
    assert_eq!(model.boxes.len(), 6);
    assert_eq!(model.wires.len(), 5, "four chain wires and the falloff's");
    let center = model
        .boxes
        .iter()
        .find(|b| b.id.0 == "layer:action_center")
        .unwrap();
    let label = center
        .ports
        .iter()
        .find_map(|p| p.label.clone().filter(|l| l.starts_with("Center")));
    assert_eq!(label.as_deref(), Some("Center"));
    assert!(model.boxes.iter().all(|b| !b.movable), "factory: read only");
}

/// Value `key`'s cell on the preset shown, as the level draws it.
fn cell(app: &crate::Operandi, id: &str, node: &str, key: &str) -> ValueCell {
    let (g, table) = (pg::build(id).unwrap(), user::source(id).unwrap());
    let state = &app.schematic.preset;
    let mut model = None;
    let ctx = eframe::egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            model = Some(super::preset_canvas::preset_model(ui, &g, &table, state));
        });
    });
    let cells = super::preset_values::cells(&g, &table, &model.unwrap(), state);
    let found = cells.of(node).iter().find(|(k, _)| k == key);
    found.unwrap_or_else(|| panic!("{node} {key}")).1.clone()
}

fn edit_cell(app: &mut crate::Operandi, id: &str, key: &str, edit: CellEdit) {
    let (g, table) = (pg::build(id).unwrap(), user::source(id).unwrap());
    app.preset_cell_edit(&g, &table, key, edit);
}

#[test]
fn ng95_a_presets_values_edit_in_their_cells_one_step_each() {
    let mut app = box_app();
    let id = copy_shown(&mut app, "SmoothBrush");
    // Its falloff's own kind isn't in the list; Linear is.
    app.preset_change_for_test(&id, |t| {
        pg::set_value(t, "falloff.kind", user::Value::String("linear".into()))
    });
    let steps = |app: &crate::Operandi| app.editor.history.undo.len();
    let value = |key: &str| pg::value(&user::source(&id).unwrap(), key).unwrap();
    // A choice picks from its list.
    let start = steps(&app);
    let find = |app: &crate::Operandi, wanted: fn(&CellKind) -> bool| {
        let g = pg::build(&id).unwrap();
        g.nodes
            .iter()
            .flat_map(|n| n.rows.iter().map(|r| (n.key.clone(), r.key.clone())))
            .find(|(n, k)| wanted(&cell(app, &id, n, k).kind))
            .expect("a value of that kind")
    };
    let (node, key) = find(&app, |k| matches!(k, CellKind::Choice(..)));
    let CellKind::Choice(names, now) = cell(&app, &id, &node, &key).kind else {
        unreachable!()
    };
    let other = usize::from(now == 0);
    edit_cell(&mut app, &id, &key, CellEdit::Picked(other));
    assert_eq!(cell(&app, &id, &node, &key).text, names[other]);
    assert_eq!(steps(&app), start + 1);
    // A number drags: shown as it goes, saved once on release.
    let (node, key) = find(&app, |k| *k == CellKind::Number);
    let (before, shown) = (value(&key), cell(&app, &id, &node, &key).text);
    let drag = |dx, started, stopped, cancel| CellEdit::Drag {
        dx,
        started,
        stopped,
        cancel,
    };
    edit_cell(&mut app, &id, &key, drag(100., true, false, false));
    assert_ne!(cell(&app, &id, &node, &key).text, shown);
    assert_eq!((value(&key), steps(&app)), (before.clone(), start + 1));
    edit_cell(&mut app, &id, &key, drag(0., false, true, true));
    assert_eq!(value(&key), before, "Esc drops it");
    edit_cell(&mut app, &id, &key, drag(100., true, false, false));
    edit_cell(&mut app, &id, &key, drag(0., false, true, false));
    assert_ne!(value(&key), before);
    assert_eq!(steps(&app), start + 2);
    app.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn ng95_a_factory_presets_cells_are_locked() {
    let mut app = box_app();
    app.execute("operandi.graph.openLevel level:preset:Flex");
    let g = pg::build("Flex").unwrap();
    let mut seen = 0;
    for n in &g.nodes {
        for r in &n.rows {
            let c = cell(&app, "Flex", &n.key, &r.key);
            assert_eq!(c.locked.as_deref(), Some(pg::READ_ONLY));
            seen += 1;
        }
    }
    assert!(seen > 0);
}

#[test]
fn ng130c_a_presets_wire_takes_elbows_and_a_new_order_clears_them() {
    let mut app = box_app();
    let id = copy_shown(&mut app, "SoftSelectionMove");
    let g = pg::build(&id).unwrap();
    let key = pg::elbow_key(g.wires.iter().find(|w| w.chain == Some(0)).unwrap());
    let saved = |id: &str| pg::elbows(&user::source(id).unwrap(), &key);
    let on = |elbow| Hits {
        wire: Some("chain:0".into()),
        segment: Some(0),
        elbow,
        ..Hits::default()
    };
    app.schematic.preset.shell.pointer_page = Pos2::new(12., 34.);
    event(&mut app, &id, CanvasEvent::DoubleClicked(on(None)));
    assert_eq!(saved(&id), [[12., 34.]], "{}", app.status);
    let moved = CanvasEvent::ElbowMoved {
        wire: "chain:0".into(),
        index: 0,
        to: [20., 40.],
    };
    event(&mut app, &id, moved);
    assert_eq!(saved(&id), [[20., 40.]]);
    // Picked, Delete takes the elbow and leaves the layers.
    let layers = slots(&id);
    event(&mut app, &id, CanvasEvent::Clicked(on(Some(0))));
    event(&mut app, &id, CanvasEvent::DeleteKey { backspace: false });
    assert!(saved(&id).is_empty());
    assert_eq!(slots(&id), layers);
    app.run(Command::Undo);
    assert_eq!(saved(&id), [[20., 40.]]);
    app.preset_change_for_test(&id, |t| pg::move_layer(t, "falloff", 0));
    assert!(saved(&id).is_empty());
    app.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

/// Runs one canvas event through the shared shell first, as the body does.
fn shell_event(app: &mut crate::Operandi, id: &str, e: CanvasEvent) {
    if let Some(e) = app.schematic.preset.shell.take_selection(e) {
        event(app, id, e);
    }
}

#[test]
fn ng3_6_box_select_then_delete_removes_every_selected_layer_as_one_step() {
    let mut app = box_app();
    let id = copy_shown(&mut app, "SoftSelectionTransform");
    let before = slots(&id);
    assert!(before.len() >= 2, "{before:?}");
    let (a, b) = (pg::layer_key(&before[0]), pg::layer_key(&before[1]));
    shell_event(
        &mut app,
        &id,
        CanvasEvent::Marked {
            boxes: vec![BoxId::new(&a), BoxId::new(&b), BoxId::new("tool")],
            wires: vec![],
            op: crate::node_canvas::marking::SelectOp::Replace,
        },
    );
    shell_event(&mut app, &id, CanvasEvent::DeleteKey { backspace: false });
    assert_eq!(slots(&id), before[2..].to_vec(), "{}", app.status);
    assert!(app.schematic.preset.shell.selected.is_empty());
    app.run(Command::Undo);
    assert_eq!(slots(&id), before, "one undo step brings both back");
    app.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn ng160_shift_click_adds_and_ng210_a_selection_moves_as_one_step() {
    let mut app = box_app();
    let id = copy_shown(&mut app, "SoftSelectionTransform");
    event(&mut app, &id, CanvasEvent::Clicked(hits_node("tool")));
    app.schematic.preset.shell.mods = eframe::egui::Modifiers::SHIFT;
    event(&mut app, &id, CanvasEvent::Clicked(hits_node("preset")));
    app.schematic.preset.shell.mods = eframe::egui::Modifiers::NONE;
    let picked: Vec<&str> = app
        .schematic
        .preset
        .shell
        .selected
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(picked, ["preset", "tool"]);
    event(
        &mut app,
        &id,
        CanvasEvent::MovedWith {
            boxes: vec![(BoxId::new("preset"), [0., 0.], [500., 80.])],
            end: MoveEnd::Finished,
        },
    );
    event(
        &mut app,
        &id,
        CanvasEvent::MoveEnded {
            id: BoxId::new("tool"),
            from: [0., 0.],
            to: [-60., 80.],
            end: MoveEnd::Finished,
        },
    );
    let t = user::source(&id).unwrap();
    assert_eq!(pg::place(&t, "tool"), Some([-60., 80.]));
    assert_eq!(pg::place(&t, "preset"), Some([500., 80.]));
    app.run(Command::Undo);
    let t = user::source(&id).unwrap();
    assert_eq!(pg::place(&t, "tool"), None, "one undo step");
    assert_eq!(pg::place(&t, "preset"), None);
    app.execute(&format!("operandi.toolPreset.delete preset:{id}"));
}

#[test]
fn ng184a_cut_arms_on_the_preset_level_and_its_wires_refuse() {
    let mut app = box_app();
    app.execute("operandi.graph.openLevel level:preset:Flex");
    app.execute("operandi.graph.tool value:cut");
    assert!(app.schematic.preset.shell.cut_armed, "{}", app.status);
    assert!(!app.schematic.cut_armed, "the rig's stays put");
    let g = pg::build("Flex").unwrap();
    let table = user::source("Flex").unwrap();
    if let Some(e) = app.schematic.preset.shell.take_selection(CanvasEvent::Cut {
        wires: vec!["chain:0".into()],
    }) {
        app.preset_event(&g, &table, e);
    }
    assert!(!app.schematic.preset.shell.cut_armed, "back to selecting");
    assert_eq!(app.status, pg::READ_ONLY);
}
