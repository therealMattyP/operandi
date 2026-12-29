//! Node graph 4.1 part B (#1403): a mesh item's Mesh Stack on the
//! Schematic panel (`stack_canvas.rs`).
use super::stack_add::AddTo;
use crate::node_canvas::events::{CancelReason, CanvasEvent, MoveEnd, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{BoxId, PortRef, Side};
use crate::nodes::schematic_editor::LEVEL_UP;
use crate::nodes::schematic_instances::Domain;
use crate::tests::box_app;
use operandi_core::Command;
use operandi_core::stack_level;

const CUBE: &str = "prim.cube.item";

/// The app with a mesh whose stack has `n` steps; the item and its steps.
fn stacked(n: usize) -> (crate::Operandi, u64, Vec<u64>) {
    let mut app = box_app();
    app.editor.scene.new_mesh().unwrap();
    let id = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.selection.item = Some(id);
    for _ in 0..n {
        app.editor
            .dispatch(Command::MeshOpCreate(CUBE.into()))
            .unwrap();
    }
    let ops = ops(&app, id);
    (app, id, ops)
}

fn ops(app: &crate::Operandi, id: u64) -> Vec<u64> {
    app.editor
        .scene
        .item(id)
        .and_then(|i| i.mesh_stack.as_ref())
        .map_or_else(Vec::new, |s| s.ops.iter().map(|o| o.id).collect())
}

fn domain(app: &crate::Operandi) -> Domain {
    app.schematics.get(app.schematics.current()).unwrap().domain
}

/// Runs one canvas event the way the level's body does.
fn event(app: &mut crate::Operandi, id: u64, e: CanvasEvent) {
    let g = stack_level::build(&app.editor, id).unwrap();
    let mut lines = Vec::new();
    app.stack_level_event(&g, &stack_level::address(id), id, e, &mut lines);
    app.stack_run(lines);
}

fn port(node: &str, side: Side) -> PortRef {
    PortRef::new(node, stack_level::MESH, side)
}

#[test]
fn ng153_a_mesh_stack_opens_as_a_level_and_the_go_out_key_leaves_it() {
    let (mut app, id, _) = stacked(2);
    let name = app.editor.scene.item(id).unwrap().name.clone();
    app.execute(&format!("operandi.graph.openLevel level:stack:{id}"));
    assert_eq!(domain(&app), Domain::Stack, "{}", app.status);
    assert_eq!(app.schematic.stack.item, Some(id));
    assert_eq!(app.schematic_path().text(), format!("Scene › {name} Stack"));
    app.execute(LEVEL_UP);
    assert_eq!(domain(&app), Domain::Rig);
    // A mesh without a stack has no level.
    app.editor.scene.new_mesh().unwrap();
    let plain = app.editor.scene.items.last().unwrap().id;
    app.execute(&format!("operandi.graph.openLevel level:stack:{plain}"));
    assert_eq!(app.status, format!("There is no level stack:{plain}"));
    assert_eq!(domain(&app), Domain::Rig);
}

#[test]
fn ng280_the_canvas_draws_the_chain_with_the_eye_and_locks() {
    let (mut app, id, ops) = stacked(2);
    app.execute(&format!(
        "deformer.enable deformer:op:{id}:{} enable:false",
        ops[0]
    ));
    let g = stack_level::build(&app.editor, id).unwrap();
    let ctx = eframe::egui::Context::default();
    let mut model = None;
    let _ = ctx.run(Default::default(), |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            model = Some(super::stack_canvas::stack_model(
                ui,
                &g,
                &Default::default(),
                None,
                None,
                &[],
            ));
        });
    });
    let model = model.unwrap();
    let ids: Vec<&str> = model.boxes.iter().map(|b| b.id.0.as_str()).collect();
    let (a, b) = (format!("op:{}", ops[0]), format!("op:{}", ops[1]));
    assert_eq!(ids, ["base", a.as_str(), b.as_str(), "result"]);
    assert_eq!(model.wires.len(), 3);
    assert!(model.boxes[0].look.locked, "Base Mesh is locked");
    assert!(
        model.boxes[1].title.ends_with("(off)"),
        "{}",
        model.boxes[1].title
    );
    assert!(
        model.boxes.windows(2).all(|w| w[0].rect[0] < w[1].rect[0]),
        "left to right in stack order"
    );
    // NG-459: every box moves freely.
    assert!(model.boxes.iter().all(|b| b.movable));
}

#[test]
fn ng280_a_wire_dropped_on_the_chain_moves_the_step_in_one_undo_step() {
    let (mut app, id, ops) = stacked(3);
    let undo = app.editor.history.undo.len();
    let (a, c) = (format!("op:{}", ops[0]), format!("op:{}", ops[2]));
    event(
        &mut app,
        id,
        CanvasEvent::WireDropped {
            from: port(&c, Side::Output),
            lifted: None,
            drop: WireDrop::Compatible {
                to: port(&a, Side::Input),
            },
        },
    );
    assert_eq!(
        ops_now(&app, id),
        [ops[2], ops[0], ops[1]],
        "{}",
        app.status
    );
    assert_eq!(app.editor.history.undo.len(), undo + 1);
    // Drawn from the input end, the wire runs the same way.
    event(
        &mut app,
        id,
        CanvasEvent::WireDropped {
            from: port(&c, Side::Input),
            lifted: None,
            drop: WireDrop::Compatible {
                to: port("base", Side::Output),
            },
        },
    );
    assert_eq!(ops_now(&app, id), [ops[2], ops[0], ops[1]]);
}

fn ops_now(app: &crate::Operandi, id: u64) -> Vec<u64> {
    ops(app, id)
}

#[test]
fn ng287_clicking_a_step_selects_its_row_and_delete_deletes_it() {
    let (mut app, id, ops) = stacked(2);
    let key = format!("op:{}", ops[0]);
    event(
        &mut app,
        id,
        CanvasEvent::Clicked(Hits {
            node: Some(BoxId::new(&key)),
            ..Hits::default()
        }),
    );
    let row = app.editor.meshop_row.expect("a row");
    assert_eq!((row.item, row.op), (id, Some(ops[0])));
    event(&mut app, id, CanvasEvent::DeleteKey { backspace: false });
    assert_eq!(ops_now(&app, id), [ops[1]], "{}", app.status);
    // Base Mesh's row.
    event(
        &mut app,
        id,
        CanvasEvent::Clicked(Hits {
            node: Some(BoxId::new("base")),
            ..Hits::default()
        }),
    );
    assert_eq!(app.editor.meshop_row.map(|r| r.op), Some(None));
}

#[test]
fn the_mesh_stack_panels_graph_button_shows_the_level() {
    let (mut app, id, _) = stacked(1);
    app.stack_open_graph(id);
    assert_eq!(domain(&app), Domain::Stack, "{}", app.status);
    assert_eq!(app.schematic.stack.item, Some(id));
}

/// The base mesh's polygon count.
fn base_polys(app: &crate::Operandi, id: u64) -> usize {
    app.editor.scene.item(id).unwrap().mesh.faces.len()
}

#[test]
fn ng288_right_click_opens_the_menu_on_the_node_under_the_pointer() {
    let (mut app, id, ops) = stacked(1);
    let key = format!("op:{}", ops[0]);
    let screen = eframe::egui::pos2(40., 50.);
    event(
        &mut app,
        id,
        CanvasEvent::ContextMenu {
            hits: Hits {
                node: Some(BoxId::new(&key)),
                ..Hits::default()
            },
            page: eframe::egui::Pos2::ZERO,
            screen,
        },
    );
    assert_eq!(app.schematic.stack.menu, Some((Some(key), screen)));
}

#[test]
fn ng288_freeze_bakes_the_step_and_those_below_and_keeps_later_steps_live() {
    let (mut app, id, ops) = stacked(3);
    let before = base_polys(&app, id);
    let mark = app.editor.history_mark();
    app.stack_run(vec![super::stack_menu::freeze_line(
        id,
        &format!("op:{}", ops[1]),
    )]);
    assert_eq!(ops_now(&app, id), [ops[2]], "{}", app.status);
    assert!(
        base_polys(&app, id) > before,
        "the two cubes are in the Base Mesh"
    );
    assert_eq!(app.editor.steps_since(mark), 1, "one undo step");
    app.editor.dispatch(Command::Undo).unwrap();
    assert_eq!(ops_now(&app, id), ops);
    assert_eq!(base_polys(&app, id), before);
}

#[test]
fn ng288_freezing_the_top_step_flattens_the_whole_stack() {
    let (mut app, id, ops) = stacked(2);
    app.execute(&format!("operandi.graph.openLevel level:stack:{id}"));
    assert_eq!(domain(&app), Domain::Stack, "{}", app.status);
    app.stack_run(vec![super::stack_menu::freeze_line(
        id,
        &format!("op:{}", ops[1]),
    )]);
    assert!(ops_now(&app, id).is_empty(), "{}", app.status);
    // Nothing left to show: back out to the rig page.
    assert_eq!(domain(&app), Domain::Rig);
}

#[test]
fn ng288a_the_menus_stash_line_stores_the_mesh_and_titles_the_step() {
    let (mut app, id, _) = stacked(1);
    app.editor
        .dispatch(Command::MeshOpCreate(
            operandi_core::meshop_stash::STASH_ID.into(),
        ))
        .unwrap();
    let stash = *ops(&app, id).last().unwrap();
    let key = format!("op:{stash}");
    app.stack_run(vec![super::stack_menu::stash_line(id, &key, false)]);
    let g = stack_level::build(&app.editor, id).unwrap();
    assert_eq!(g.node(&key).unwrap().notes, ["stashed"], "{}", app.status);
    app.stack_run(vec![super::stack_menu::stash_line(id, &key, true)]);
    let g = stack_level::build(&app.editor, id).unwrap();
    assert!(g.node(&key).unwrap().notes.is_empty());
}

/// Box `key` let go with its top-left corner at page `(x, y)`.
fn let_go(app: &mut crate::Operandi, id: u64, key: &str, x: f32, y: f32, end: MoveEnd) {
    event(
        app,
        id,
        CanvasEvent::MoveEnded {
            id: BoxId::new(key),
            from: [0., 0.],
            to: [x, y],
            end,
        },
    );
}

fn layout(app: &crate::Operandi, id: u64) -> std::collections::BTreeMap<String, [f32; 2]> {
    let item = app.editor.scene.item(id).unwrap();
    item.mesh_stack.as_ref().unwrap().layout.clone()
}

#[test]
fn ng459_a_box_let_go_stays_there_and_the_order_doesnt_change() {
    let (mut app, id, ops) = stacked(3);
    let undo = app.editor.history.undo.len();
    let key = format!("op:{}", ops[2]);
    let_go(&mut app, id, &key, 10., 300., MoveEnd::Finished);
    assert_eq!(layout(&app, id)[&key], [10., 300.], "{}", app.status);
    assert_eq!(
        ops_now(&app, id),
        ops,
        "where it sits isn't the order (NG-460)"
    );
    assert_eq!(app.editor.history.undo.len(), undo + 1, "one undo step");
    // The Base Mesh moves too, and a cancelled drag changes nothing.
    let_go(&mut app, id, "base", -50., 0., MoveEnd::Finished);
    assert_eq!(layout(&app, id)["base"], [-50., 0.]);
    let undo = app.editor.history.undo.len();
    let_go(
        &mut app,
        id,
        &key,
        0.,
        0.,
        MoveEnd::Cancelled(crate::node_canvas::events::CancelReason::Escape),
    );
    assert_eq!(app.editor.history.undo.len(), undo);
    assert!(app.schematic.stack.drag.is_none());
}

#[test]
fn ng461_a_step_let_go_on_a_chain_wire_goes_into_the_chain_there() {
    let (mut app, id, ops) = stacked(3);
    let key = format!("op:{}", ops[2]);
    let g = stack_level::build(&app.editor, id).unwrap();
    let w = g.wires.iter().find(|w| w.from == "base").unwrap();
    app.schematic.stack.drop_wire = Some(super::stack_add::wire_id(w));
    let undo = app.editor.history.undo.len();
    let_go(&mut app, id, &key, 100., 0., MoveEnd::Finished);
    assert_eq!(
        ops_now(&app, id),
        [ops[2], ops[0], ops[1]],
        "{}",
        app.status
    );
    assert_eq!(app.editor.history.undo.len(), undo + 1, "one undo step");
    assert!(app.schematic.stack.drop_wire.is_none());
}

#[test]
fn ng457_right_click_on_empty_canvas_adds_unplugged_at_the_click() {
    let (mut app, id, _) = stacked(1);
    event(
        &mut app,
        id,
        CanvasEvent::ContextMenu {
            hits: Hits::default(),
            page: eframe::egui::pos2(300., 140.),
            screen: eframe::egui::pos2(5., 5.),
        },
    );
    let to = app.schematic.stack.add_to.clone().unwrap();
    assert_eq!(to, AddTo::At(eframe::egui::pos2(300., 140.)));
    assert!(
        app.schematic.stack.menu.is_none(),
        "the browser, not a menu"
    );
    let g = stack_level::build(&app.editor, id).unwrap();
    let line = super::stack_add::add_line(&g, &[], &stack_level::address(id), CUBE, &to).unwrap();
    app.stack_run(vec![line]);
    let s = app
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .clone()
        .unwrap();
    let new = s.ops.last().unwrap();
    assert!(new.unplugged, "{}", app.status);
    assert_eq!(s.layout[&format!("op:{}", new.id)], [300., 140.]);
}

#[test]
fn ng458_a_wire_right_clicked_or_selected_adds_into_it_with_room() {
    let (mut app, id, ops) = stacked(2);
    let g = stack_level::build(&app.editor, id).unwrap();
    let w = g
        .wires
        .iter()
        .find(|w| w.from == format!("op:{}", ops[0]))
        .unwrap();
    let wid = super::stack_add::wire_id(w);
    // A click on the wire selects it; Tab then adds into it (NG-456).
    event(
        &mut app,
        id,
        CanvasEvent::Clicked(Hits {
            wire: Some(wid.clone()),
            ..Hits::default()
        }),
    );
    assert_eq!(
        app.schematic.stack.selected_wire().map(String::as_str),
        Some(wid.as_str())
    );
    assert_eq!(app.schematic.stack.tab_target(&g), AddTo::Into(wid.clone()));
    event(
        &mut app,
        id,
        CanvasEvent::ContextMenu {
            hits: Hits {
                wire: Some(wid.clone()),
                ..Hits::default()
            },
            page: eframe::egui::Pos2::ZERO,
            screen: eframe::egui::Pos2::ZERO,
        },
    );
    let to = app.schematic.stack.add_to.clone().unwrap();
    assert_eq!(to, AddTo::Into(wid));
    // Steps sit 210 apart: no room, so the top step and Result move on.
    let at = super::stack_canvas::places(&g);
    let line = super::stack_add::add_line(&g, &at, &stack_level::address(id), CUBE, &to).unwrap();
    app.stack_run(vec![line]);
    let now = ops_now(&app, id);
    assert_eq!(
        (now.len(), now[0], now[2]),
        (3, ops[0], ops[1]),
        "{}",
        app.status
    );
    let l = layout(&app, id);
    assert_eq!(l[&format!("op:{}", now[1])], [420., 0.]);
    assert_eq!(l[&format!("op:{}", ops[1])], [630., 0.]);
    assert_eq!(l["result"], [840., 0.]);
}

#[test]
fn ng462_delete_on_a_selected_chain_wire_unplugs_its_step() {
    let (mut app, id, ops) = stacked(2);
    let g = stack_level::build(&app.editor, id).unwrap();
    let w = g
        .wires
        .iter()
        .find(|w| w.to == format!("op:{}", ops[1]))
        .unwrap();
    app.schematic.stack.shell.selected_wires = [super::stack_add::wire_id(w)].into();
    event(&mut app, id, CanvasEvent::DeleteKey { backspace: false });
    let s = app
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .clone()
        .unwrap();
    assert!(
        s.ops.iter().find(|o| o.id == ops[1]).unwrap().unplugged,
        "{}",
        app.status
    );
    let g = stack_level::build(&app.editor, id).unwrap();
    let model_title = g.node(&format!("op:{}", ops[1])).unwrap();
    assert!(model_title.unplugged);
}

#[test]
fn ng280_a_dragged_step_follows_the_pointer_until_let_go() {
    let (mut app, id, ops) = stacked(2);
    let key = format!("op:{}", ops[0]);
    event(
        &mut app,
        id,
        CanvasEvent::BoxMoved {
            id: BoxId::new(&key),
            to: [55., 7.],
        },
    );
    let g = stack_level::build(&app.editor, id).unwrap();
    let ctx = eframe::egui::Context::default();
    let mut model = None;
    let _ = ctx.run(Default::default(), |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            model = Some(super::stack_canvas::stack_model(
                ui,
                &g,
                &Default::default(),
                None,
                app.schematic.stack.drag.as_ref(),
                &[],
            ));
        });
    });
    let model = model.unwrap();
    let b = model.boxes.iter().find(|b| b.id.0 == key).unwrap();
    assert_eq!((b.rect[0], b.rect[1]), (55., 7.));
    assert!(b.movable, "steps move");
    let base = model.boxes.iter().find(|b| b.id.0 == "base").unwrap();
    assert!(base.movable, "the Base Mesh moves too (NG-459)");
    // Its place is on its corner badge, not in its title (mockup `.ord`).
    assert_eq!(
        b.look.badge,
        Some(crate::node_canvas::model::Badge::Number(1))
    );
    assert!(!b.title.starts_with("1 · "), "{}", b.title);
}

#[test]
fn ng173_a_chain_wire_let_go_on_empty_space_opens_add_where_it_came_from() {
    let (mut app, id, ops) = stacked(2);
    let (a, b) = (format!("op:{}", ops[0]), format!("op:{}", ops[1]));
    let drop = |app: &mut crate::Operandi, from: PortRef| {
        app.schematic.stack.add_to = None;
        event(
            app,
            id,
            CanvasEvent::WireDropped {
                from,
                lifted: None,
                drop: WireDrop::Empty,
            },
        );
        match app.schematic.stack.add_to.clone() {
            Some(AddTo::After(a)) => Some(a),
            _ => None,
        }
    };
    // From a step's output: right after it.
    assert_eq!(
        drop(&mut app, port(&a, Side::Output)),
        Some(Some(a.clone()))
    );
    // From a step's input: right before it, after what feeds it.
    assert_eq!(drop(&mut app, port(&b, Side::Input)), Some(Some(a.clone())));
    assert_eq!(
        drop(&mut app, port("base", Side::Output)),
        Some(Some("base".into()))
    );
    // From Result: the top of the stack.
    assert_eq!(drop(&mut app, port("result", Side::Input)), Some(None));
    // A selection wire doesn't add a step.
    let sel = PortRef::new(&b, stack_level::SELECTION, Side::Input);
    assert_eq!(drop(&mut app, sel), None);
    assert_eq!(
        ops_now(&app, id),
        ops,
        "nothing added until a kind is picked"
    );
}

#[test]
fn ng170_the_picked_kind_adds_the_step_and_selects_its_row() {
    let (mut app, id, ops) = stacked(2);
    app.execute(&format!(
        "operandi.graph.add level:stack:{id} kind:poly.bevel.item after:op:{}",
        ops[0]
    ));
    let now = ops_now(&app, id);
    assert_eq!(now.len(), 3, "{}", app.status);
    assert_eq!((now[0], now[2]), (ops[0], ops[1]));
    let row = app.editor.meshop_row.unwrap();
    assert_eq!((row.item, row.op), (id, Some(now[1])), "the new step's row");
}

#[test]
fn ng462_the_mesh_stack_list_shows_unplugged_steps_below_base_mesh() {
    use crate::items::mesh_stack_ui::OpKey;
    let (mut app, id, ops) = stacked(3);
    app.execute(&format!(
        "operandi.meshStack.unplug deformer:op:{id}:{}",
        ops[1]
    ));
    let item = app.editor.scene.item(id).unwrap().clone();
    let keys: Vec<OpKey> = app
        .mesh_stack_rows(&item, None, false)
        .into_iter()
        .map(|r| r.key)
        .collect();
    assert_eq!(
        keys,
        [
            OpKey::Mesh(id),
            OpKey::Op(id, ops[2]),
            OpKey::Op(id, ops[0]),
            OpKey::Base(id),
            OpKey::Op(id, ops[1]),
        ],
        "{}",
        app.status
    );
}

#[test]
fn each_role_has_its_card_stripe_and_steps_their_order_badge() {
    use super::stack_canvas::{badge, role_look};
    use crate::node_canvas::model::Badge;
    use crate::node_canvas::schematic_look as look;
    let node = |role: &'static str| operandi_core::stack_level::StackNode {
        key: role.into(),
        label: role.into(),
        role,
        kind: None,
        locked: false,
        enabled: true,
        unplugged: false,
        broken: None,
        notes: vec![],
        inputs: vec![],
        outputs: vec![],
    };
    let white = eframe::egui::Color32::WHITE;
    // Mockup `.node.step`, `.selnode`, `.falloff`, `.link`, `.locked`.
    for (role, stripe) in [
        ("step", look::STEP_STRIPE),
        ("selection", look::SELECTION_STRIPE),
        ("falloff", look::FALLOFF_STRIPE),
        ("item", look::LINK_STRIPE),
    ] {
        let l = role_look(&node(role), white);
        assert_eq!((l.strip, l.header), (Some(stripe), Some(look::NODE_HEADER)));
    }
    for role in ["base", "result"] {
        let l = role_look(&node(role), white);
        assert_eq!((l.strip, l.header), (None, Some(look::LOCKED_HEADER)));
    }
    assert_eq!(badge(&node("step"), Some(0)), Some(Badge::Number(1)));
    assert_eq!(badge(&node("step"), None), Some(Badge::Dash));
    assert_eq!(badge(&node("base"), None), None);
}

/// Node graph 4.12 (NG-287a): clicking a step while another item is
/// selected (a pinned stack tab, or a frame unfolded on the rig) makes its
/// mesh the active item and picks the step, so Properties shows that step;
/// Base Mesh shows the mesh; empty canvas leaves the selection alone.
#[test]
fn ng287a_clicking_a_step_selects_its_mesh_and_shows_the_step() {
    let (mut app, id, ops) = stacked(2);
    app.editor.scene.new_mesh().unwrap();
    let other = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.select_item(Some(other));
    let click = |app: &mut crate::Operandi, node: Option<&str>| {
        event(
            app,
            id,
            CanvasEvent::Clicked(Hits {
                node: node.map(BoxId::new),
                ..Hits::default()
            }),
        )
    };
    click(&mut app, Some(&format!("op:{}", ops[1])));
    assert_eq!(
        app.editor.scene.active().map(|i| i.id),
        Some(id),
        "{}",
        app.status
    );
    let (mesh, op) = app.selected_mesh_op().expect("Properties shows a step");
    assert_eq!((mesh.id, op), (id, ops[1]));
    // Empty canvas: the selection stays as it is.
    click(&mut app, None);
    assert_eq!(app.editor.scene.active().map(|i| i.id), Some(id));
    assert_eq!(app.selected_mesh_op().map(|(_, op)| op), Some(ops[1]));
    // Base Mesh: the mesh's own properties (no step picked).
    app.editor.scene.select_item(Some(other));
    click(&mut app, Some("base"));
    assert_eq!(app.editor.scene.active().map(|i| i.id), Some(id));
    assert_eq!(
        app.editor.meshop_row.map(|r| (r.item, r.op)),
        Some((id, None))
    );
    assert!(app.selected_mesh_op().is_none());
}

/// Node graph 4.12: with the step's mesh already active, a click picks the
/// step and leaves the rest of the item selection as it was, as picking
/// its row in the list does.
#[test]
fn ng287a_a_step_of_the_active_mesh_keeps_the_item_selection() {
    let (mut app, id, ops) = stacked(1);
    app.editor.scene.new_mesh().unwrap();
    let other = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.select_item(Some(other));
    app.run_command_line(&format!("select.item {id} mode:add"));
    let before = app.editor.scene.selected_items();
    event(
        &mut app,
        id,
        CanvasEvent::Clicked(Hits {
            node: Some(BoxId::new(format!("op:{}", ops[0]))),
            ..Hits::default()
        }),
    );
    assert_eq!(app.editor.scene.selected_items(), before);
    assert_eq!(app.selected_mesh_op().map(|(_, op)| op), Some(ops[0]));
}

/// A box drag over `keys` and every wire of the level.
fn boxed(app: &crate::Operandi, id: u64, keys: &[String]) -> CanvasEvent {
    let g = stack_level::build(&app.editor, id).unwrap();
    CanvasEvent::Marked {
        boxes: keys.iter().map(BoxId::new).collect(),
        wires: g.wires.iter().map(super::stack_add::wire_id).collect(),
        op: crate::node_canvas::marking::SelectOp::Replace,
    }
}

fn click_with(app: &mut crate::Operandi, id: u64, key: &str, mods: eframe::egui::Modifiers) {
    app.schematic.stack.shell.mods = mods;
    let hits = Hits {
        node: Some(BoxId::new(key)),
        ..Hits::default()
    };
    event(app, id, CanvasEvent::Clicked(hits));
    app.schematic.stack.shell.mods = eframe::egui::Modifiers::NONE;
}

#[test]
fn ng162_a_box_over_the_stack_then_delete_takes_the_steps_as_one_step() {
    let (mut app, id, ops) = stacked(3);
    let keys = ["base".to_owned(), format!("op:{}", ops[0])];
    let keys = [&keys[..], &[format!("op:{}", ops[2]), "result".into()]].concat();
    let e = boxed(&app, id, &keys);
    event(&mut app, id, e);
    assert_eq!(app.schematic.stack.shell.selected.len(), 4);
    event(&mut app, id, CanvasEvent::DeleteKey { backspace: false });
    assert_eq!(ops_now(&app, id), [ops[1]], "{}", app.status);
    assert!(app.schematic.stack.shell.selected.is_empty());
    assert!(app.schematic.stack.shell.selected_wires.is_empty());
    app.run(Command::Undo);
    assert_eq!(ops_now(&app, id), ops, "one undo step");
    // Alone, Base Mesh still refuses.
    click_with(&mut app, id, "base", eframe::egui::Modifiers::NONE);
    event(&mut app, id, CanvasEvent::DeleteKey { backspace: false });
    assert!(app.status.contains("locked"), "{}", app.status);
}

#[test]
fn ng160_shift_click_adds_steps_and_the_row_follows_the_selection() {
    let (mut app, id, ops) = stacked(2);
    let (a, b) = (format!("op:{}", ops[0]), format!("op:{}", ops[1]));
    let shift = eframe::egui::Modifiers::SHIFT;
    click_with(&mut app, id, &a, eframe::egui::Modifiers::NONE);
    click_with(&mut app, id, &b, shift);
    assert_eq!(app.schematic.stack.shell.selected.len(), 2);
    assert_eq!(app.stack_selected_row(id), Some(b.clone()));
    // Taking out the step whose row shows moves the row to the other.
    click_with(&mut app, id, &b, shift);
    assert_eq!(app.schematic.stack.shell.selected, [a.clone()].into());
    assert_eq!(app.stack_selected_row(id), Some(a));
}

#[test]
fn ng210_a_selection_of_steps_moves_as_one_step() {
    let (mut app, id, ops) = stacked(2);
    let (a, b) = (format!("op:{}", ops[0]), format!("op:{}", ops[1]));
    let e = boxed(&app, id, &[a.clone(), b.clone()]);
    event(&mut app, id, e);
    // The chain wire under the pointer isn't a drop target for a group.
    let with = CanvasEvent::MovedWith {
        boxes: vec![(BoxId::new(&b), [0., 0.], [500., 60.])],
        end: MoveEnd::Finished,
    };
    event(&mut app, id, with);
    let_go(&mut app, id, &a, 290., 60., MoveEnd::Finished);
    let l = layout(&app, id);
    assert_eq!((l[&a], l[&b]), ([290., 60.], [500., 60.]), "{}", app.status);
    app.run(Command::Undo);
    assert!(layout(&app, id).is_empty(), "one undo step");
    // Esc leaves every box where it was.
    let with = CanvasEvent::MovedWith {
        boxes: vec![(BoxId::new(&b), [0., 0.], [500., 60.])],
        end: MoveEnd::Cancelled(CancelReason::Escape),
    };
    event(&mut app, id, with);
    let_go(
        &mut app,
        id,
        &a,
        290.,
        60.,
        MoveEnd::Cancelled(CancelReason::Escape),
    );
    assert!(layout(&app, id).is_empty());
}

#[test]
fn ng184a_cut_arms_on_the_stack_level_and_cuts_all_but_the_last_wire() {
    let (mut app, id, ops) = stacked(2);
    app.execute(&format!("operandi.graph.openLevel level:stack:{id}"));
    app.execute("operandi.graph.tool value:cut");
    assert!(app.schematic.stack.shell.cut_armed, "{}", app.status);
    assert!(!app.schematic.cut_armed, "the rig's stays put");
    let g = stack_level::build(&app.editor, id).unwrap();
    let wires = g.wires.iter().map(super::stack_add::wire_id).collect();
    event(&mut app, id, CanvasEvent::Cut { wires });
    assert!(!app.schematic.stack.shell.cut_armed, "back to selecting");
    let g = stack_level::build(&app.editor, id).unwrap();
    for op in ops {
        assert!(
            g.node(&format!("op:{op}")).unwrap().unplugged,
            "{}",
            app.status
        );
    }
    app.run(Command::Undo);
    let g = stack_level::build(&app.editor, id).unwrap();
    assert!(g.nodes.iter().all(|n| !n.unplugged), "one undo step");
}
