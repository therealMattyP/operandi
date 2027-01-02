//! A Node Material's graph on the shared Schematic level (#2548, NG-311):
//! what it draws from core's level, selecting, going into groups, the
//! addresses, and that nothing on it edits the scene yet.
use super::*;
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{BoxId, CanvasBox, CanvasModel, Side};
use crate::nodes::material_level::MaterialLevel;
use crate::nodes::schematic_banks::COLUMNS;
use crate::nodes::schematic_editor::LEVEL_UP;
use crate::tests::{box_app, pointer};
use eframe::egui::{Context, Event, Modifiers, Pos2, Rect, pos2, vec2};
use operandi_core::node_graph::MaterialXGraph;
use operandi_core::nodes::graph_model::PortRef;
use operandi_core::nodes::mtlx_graph::Step;

/// The worked examples' graph (docs/design/node-graph).
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/material-graph/painted-wood.mtlx"
);
const PANEL: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(1200., 700.),
};

/// An app showing the sample graph, imported; its id.
pub(in crate::rigging) fn app() -> (Operandi, u64) {
    let mut app = box_app();
    app.execute(&format!("operandi.materialx.import filename:\"{FILE}\""));
    let graphs = &app.editor.scene.shader_tree.node_graphs.graphs;
    let id = graphs.last().expect("imported").id;
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
    assert_eq!(app.graph_window.graph, Some(id), "{}", app.status);
    (app, id)
}

pub(in crate::rigging) fn model(app: &mut Operandi) -> CanvasModel {
    let level = app.material_level().unwrap();
    app.graph_window.level.model(&level)
}

pub(in crate::rigging) fn node<'a>(m: &'a CanvasModel, key: &str) -> &'a CanvasBox {
    let found = m.boxes.iter().find(|b| b.id.0 == key);
    found.unwrap_or_else(|| panic!("no {key}"))
}

fn names(b: &CanvasBox, side: Side) -> Vec<&str> {
    let on = b.ports.iter().filter(|p| p.side == side && !p.button);
    on.map(|p| p.name.as_str()).collect()
}

fn here(app: &Operandi) -> String {
    app.schematic_path().here().unwrap().address.to_string()
}

pub(in crate::rigging) fn frame(app: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(PANEL),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| app.material_level_body(ui));
    });
}

/// Where the canvas's page starts in the panel (the rig's inset).
const CORNER: Pos2 = pos2(20., 20.);

/// Where page point `p` is on screen, the graph drawn from `corner`.
pub(in crate::rigging) fn on_screen(app: &Operandi, p: Pos2) -> Pos2 {
    let w = &app.graph_window;
    CORNER + p.to_vec2() * w.zoom + w.pan
}

#[test]
fn a_node_lists_the_inputs_wired_or_set_and_their_parts() {
    let (mut app, _) = app();
    let m = model(&mut app);
    assert_eq!(
        names(node(&m, "free:Mix"), Side::Input),
        ["fg", "bg", "mix"]
    );
    // A surface has dozens of inputs: only the two in use show.
    assert_eq!(
        names(node(&m, "free:Surface"), Side::Input),
        ["base_color", "specular_roughness"]
    );
    // The green wire leaves from its own row, under the whole output.
    let noise = node(&m, "free:Noise");
    assert_eq!(names(noise, Side::Output), ["out", "out.g"]);
    let green = m.wires.iter().find(|w| w.from.port == "out.g").unwrap();
    assert_eq!(green.to.node.0, "free:Mix");
    // Every wire's ends are ports the boxes draw.
    for w in &m.wires {
        for end in [&w.from, &w.to] {
            let b = node(&m, &end.node.0);
            assert!(b.port(&end.port, end.side).is_some(), "{end:?}");
        }
    }
}

#[test]
fn ng311_a_groups_card_shows_the_groups_own_port_names() {
    let (mut app, _) = app();
    let m = model(&mut app);
    let wear = node(&m, "group:Wear");
    assert!(wear.opens);
    assert_eq!(names(wear, Side::Input), ["amount"]);
    assert_eq!(names(wear, Side::Output), ["rough"]);
}

#[test]
fn ng272_inside_a_group_its_ports_are_the_two_columns() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    let m = model(&mut app);
    let columns = node(&m, COLUMNS);
    assert_eq!(names(columns, Side::Output), ["in:amount"]);
    assert_eq!(names(columns, Side::Input), ["out:rough"]);
    let labels: Vec<_> = columns.ports.iter().map(|p| p.label.as_deref()).collect();
    assert_eq!(labels, [Some("amount"), Some("rough")]);
    assert!(m.boxes.iter().all(|b| !b.id.0.starts_with("level:")));
}

#[test]
fn nodes_without_a_place_dont_overlap() {
    let (mut app, _) = app();
    let text = without_places(&std::fs::read_to_string(FILE).unwrap());
    let stored = app.editor.scene.shader_tree.node_graphs.graphs.last_mut();
    stored.unwrap().materialx = Some(MaterialXGraph::new(
        "Painted_Wood",
        std::path::Path::new(""),
        text,
    ));
    app.graph_window.level = MaterialLevel::default();
    let m = model(&mut app);
    let nodes = m.boxes.iter().filter(|b| b.id.0 != COLUMNS);
    let rects: Vec<Rect> = nodes.map(CanvasBox::page_rect).collect();
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(!a.intersects(*b), "{a:?} on {b:?}");
        }
    }
    // Sources stay left of what they feed.
    for w in m.wires.iter().filter(|w| w.to.node.0 != COLUMNS) {
        let x = |id: &BoxId| node(&m, &id.0).rect[0];
        assert!(x(&w.from.node) < x(&w.to.node), "{}", w.id);
    }
}

/// `doc` with no `xpos` or `ypos`.
fn without_places(doc: &str) -> String {
    let mut out = doc.to_owned();
    for word in [" xpos=\"", " ypos=\""] {
        while let Some(i) = out.find(word) {
            let end = i + word.len() + out[i + word.len()..].find('"').unwrap() + 1;
            out.replace_range(i..end, "");
        }
    }
    out
}

#[test]
fn ng311a_the_trail_goes_into_a_group_and_back_out() {
    let (mut app, graph) = app();
    app.material_event(CanvasEvent::OpenLevel(BoxId::new("group:Wear")));
    assert_eq!(
        app.graph_window.inside,
        [(Step::NodeGraph(0), "Wear".to_string())]
    );
    assert!(app.schematic_path().text().ends_with(" › Wear"));
    assert_eq!(here(&app), format!("mtlxgroup:{graph}-n0"));
    app.execute(LEVEL_UP);
    assert_eq!(here(&app), format!("mtlx:{graph}"), "{}", app.status);
    app.execute(&format!(
        "operandi.graph.openLevel level:mtlxgroup:{graph}-n0"
    ));
    assert_eq!(app.graph_window.inside.len(), 1, "{}", app.status);
    // A node that isn't a group opens nothing.
    app.material_go_in("free:Half");
    assert_eq!(app.graph_window.inside.len(), 1);
}

#[test]
fn ng311a_a_group_address_that_names_nothing_is_refused() {
    let (mut app, graph) = app();
    for bad in [
        format!("mtlxgroup:{graph}-n4"),
        format!("mtlxgroup:{graph}-q0"),
        format!("mtlxgroup:{graph}"),
        "mtlxgroup:999-n0".to_string(),
    ] {
        app.status.clear();
        app.execute(&format!("operandi.graph.openLevel level:{bad}"));
        assert_eq!(app.status, format!("There is no level {bad}"));
        assert!(app.graph_window.inside.is_empty());
    }
}

#[test]
fn a_group_that_goes_away_takes_the_panel_to_the_graphs_top() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    app.graph_window.inside[0] = (Step::NodeGraph(7), "Gone".into());
    let level = app.material_level().unwrap();
    assert_eq!(level.name, "Painted_Wood");
    assert!(app.graph_window.inside.is_empty());
}

#[test]
fn ng311a_a_blender_style_graph_shows_and_opens_its_group() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/node-graphs/tinted_noise_group.json"
    );
    let mut app = box_app();
    app.execute(&format!("operandi.nodeMaterial.import filename:{file}"));
    let graphs = &app.editor.scene.shader_tree.node_graphs.graphs;
    let id = graphs.last().expect("imported").id;
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
    let m = model(&mut app);
    let card = m.boxes.iter().find(|b| b.opens).expect("a group card");
    app.material_go_in(&card.id.0);
    assert_eq!(
        app.graph_window.inside,
        [(Step::Group(0), "Tint".to_string())],
        "{}",
        app.status
    );
    assert!(!model(&mut app).boxes.is_empty());
}

#[test]
fn ng160_clicks_select_and_shift_click_adds() {
    let (mut app, graph) = app();
    let click = |app: &mut Operandi, key: &str, mods| {
        app.graph_window.level.shell.mods = mods;
        app.material_event(CanvasEvent::Clicked(Hits {
            node: Some(BoxId::new(key)),
            ..Hits::default()
        }));
    };
    click(&mut app, "free:Mix", Modifiers::NONE);
    click(&mut app, "free:Noise", Modifiers::SHIFT);
    let answer = app.node_selection_answer();
    assert_eq!(
        answer["nodes"],
        serde_json::json!(["free:Mix", "free:Noise"])
    );
    assert_eq!(answer["level"], format!("mtlx:{graph}"));
    // Going into a group starts a selection of its own, which scripts read.
    app.material_go_in("group:Wear");
    app.material_level().unwrap();
    click(&mut app, "free:Half", Modifiers::NONE);
    let answer = app.node_selection_answer();
    assert_eq!(answer["nodes"], serde_json::json!(["free:Half"]));
}

#[test]
fn the_mouse_fits_selects_moves_and_goes_in() {
    let (mut app, _) = app();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.graph_window.zoom > 0., "fitted");
    let m = model(&mut app);
    let at = |app: &Operandi, key: &str| {
        let r = node(&m, key).page_rect();
        on_screen(app, r.min + vec2(40., 12.))
    };
    let press = |app: &mut Operandi, p: Pos2, to: Pos2| {
        frame(app, &ctx, vec![Event::PointerMoved(p)]);
        frame(app, &ctx, vec![pointer(p, true, Modifiers::NONE)]);
        frame(app, &ctx, vec![Event::PointerMoved(to)]);
        frame(app, &ctx, vec![pointer(to, false, Modifiers::NONE)]);
    };
    let mix = at(&app, "free:Mix");
    press(&mut app, mix, mix);
    let selected = |app: &Operandi| app.graph_window.level.shell.selected.clone();
    assert_eq!(selected(&app), ["free:Mix".to_string()].into());
    // A drag moves the node, not the view, in one undo step.
    let (pan, zoom) = (app.graph_window.pan, app.graph_window.zoom);
    let before = node(&m, "free:Mix").page_rect().min;
    press(&mut app, mix, mix + vec2(0., 90.));
    let after = node(&model(&mut app), "free:Mix").page_rect().min;
    assert!(
        (after - before - vec2(0., 90.) / zoom).length() < 1.,
        "{after:?} from {before:?}"
    );
    assert_eq!(app.graph_window.pan, pan);
    app.execute("app.undo");
    assert_eq!(node(&model(&mut app), "free:Mix").page_rect().min, before);
    // A double-click on a group's go-in mark opens it (NG-153).
    let wear = node(&m, "group:Wear").page_rect();
    let mark = on_screen(&app, pos2(wear.right() - 12., wear.top() + 12.));
    for pressed in [true, false, true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(mark),
                pointer(mark, pressed, Modifiers::NONE),
            ],
        );
    }
    assert_eq!(app.graph_window.inside.len(), 1, "{}", app.status);
    frame(&mut app, &ctx, vec![]);
    assert!(app.graph_window.zoom > 0., "the group's inside is fitted");
}

#[test]
fn ng82_the_view_and_a_fit_go_through_the_window() {
    let (mut app, _) = app();
    let w = &mut app.graph_window;
    (w.pan, w.zoom) = (vec2(30., -12.), 0.5);
    w.level_view_in();
    assert!(w.level.shell.view.fitted);
    assert_eq!(
        (w.level.shell.view.pan, w.level.shell.view.zoom),
        (w.pan, 0.5)
    );
    // Fit All asks for a fit on the next frame.
    w.level.shell.fit(false);
    w.level_view_out();
    assert_eq!(w.zoom, 0.);
}

#[test]
fn a_large_graph_is_laid_out_once_not_every_frame() {
    let (mut app, _) = app();
    let level = app.material_level().unwrap();
    app.graph_window.level.model(&level);
    let kept = |app: &Operandi| {
        let drawn = app.graph_window.level.drawn.as_ref();
        drawn.unwrap().model.boxes.as_ptr()
    };
    let first = kept(&app);
    // A selection is drawn without laying the graph out again.
    app.graph_window.level.shell.selected = ["free:Mix".to_string()].into();
    assert!(node(&model(&mut app), "free:Mix").selected);
    assert_eq!(kept(&app), first);
}

#[test]
fn a_graph_is_the_same_after_save_and_reopen() {
    const BRICK: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/materialx-examples/StandardSurface/standard_surface_brick_procedural.mtlx"
    );
    let shown = |app: &mut Operandi| {
        let graphs = &app.editor.scene.shader_tree.node_graphs.graphs;
        let id = graphs.last().expect("a graph").id;
        app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
        let mut all = vec![];
        for inside in [false, true] {
            if inside {
                app.material_go_in("group:NG_BrickPattern");
            }
            let m = model(app);
            let boxes = m.boxes.iter().map(|b| {
                let ports: Vec<_> = b.ports.iter().map(|p| (&p.name, &p.label)).collect();
                format!("{} {:?} {ports:?}", b.id.0, b.page_rect())
            });
            all.push(boxes.collect::<Vec<_>>());
            all.push(vec![format!("{} wires", m.wires.len())]);
        }
        all
    };
    let mut app = box_app();
    app.execute(&format!("operandi.materialx.import filename:\"{BRICK}\""));
    let before = shown(&mut app);
    let dir = std::env::temp_dir().join(format!("material-level-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("brick.opscene");
    assert!(app.save(file.clone()), "{}", app.status);
    let mut again = Operandi::empty();
    again.open(file);
    let after = shown(&mut again);
    std::fs::remove_dir_all(&dir).unwrap();
    for (a, b) in before.iter().flatten().zip(after.iter().flatten()) {
        assert_eq!(a, b);
    }
    assert_eq!(before, after);
}

#[test]
fn another_scene_with_the_same_ids_shows_its_own_graph() {
    let (mut app, id) = app();
    let level = app.material_level().unwrap();
    assert!(
        level
            .graph
            .nodes
            .iter()
            .any(|n| n.key.to_string() == "free:Mix")
    );
    // Ids and the edit count restart with each scene, so another scene can
    // have a graph with this id at this very count.
    let graphs = &mut app.editor.scene.shader_tree.node_graphs.graphs;
    let graph = graphs.iter_mut().find(|g| g.id == id).unwrap();
    let own = graph.materialx.as_ref().unwrap();
    let text = own.text.replace("\"Mix\"", "\"Other\"");
    let other = MaterialXGraph::new(&own.material, own.folder.as_ref(), text);
    graph.materialx = Some(other);
    let level = app.material_level().unwrap();
    assert!(
        level
            .graph
            .nodes
            .iter()
            .any(|n| n.key.to_string() == "free:Other")
    );
}

/// Where every node of the level shown is drawn.
fn drawn_at(app: &mut Operandi) -> Vec<(String, Pos2)> {
    let m = model(app);
    let nodes = m.boxes.iter().filter(|b| b.movable);
    nodes.map(|b| (b.id.0.clone(), b.page_rect().min)).collect()
}

fn close(a: &[(String, Pos2)], b: &[(String, Pos2)]) {
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        assert!(a.0 == b.0 && a.1.distance(b.1) < 0.1, "{a:?}, {b:?}");
    }
}

/// Sylvain, 2026-12-28: a graph someone arranged is saved as they left it,
/// at its top and inside its groups.
#[test]
fn ng311d_moved_nodes_stay_after_save_and_reopen() {
    let (mut app, graph) = app();
    let mut kept = vec![];
    for (level, key) in [
        (format!("mtlx:{graph}"), "free:Mix"),
        (format!("mtlxgroup:{graph}-n0"), "free:Half"),
    ] {
        app.execute(&format!("operandi.graph.openLevel level:{level}"));
        let mut want = drawn_at(&mut app);
        let (i, from) = (want.iter().enumerate())
            .find_map(|(i, n)| (n.0 == key).then_some((i, n.1)))
            .unwrap();
        let to = from + vec2(-33., 700.);
        want[i].1 = to;
        app.material_event(CanvasEvent::MoveEnded {
            id: BoxId::new(key),
            from: from.into(),
            to: to.into(),
            end: MoveEnd::Finished,
        });
        let got = drawn_at(&mut app);
        assert!(got[i].1.distance(to) < 0.1, "{:?} {}", got[i], app.status);
        if key == "free:Mix" {
            close(&got, &want);
        }
        kept.push((level, got));
    }
    let dir = std::env::temp_dir().join(format!("material-move-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("moved.opscene");
    assert!(app.save(file.clone()), "{}", app.status);
    let mut again = Operandi::empty();
    again.open(file);
    std::fs::remove_dir_all(&dir).unwrap();
    for (level, want) in kept {
        again.execute(&format!("operandi.graph.openLevel level:{level}"));
        close(&drawn_at(&mut again), &want);
    }
}

#[test]
fn ng311d_a_cancelled_move_changes_nothing_and_a_selection_is_one_step() {
    let (mut app, _) = app();
    let before = drawn_at(&mut app);
    let at = |key: &str| before.iter().find(|n| n.0 == key).unwrap().1;
    let by = vec2(0., 800.);
    let drag = |app: &mut Operandi, end| {
        let (mix, noise) = (at("free:Mix"), at("free:Noise"));
        app.material_event(CanvasEvent::MovedWith {
            boxes: vec![(BoxId::new("free:Noise"), noise.into(), (noise + by).into())],
            end,
        });
        app.material_event(CanvasEvent::MoveEnded {
            id: BoxId::new("free:Mix"),
            from: mix.into(),
            to: (mix + by).into(),
            end,
        });
    };
    let revision = app.editor.revision;
    drag(
        &mut app,
        MoveEnd::Cancelled(crate::node_canvas::events::CancelReason::Escape),
    );
    assert_eq!(app.editor.revision, revision);
    drag(&mut app, MoveEnd::Finished);
    let after = drawn_at(&mut app);
    for (a, b) in before.iter().zip(&after) {
        let moved = ["free:Mix", "free:Noise"].contains(&a.0.as_str());
        let want = if moved { a.1 + by } else { a.1 };
        assert!(b.1.distance(want) < 0.1, "{a:?} {b:?}");
    }
    app.execute("app.undo");
    assert_eq!(drawn_at(&mut app), before);
}

#[test]
fn ng272_the_columns_dont_move() {
    let (mut app, _) = app();
    for group in [None, Some("group:Wear")] {
        if let Some(key) = group {
            app.material_go_in(key);
        }
        for b in &model(&mut app).boxes {
            assert_eq!(b.movable, b.id.0 != COLUMNS, "{:?}", b.id);
        }
    }
}

/// Sylvain, 2026-12-28: once arranged by hand, nodes move only when a new
/// input makes one wider; opening a colour or a drop on a node doesn't.
#[test]
fn ng311d_only_a_node_made_wider_by_an_input_moves_the_others() {
    let (mut app, _) = app();
    let at = |app: &mut Operandi, key: &str| {
        let all = drawn_at(app);
        all.into_iter().find(|n| n.0 == key).unwrap().1
    };
    let drop = |app: &mut Operandi, key: &str, from: Pos2, to: Pos2| {
        app.material_event(CanvasEvent::MoveEnded {
            id: BoxId::new(key),
            from: from.into(),
            to: to.into(),
            end: MoveEnd::Finished,
        });
    };
    // Dropped half over Surface, another node stays there.
    let surface = at(&mut app, "free:Surface");
    let spare = at(&mut app, "free:Spare");
    let over = surface + vec2(120., 10.);
    drop(&mut app, "free:Spare", spare, over);
    assert!(at(&mut app, "free:Spare").distance(over) < 0.1);
    let beside = surface + vec2(node(&model(&mut app), "free:Surface").rect[2] + 10., 0.);
    drop(&mut app, "free:Spare", over, beside);
    let before = drawn_at(&mut app);
    // Opening Mix's colour makes it taller only.
    let level = app.material_level().unwrap();
    let mut nodes = level.graph.nodes.iter();
    let mix = nodes.find(|n| n.key.to_string() == "free:Mix").unwrap();
    let bg = PortRef::new(mix.key.clone(), "bg");
    app.graph_window.level.split(vec![bg], true);
    assert_eq!(drawn_at(&mut app), before);
    // A long name with a value makes Surface wider.
    let graph = app.graph_window.graph.unwrap();
    app.execute(&format!(
        "operandi.graph.set level:mtlx:{graph} port:free:Surface.specular_roughness_anisotropy value:0.4"
    ));
    let wide = node(&model(&mut app), "free:Surface").page_rect();
    let after = at(&mut app, "free:Spare");
    assert!(
        (after.x - wide.right() - 10.).abs() < 0.2,
        "{after:?} {wide:?} {}",
        app.status
    );
    assert!(after.x > beside.x + 1.);
    app.execute("app.undo");
    assert_eq!(drawn_at(&mut app), before);
}
