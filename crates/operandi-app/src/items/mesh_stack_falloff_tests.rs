//! Falloffs in the Mesh Stack panel (MSF-02..04, mesh_stack_falloff_ui.rs):
//! the Tool Chain rows, the Add browser and the falloff's Properties tab.
use crate::mesh_stack_ui::OpKey;
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;

const SIZE: Vec2 = vec2(1440., 900.);

/// An empty mesh with a Quantize op, Mesh Stack tab in front.
fn stacked() -> (Operandi, Context, OpRef) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let page = a
        .upper_frame
        .tabs
        .iter()
        .position(|k| *k == panel_registry::PanelKind::MeshStack)
        .expect("the Mesh Stack tab is in the default layout");
    a.upper_frame.show_page(page);
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, OpRef { item, op })
}
fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(
        a,
        ctx,
        SIZE,
        vec![
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ],
    );
    draw(a, ctx, SIZE, vec![]);
}
fn keys(a: &Operandi) -> Vec<OpKey> {
    a.mesh_stack_tree.rects.iter().map(|(k, _)| *k).collect()
}
fn rect_of(a: &Operandi, key: OpKey) -> Rect {
    a.mesh_stack_tree
        .rects
        .iter()
        .find(|(k, _)| *k == key)
        .unwrap_or_else(|| panic!("{key:?} in {:?}", keys(a)))
        .1
}

/// Closed while the op has no falloff; its arrow opens the Tool Chain
/// with the (Add Tool Chain) row, which opens the Add browser.
#[test]
fn the_tool_chain_opens_from_the_op_row_and_offers_add() {
    let (mut a, ctx, op) = stacked();
    assert!(!keys(&a).contains(&OpKey::Chain(op.item, op.op)));
    a.mesh_stack_toggled.op_open.insert((op.item, op.op), true);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(
        keys(&a),
        [
            OpKey::Mesh(op.item),
            OpKey::Op(op.item, op.op),
            // MSS-02: its Selection input comes first.
            OpKey::SelSlot(op.item, op.op),
            OpKey::AddSel(op.item, op.op),
            OpKey::Chain(op.item, op.op),
            OpKey::AddFalloff(op.item, op.op),
            OpKey::Base(op.item),
        ]
    );
    let add = rect_of(&a, OpKey::AddFalloff(op.item, op.op)).center();
    click(&mut a, &ctx, add);
    assert_eq!(a.add_falloff_target, Some(op));
    assert!(
        a.add_browsers
            .get(crate::mesh_stack_falloff_ui::ADD_FALLOFF)
            .is_some_and(|b| b.0.open)
    );
}

/// A pick from the browser adds a falloff, opens the chain, and the op's
/// Properties gain a tab named after the falloff.
#[test]
fn an_added_falloff_shows_in_the_list_and_gets_its_own_tab() {
    let (mut a, ctx, op) = stacked();
    let edit = crate::mesh_stack_falloff_ui::picked_edit("new:radial", op).unwrap();
    a.run(Command::MeshOpFalloff(Box::new(edit)));
    draw(&mut a, &ctx, SIZE, vec![]);
    let f = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.is_falloff())
        .unwrap()
        .clone();
    assert_eq!(f.name, "Radial Falloff");
    assert!(keys(&a).contains(&OpKey::Falloff(op.item, op.op, f.id)));
    let row = rect_of(&a, OpKey::Falloff(op.item, op.op, f.id)).center();
    click(&mut a, &ctx, row);
    assert_eq!(a.mesh_stack_falloff, Some((op, f.id)));
    assert_eq!(a.mesh_op_tabs(), ["Mesh Op", "Radial Falloff"]);
    assert_eq!(a.properties_tab, "Radial Falloff");
    // The falloff's rows are drawn on its tab.
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    assert!(rects.contains_key("Falloff Type"), "{:?}", rects.keys());
    assert!(rects.contains_key("Remove Falloff"));
    assert!(
        !rects.contains_key("Symmetric"),
        "only a linear ramp has endpoints"
    );
}

/// #843, FAL-L-04: the stack tab edits the linear ramp's Symmetric mode.
#[test]
fn mesh_stack_linear_falloff_symmetric_choice() {
    let (mut a, ctx, op) = stacked();
    a.run_command_line("meshop.falloffAdd type:linear");
    let falloff = rows(&a, op)[0].0;
    a.pick_op_falloff(op, falloff);
    // Leave room for the whole tab and its dropdown.
    let size = vec2(SIZE.x, 1600.);
    let frame = |a: &mut Operandi, events| draw(a, &ctx, size, events);
    let click = |a: &mut Operandi, at| {
        frame(a, vec![Event::PointerMoved(at)]);
        frame(a, vec![pointer(at, true, Modifiers::NONE)]);
        frame(a, vec![pointer(at, false, Modifiers::NONE)]);
        frame(a, vec![])
    };
    frame(&mut a, vec![]);
    crate::ui_inventory::take_rects();
    frame(&mut a, vec![]);
    let rects = crate::ui_inventory::take_rects();
    assert!(
        rects.contains_key("Falloff Type"),
        "the falloff tab is open"
    );
    let field = rects
        .get("Symmetric")
        .expect("missing Symmetric on the Linear Falloff tab");
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    let menu = click(&mut a, field.center());
    let start = menu
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Start" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("Start in the Symmetric dropdown");
    click(&mut a, start);
    let after = a.editor.scene.clone();
    let layers = &after
        .item(falloff)
        .unwrap()
        .falloff
        .as_ref()
        .unwrap()
        .layers;
    assert!(matches!(layers.first, operandi_core::Falloff::Linear(f)
        if f.symmetric == operandi_core::FalloffSymmetric::Start));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let line = a
        .history
        .log
        .records
        .back()
        .expect("recorded choice")
        .line
        .clone();
    a.run(Command::Undo);
    assert_eq!(a.editor.scene, before);
    a.run(Command::Redo);
    assert_eq!(a.editor.scene, after);
    let mut replay = operandi_core::Editor {
        scene: before,
        ..Default::default()
    };
    operandi_core::command_line::run_line(&mut replay, &line)
        .unwrap()
        .unwrap();
    assert_eq!(replay.scene, after);
}

/// An existing falloff is offered under Existing, and picking it links it.
#[test]
fn the_browser_offers_existing_falloffs_to_share() {
    let (mut a, _, op) = stacked();
    a.run_command_line("meshop.falloffAdd type:linear");
    a.run(Command::MeshOpCreate("xfrm.push.item".into()));
    let other = OpRef {
        item: op.item,
        op: a.editor.meshop_row.unwrap().op.unwrap(),
    };
    let catalog = crate::mesh_stack_falloff_ui::falloff_catalog(&a.editor.scene, None);
    let existing: Vec<&str> = catalog
        .entries
        .iter()
        .filter(|e| e.folder == ["Existing"])
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(existing.len(), 1);
    let edit = crate::mesh_stack_falloff_ui::picked_edit(existing[0], other).unwrap();
    a.run(Command::MeshOpFalloff(Box::new(edit)));
    let f = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.is_falloff())
        .unwrap()
        .id;
    assert_eq!(a.editor.scene.falloff_users(f), [op, other]);
}

/// A falloff item selected in the Items list has its own Falloff tab, and
/// the retired Falloff step isn't offered by Add Operator.
#[test]
fn a_falloff_item_has_its_own_tab_and_the_old_step_is_gone() {
    let (mut a, _, _) = stacked();
    a.run_command_line("meshop.falloffAdd type:cylinder");
    let f = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.is_falloff())
        .unwrap()
        .id;
    a.run(Command::SelectItem(Some(f)));
    assert_eq!(
        a.property_tabs().first(),
        Some(&crate::mesh_stack_falloff_ui::FALLOFF_TAB)
    );
    assert!(
        !crate::mesh_stack_ui::operator_catalog()
            .entries
            .iter()
            .any(|e| e.id == "falloff.meshop.item")
    );
}

/// Hover, press, move in a few steps and release, as a hand would.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for k in 1..=4 {
        let p = from + (to - from) * (k as f32 / 4.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}
/// The op's falloff rows, bottom first, as (falloff, enable).
fn rows(a: &Operandi, op: OpRef) -> Vec<(u64, bool)> {
    let s = a
        .editor
        .scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap();
    s.ops[s.index_of(op.op).unwrap()]
        .falloffs
        .iter()
        .map(|l| (l.falloff, l.enable))
        .collect()
}

/// #118: stacked falloffs list top to bottom (the newest on top), the eye
/// turns a row off as one undo step, and rows drag to reorder (F-1, F-2,
/// F-8).
#[test]
fn stacked_falloffs_list_top_down_toggle_and_drag() {
    let (mut a, ctx, op) = stacked();
    a.run_command_line("meshop.falloffAdd type:linear");
    a.run_command_line("meshop.falloffAdd type:radial");
    draw(&mut a, &ctx, SIZE, vec![]);
    let ids: Vec<u64> = rows(&a, op).iter().map(|r| r.0).collect();
    let (bottom, top) = (ids[0], ids[1]);
    let key = |f| OpKey::Falloff(op.item, op.op, f);
    assert!(
        rect_of(&a, key(top)).top() < rect_of(&a, key(bottom)).top(),
        "the newest row is on top"
    );
    // The eye turns the row off, one undo step.
    let undo = a.editor.history.undo.len();
    let eye = a.mesh_stack_tree.cells[&(key(top), 0)].center();
    click(&mut a, &ctx, eye);
    assert_eq!(rows(&a, op), [(bottom, true), (top, false)]);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    a.run(Command::Undo);
    assert_eq!(rows(&a, op), [(bottom, true), (top, true)]);
    // Drag the top row onto the bottom one: it lands below it.
    draw(&mut a, &ctx, SIZE, vec![]);
    let (from, to) = (
        rect_of(&a, key(top)).center(),
        rect_of(&a, key(bottom)).center(),
    );
    drag(&mut a, &ctx, from, to);
    assert_eq!(rows(&a, op), [(top, true), (bottom, true)]);
    // Onto the Falloffs row above them: back to the top.
    let header = rect_of(&a, OpKey::Chain(op.item, op.op)).center();
    let from = rect_of(&a, key(top)).center();
    drag(&mut a, &ctx, from, header);
    assert_eq!(rows(&a, op), [(bottom, true), (top, true)]);
}

/// #118 F-2: a falloff's tab, shown for an op, has the row's own Enable,
/// Invert and Blend above the falloff's settings.
#[test]
fn a_falloff_tab_shows_its_row_settings() {
    let (mut a, ctx, op) = stacked();
    a.run_command_line("meshop.falloffAdd type:linear");
    a.run_command_line("meshop.falloffAdd type:radial");
    draw(&mut a, &ctx, SIZE, vec![]);
    let top = rows(&a, op)[1].0;
    let row = rect_of(&a, OpKey::Falloff(op.item, op.op, top)).center();
    click(&mut a, &ctx, row);
    assert_eq!(a.properties_tab, "Radial Falloff");
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    for label in ["Enable", "Invert", "Blend", "Falloff Type"] {
        assert!(rects.contains_key(label), "{label}: {:?}", rects.keys());
    }
    assert!(
        rects["Blend"].top() < rects["Falloff Type"].top(),
        "the row's settings come first"
    );
}

/// Adding a step's first falloff from its opened row keeps the row open
/// (it folded shut), and the Falloffs group then gets an arrow that folds
/// just its own rows (UIC-35). With nothing in it, it has none (MOL-04).
#[test]
fn a_first_falloff_keeps_its_step_open_and_gives_the_group_an_arrow() {
    use crate::tree_list::TreeEvent;
    let (mut a, ctx, op) = stacked();
    let chain = OpKey::Chain(op.item, op.op);
    let arrow = |a: &Operandi| {
        let item = a.editor.scene.item(op.item).unwrap();
        let rows = a.mesh_stack_rows(item, None, false);
        rows.into_iter()
            .find(|r| r.key == chain)
            .map(|r| r.disclosure)
    };
    let press = |a: &mut Operandi, key| {
        let ops = a.editor.scene.item(op.item).unwrap();
        let ops = ops.mesh_stack.as_ref().unwrap().ops.clone();
        let event = TreeEvent::Disclosure {
            key,
            subtree: false,
        };
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                a.mesh_stack_event(ui, event.clone(), &ops);
            });
        });
    };
    let step = OpKey::Op(op.item, op.op);
    press(&mut a, step);
    assert_eq!(arrow(&a), Some(None), "open, and an empty group");
    a.run_command_line("meshop.falloffAdd type:linear");
    assert_eq!(arrow(&a), Some(Some(true)), "still open");
    press(&mut a, chain);
    assert_eq!(arrow(&a), Some(Some(false)));
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!keys(&a).contains(&OpKey::AddFalloff(op.item, op.op)));
    press(&mut a, step);
    assert_eq!(arrow(&a), None, "the step's own arrow still folds it all");
}
