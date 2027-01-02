//! The unified Schematic editor (One Schematic step 5A): independent
//! panels, entry-point routing, breadcrumbs, levels and the go-out key.
use crate::input_devices::keymap::{Panel, default_extra_keys};
use crate::nodes::schematic_editor::{LEVEL_UP, LEVEL_UP_KEY};
use crate::nodes::schematic_instances::{Domain, FIRST, Host};
use crate::tests::box_app;
use operandi_core::Command;
use operandi_core::shader_tree::{NewLayer, ShaderTreeEdit};

const GRAPH_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/node-graphs/noise_ramp.json"
);

fn add(app: &mut crate::Operandi, layer: NewLayer, selected: Option<u64>) -> u64 {
    app.editor
        .dispatch(Command::ShaderTree(ShaderTreeEdit::Add { layer, selected }))
        .unwrap();
    app.editor.scene.shader_tree.next_id - 1
}

fn name(app: &crate::Operandi, id: u64) -> String {
    app.editor.scene.shader_tree.get(id).unwrap().name.clone()
}

fn current_host(app: &crate::Operandi) -> Option<Host> {
    app.schematics
        .get(app.schematics.current())
        .and_then(|i| i.host)
}

fn current_domain(app: &crate::Operandi) -> Domain {
    app.schematics.get(app.schematics.current()).unwrap().domain
}

#[test]
fn node_view_opens_in_a_schematic_panel_at_the_material_level() {
    let mut app = box_app();
    let group = add(&mut app, NewLayer::Group, None);
    app.shading.selected = vec![group];
    app.execute("operandi.window.nodeView");
    assert_eq!(app.graph_window.group, Some(group), "{}", app.status);
    assert_eq!(app.schematics.current(), FIRST);
    assert_eq!(current_host(&app), Some(Host::Panel));
    assert_eq!(current_domain(&app), Domain::Material);
    let path = app.schematic_path();
    assert_eq!(path.text(), format!("Scene › {}", name(&app, group)));
    assert_eq!(
        path.here().unwrap().address.to_string(),
        format!("material:{group}")
    );
}

#[test]
fn panels_keep_their_own_levels() {
    let mut app = box_app();
    let one = add(&mut app, NewLayer::Group, None);
    let two = add(&mut app, NewLayer::Group, None);
    app.shading.selected = vec![one];
    app.execute("operandi.window.nodeView");
    app.execute("operandi.graph.newWindow");
    let window = app.schematics.current();
    assert_ne!(window, FIRST);
    assert_eq!(current_host(&app), Some(Host::Window(1)));
    // A new window copies the level and doesn't follow the selection.
    assert_eq!(app.graph_window.group, Some(one));
    assert!(!app.schematic_follows());
    app.execute(&format!("operandi.graph.openLevel level:material:{two}"));
    assert_eq!(app.graph_window.group, Some(two), "{}", app.status);
    app.schematic_checkout(FIRST);
    assert_eq!(
        app.graph_window.group,
        Some(one),
        "the first panel kept its level"
    );
    app.schematic_checkout(window);
    assert_eq!(app.graph_window.group, Some(two));
    let panels = app.schematic_panels_text();
    assert!(panels.contains("#1 docked panel"), "{panels}");
    assert!(
        panels.contains(&format!("[material:{two}/Workspace] follow off")),
        "{panels}"
    );
}

#[test]
fn an_entry_point_leaves_a_panel_that_does_not_follow_alone() {
    let mut app = box_app();
    let one = add(&mut app, NewLayer::Group, None);
    let two = add(&mut app, NewLayer::Group, None);
    app.shading.selected = vec![one];
    app.execute("operandi.window.nodeView");
    app.execute("operandi.graph.newWindow");
    let window = app.schematics.current();
    // Show as Nodes on another group goes to the panel that follows.
    app.execute(&format!("operandi.nodeMaterial.showGraph layer:{two}"));
    assert_eq!(app.schematics.current(), FIRST);
    assert_eq!(app.graph_window.group, Some(two));
    app.schematic_checkout(window);
    assert_eq!(app.graph_window.group, Some(one));
    // Turned off, the first panel keeps its level too: a new window opens.
    app.schematic_checkout(FIRST);
    app.execute("operandi.graph.followSelection on:false");
    app.execute(&format!("operandi.nodeMaterial.showGraph layer:{one}"));
    let third = app.schematics.current();
    assert!(third != FIRST && third != window);
    assert_eq!(current_host(&app), Some(Host::Window(2)));
    app.schematic_checkout(FIRST);
    assert_eq!(app.graph_window.group, Some(two));
}

#[test]
fn rig_commands_use_a_rig_panel_and_leave_the_material_panel_alone() {
    let mut app = box_app();
    let group = add(&mut app, NewLayer::Group, None);
    app.shading.selected = vec![group];
    app.execute("operandi.window.nodeView");
    app.schematic_route_rig();
    assert_ne!(app.schematics.current(), FIRST);
    assert_eq!(current_host(&app), Some(Host::Window(0)));
    assert_eq!(current_domain(&app), Domain::Rig);
    assert_eq!(app.schematic_path().text(), "Scene");
    app.schematic_checkout(FIRST);
    assert_eq!(app.graph_window.group, Some(group));
}

#[test]
fn breadcrumbs_and_the_go_out_command_walk_nested_groups() {
    let mut app = box_app();
    let outer = add(&mut app, NewLayer::Group, None);
    let inner = add(&mut app, NewLayer::Group, Some(outer));
    assert_eq!(
        app.editor.scene.shader_tree.get(inner).unwrap().parent,
        Some(outer)
    );
    app.shading.selected = vec![inner];
    app.execute("operandi.window.nodeView");
    // Not following, so the selection doesn't pull the panel back.
    app.execute("operandi.graph.followSelection on:false");
    let crumbs = |app: &crate::Operandi| app.schematic_path().text();
    let (o, i) = (name(&app, outer), name(&app, inner));
    assert_eq!(crumbs(&app), format!("Scene › {o} › {i}"));
    app.execute(LEVEL_UP);
    assert_eq!(app.graph_window.group, Some(outer), "{}", app.status);
    assert_eq!(crumbs(&app), format!("Scene › {o}"));
    app.execute(LEVEL_UP);
    assert_eq!(current_domain(&app), Domain::Rig);
    assert_eq!(crumbs(&app), "Scene");
    app.execute(LEVEL_UP);
    assert_eq!(app.status, "The Schematic is at the top level (Scene)");
    // A breadcrumb's command goes straight back in.
    app.execute(&format!("operandi.graph.openLevel level:material:{inner}"));
    assert_eq!(crumbs(&app), format!("Scene › {o} › {i}"));
}

#[test]
fn open_level_refuses_what_is_not_a_level() {
    let mut app = box_app();
    let group = add(&mut app, NewLayer::Group, None);
    let constant = add(&mut app, NewLayer::Constant, None);
    let refused = [
        (
            "level:material:9999".to_string(),
            "There is no level material:9999",
        ),
        (format!("level:material:{constant}"), "There is no level"),
        ("level:mtlx:9999".into(), "There is no level mtlx:9999"),
        ("level:Rig".into(), ""),
        (
            "level:rig page:Nowhere".into(),
            "The rig has no page named Nowhere",
        ),
        (
            format!("level:material:{group} page:Other"),
            "has one page, Workspace",
        ),
    ];
    for (args, says) in refused {
        app.status.clear();
        app.execute(&format!("operandi.graph.openLevel {args}"));
        assert!(!app.status.is_empty(), "{args}: no error");
        assert!(app.status.contains(says), "{args}: {}", app.status);
    }
    app.execute("operandi.graph.openLevel level:rig page:Workspace");
    assert_eq!(current_domain(&app), Domain::Rig, "{}", app.status);
}

#[test]
fn a_node_graph_is_a_read_only_level_below_its_layer() {
    let mut app = box_app();
    app.execute(&format!(
        "operandi.nodeMaterial.import filename:{GRAPH_FIXTURE}"
    ));
    let layer = *app.shading.selected.last().expect("the imported layer");
    let graph = app.editor.scene.shader_tree.node_graphs.graphs[0].id;
    let tree = &app.editor.scene.shader_tree;
    let label = format!("layer:{layer}");
    assert_eq!(
        crate::nodes::node_board_canvas::opens_level(tree, &label),
        Some(layer),
        "the layer's box has a go-in mark"
    );
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{graph}"));
    assert_eq!(app.graph_window.graph, Some(graph), "{}", app.status);
    assert_eq!(app.graph_window.layer, Some(layer));
    let path = app.schematic_path();
    assert_eq!(
        path.here().unwrap().address.to_string(),
        format!("mtlx:{graph}")
    );
    assert_eq!(path.here().unwrap().label, name(&app, layer));
}

#[test]
fn the_go_out_key_works_over_a_schematic_only() {
    let extras = default_extra_keys();
    let up = extras
        .iter()
        .find(|b| b.command == LEVEL_UP)
        .expect("the factory's go-out key");
    assert_eq!(up.chord, LEVEL_UP_KEY);
    assert_eq!(up.scope.panel, Panel::Schematic);
    let words = crate::settings::input_map_extra_keys::scope_words(&up.scope);
    assert!(words.starts_with("Over a Schematic"), "{words}");
    let rows = crate::input::default_bindings();
    assert!(crate::input_map_editor::warnings(&rows, &extras).is_empty());
}

#[test]
fn every_schematic_panel_command_is_ui_class() {
    use operandi_core::command_record::CommandClass;
    for name in [
        "operandi.graph.followSelection",
        LEVEL_UP,
        "operandi.graph.newWindow",
        "operandi.graph.openLevel",
        "operandi.graph.panels",
    ] {
        let entry = operandi_core::command_registry::find(name)
            .unwrap_or_else(|| panic!("{name} is in the table"));
        assert_eq!(entry.class(), Some(CommandClass::Ui), "{name}");
    }
}

#[test]
fn entry_points_run_between_two_frames_all_show_their_panels() {
    // Found by the live MCP check: a script ran Node View, turned Follow
    // selection off and ran Show Graph before a frame drew; only the last
    // entry point's panel was revealed and the Node View (now the docked
    // Schematic, #1953) never opened.
    use crate::layouts_tests::{data_root, frames, launch};
    use crate::panel_registry::PanelKind;
    let root = data_root();
    let ctx = eframe::egui::Context::default();
    let mut a = launch(&root, &ctx);
    frames(&mut a, &ctx, 2);
    a.execute(&format!(
        "operandi.nodeMaterial.import filename:{GRAPH_FIXTURE}"
    ));
    let layer = *a.shading.selected.last().expect("the imported layer");
    a.execute("operandi.window.nodeView");
    a.execute("operandi.graph.followSelection on:false");
    a.execute(&format!("operandi.nodeMaterial.showGraph layer:{layer}"));
    frames(&mut a, &ctx, 3);
    let panels = a.schematic_panels_text();
    assert!(a.registry_panel_open(PanelKind::Schematic), "{panels}");
    assert!(panels.contains("#1 docked panel: "), "{panels}");
    assert!(panels.contains(" window 1: "), "{panels}");
}

/// NG-215: over a docked Schematic, Ctrl+G is the canvas's own key. It
/// leaves the scene's items alone; over the view it still runs Parent to
/// Group Locator (N11).
#[test]
fn ctrl_g_over_a_schematic_leaves_the_scene_items_alone() {
    use eframe::egui::{Context, Event, Id, Key, Modifiers, Pos2, Rect, ViewportId, vec2};
    let mut a = box_app();
    let ctx = Context::default();
    let size = vec2(1600., 1000.);
    a.run(Command::Mode(operandi_core::Mode::Item));
    let first = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(first));
    a.reveal_registry_panel(crate::panel_registry::PanelKind::Schematic)
        .unwrap();
    for _ in 0..2 {
        crate::tests::draw(&mut a, &ctx, size, vec![]);
    }
    let id = Id::new("schematic-panel-key-rects").with(ViewportId::ROOT);
    let (_, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(id))
        .expect("the Schematic was drawn");
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    let press = |a: &mut crate::Operandi, at: Pos2| {
        let key = |pressed| Event::Key {
            key: Key::G,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: ctrl,
        };
        let moved = Event::PointerMoved(at);
        for events in [
            vec![moved.clone()],
            vec![moved, key(true)],
            vec![key(false)],
        ] {
            crate::tests::draw_held(a, &ctx, size, events, ctrl);
        }
    };
    let items = a.editor.scene.items.len();
    press(&mut a, rects[0].center());
    assert_eq!(a.editor.scene.items.len(), items, "{}", a.status);
    let view = a.viewport_rect.center();
    press(&mut a, view);
    assert_eq!(a.editor.scene.items.len(), items + 1, "{}", a.status);
}
