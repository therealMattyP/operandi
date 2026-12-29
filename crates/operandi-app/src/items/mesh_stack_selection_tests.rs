//! Selections in the Mesh Stack panel (MSS-02/03, MSS-20/21,
//! mesh_stack_selection_ui.rs): the Selection rows, the Add browser with
//! New and Existing, each row's Properties tab, and sharing.
use crate::mesh_stack_ui::OpKey;
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;

const SIZE: Vec2 = vec2(1440., 900.);

/// An empty mesh with a Polygon Bevel op (it takes a polygon selection),
/// Mesh Stack tab in front.
fn stacked() -> (Operandi, Context, OpRef) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = &a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0];
    assert!(op.kind.takes_selection());
    assert!(op.selection.is_empty(), "nothing was selected");
    let op = op.id;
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
/// The op's selection rows, bottom first, as (selection item, enable).
fn links(a: &Operandi, op: OpRef) -> Vec<(u64, bool)> {
    let s = a
        .editor
        .scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap();
    s.ops[s.index_of(op.op).unwrap()]
        .selection
        .iter()
        .map(|l| (l.item, l.enable))
        .collect()
}
fn add(a: &mut Operandi, op: OpRef, id: &str) {
    let edit = crate::mesh_stack_selection_ui::picked_selection(id).unwrap();
    a.run(Command::MeshOpSelOp { op, edit });
}

/// MSS-02: closed while the op has no selection; its arrow opens the
/// Selection row with (Add Selection), which opens the Add browser.
#[test]
fn the_selection_row_opens_from_the_op_row_and_offers_add() {
    let (mut a, ctx, op) = stacked();
    assert!(!keys(&a).contains(&OpKey::SelSlot(op.item, op.op)));
    a.mesh_stack_toggled.op_open.insert((op.item, op.op), true);
    draw(&mut a, &ctx, SIZE, vec![]);
    let k = keys(&a);
    let slot = k.iter().position(|x| *x == OpKey::SelSlot(op.item, op.op));
    let add_row = k.iter().position(|x| *x == OpKey::AddSel(op.item, op.op));
    assert!(slot.is_some() && add_row == slot.map(|s| s + 1), "{k:?}");
    let at = rect_of(&a, OpKey::AddSel(op.item, op.op)).center();
    click(&mut a, &ctx, at);
    assert_eq!(a.mesh_stack_toggled.add_selection_target, Some(op));
    assert!(
        a.add_browsers
            .get(crate::mesh_stack_selection_ui::ADD_SELECTION)
            .is_some_and(|b| b.0.open)
    );
}

/// MSS-03/94/95: an added selection shows in the list; picking its row
/// picks it alone (not its op) and brings up only its own tab, with the
/// row's settings and the item's values. With the op picked too, the op's
/// tab and one per row show.
#[test]
fn an_added_selection_shows_in_the_list_and_gets_its_own_tab() {
    let (mut a, ctx, op) = stacked();
    add(&mut a, op, "new:Select by Normal");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(links(&a, op).len(), 1);
    let row = rect_of(&a, OpKey::Sel(op.item, op.op, 0)).center();
    click(&mut a, &ctx, row);
    assert_eq!(a.mesh_stack_toggled.selection, Some((op, 0)));
    assert_eq!(a.editor.picked_sel_row(), Some((op, 0)));
    assert_eq!(a.editor.meshop_row, None);
    assert_eq!(a.mesh_op_tabs(), ["Select by Normal"]);
    assert_eq!(a.properties_tab, "Select by Normal");
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    for label in [
        "Enable",
        "Invert",
        "Blend Mode",
        "Convert From",
        "Remove Selection",
        "Direction X",
    ] {
        assert!(rects.contains_key(label), "{label} in {:?}", rects.keys());
    }
    // A second of the same kind gets its own name, on top; with the op
    // picked, its tab and one per row.
    add(&mut a, op, "new:Select by Normal");
    assert_eq!(a.mesh_op_tabs(), ["Select by Normal"], "row 0 still alone");
    a.pick_op_selection_with(op, 1, true);
    assert_eq!(
        a.mesh_op_tabs(),
        ["Mesh Op", "Select by Normal", "Select by Normal 2"]
    );
}

/// #1920: a selection row highlights its input in every selection mode.
#[test]
fn mesh_op_selection_highlights_in_item_mode() {
    let mut a = Operandi::empty();
    assert!(a.run_ok(Command::NewMesh));
    assert!(a.run_ok(Command::MeshOpCreate("prim.cylinder.item".into())));
    assert!(a.run_ok(Command::MeshOpCreate("poly.bevel.item".into())));
    let row = a.editor.meshop_row.unwrap();
    let op = OpRef {
        item: row.item,
        op: row.op.unwrap(),
    };
    add(&mut a, op, "new:Select N-gons");
    assert!(a.run_ok(Command::MeshOpSet {
        op,
        values: serde_json::Map::from_iter([("shift".into(), 0.1.into())]),
    }));
    let result = a
        .editor
        .mesh_stack
        .current(&a.editor.scene, a.editor.scene.item(op.item).unwrap())
        .unwrap()
        .mesh;
    let input = a.editor.mesh_stack.op_result(op.item, 0).unwrap();
    assert_ne!(result.faces.len(), input.faces.len());
    let caps: std::collections::HashMap<_, _> = input
        .faces
        .iter()
        .enumerate()
        .filter(|(_, f)| f.vertices.len() > 4)
        .map(|(i, _)| (i, theme::viewport::selection_ops()))
        .collect();
    assert_eq!(caps.len(), 2);
    let rect = Rect::from_min_size(Pos2::ZERO, SIZE);
    for mode in [Mode::Polygon, Mode::Edge, Mode::Vertex, Mode::Item] {
        assert!(a.run_ok(Command::Mode(mode)));
        a.pick_op_selection(op, 0);
        let shown = a.editor.evaluated_display().unwrap();
        let marks = a.view_strip_marks(&shown, None, rect);
        assert_eq!(marks.faces(op.item), Some(&caps), "{mode:?}");
        let mesh = &shown.item(op.item).unwrap().mesh;
        assert_eq!(mesh.faces.len(), input.faces.len(), "{mode:?}");
        assert_eq!(mesh.vertices, input.vertices, "{mode:?}");
        assert_eq!(a.editor.scene.selection.mode, mode);
        let surface = a.pick_surface();
        assert!(
            surface
                .visible_corners(op.item, input.faces.len() - 1)
                .is_some()
        );
        assert!(
            surface
                .visible_corners(op.item, input.faces.len())
                .is_none()
        );
        assert!(a.stack_ghost_mesh().is_some());
    }
    a.editor.meshop_select_row(None, false).unwrap();
    let shown = a.editor.evaluated_display().unwrap();
    assert_eq!(
        shown.item(op.item).unwrap().mesh.faces.len(),
        result.faces.len()
    );
    assert!(
        a.view_strip_marks(&shown, None, rect)
            .faces(op.item)
            .is_none()
    );
}

/// MSS-20/21: an existing selection is offered under Existing; linking it
/// shares it, and its rows say so.
#[test]
fn the_browser_offers_existing_selections_to_share() {
    let (mut a, ctx, op) = stacked();
    add(&mut a, op, "new:Select by Normal");
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let other = OpRef {
        item: op.item,
        op: a.editor.meshop_row.unwrap().op.unwrap(),
    };
    let catalog = crate::mesh_stack_selection_ui::selection_catalog(&a.editor.scene);
    let existing: Vec<&str> = catalog
        .entries
        .iter()
        .filter(|e| e.folder == ["Existing"])
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(existing.len(), 1);
    let id = existing[0].to_owned();
    add(&mut a, other, &id);
    let item = links(&a, op)[0].0;
    assert_eq!(links(&a, other)[0].0, item);
    assert_eq!(a.editor.scene.selection_item_users(item), [op, other]);
    // The new row takes a new row's settings (MSS-10).
    assert!(links(&a, other)[0].1);
    draw(&mut a, &ctx, SIZE, vec![]);
    let name = a
        .mesh_stack_tree
        .rects
        .iter()
        .any(|(k, _)| *k == OpKey::Sel(other.item, other.op, 0));
    assert!(name, "{:?}", keys(&a));
}

/// MSS-10, MSS-22: a row's eye turns it off (one undo step), and Remove
/// takes out only the link.
#[test]
fn a_rows_eye_turns_it_off_and_remove_keeps_the_item() {
    let (mut a, ctx, op) = stacked();
    add(&mut a, op, "new:Select Border");
    draw(&mut a, &ctx, SIZE, vec![]);
    a.toggle_selection_row(op, 0);
    assert!(!links(&a, op)[0].1);
    a.run(Command::Undo);
    assert!(links(&a, op)[0].1);
    a.mesh_stack_toggled.selection = Some((op, 0));
    a.remove_selection_row(op, 0);
    assert!(links(&a, op).is_empty());
    assert_eq!(a.mesh_stack_toggled.selection, None);
}

/// Rows drag to reorder: dropping the bottom row on the Selection row
/// puts it on top (it then runs last).
#[test]
fn a_selection_row_dropped_on_the_slot_goes_to_the_top() {
    let (mut a, ctx, op) = stacked();
    add(&mut a, op, "new:Select Border");
    add(&mut a, op, "new:Select by Normal");
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = links(&a, op);
    a.drop_selection_row(
        &[OpKey::Sel(op.item, op.op, 0)],
        crate::tree_list::DropAt::On(OpKey::SelSlot(op.item, op.op)),
    );
    let after = links(&a, op);
    assert_eq!(after, [before[1], before[0]]);
}

#[test]
fn double_click_renames_a_selection_in_place_enter_commits_escape_cancels() {
    let (mut a, ctx, op) = stacked();
    add(&mut a, op, "new:Select by Normal");
    draw(&mut a, &ctx, SIZE, vec![]);
    let row = OpKey::Sel(op.item, op.op, 0);
    let id = links(&a, op)[0].0;
    let point = rect_of(&a, row).center();
    click(&mut a, &ctx, point);
    click(&mut a, &ctx, point);
    assert_eq!(
        a.mesh_stack_tree.rename.as_ref(),
        Some(&(row, "Select by Normal".to_owned())),
    );
    draw(&mut a, &ctx, SIZE, vec![Event::Text("Upward Faces".into())]);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Enter)]);
    assert_eq!(
        a.editor.scene.selection_items.get(id).unwrap().name,
        "Upward Faces"
    );
    assert_eq!(a.mesh_op_tabs(), ["Upward Faces"]);

    a.mesh_stack_tree.start_rename(row, "Upward Faces");
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![Event::Text("Discard this".into())]);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Escape)]);
    assert!(a.mesh_stack_tree.rename.is_none());
    assert_eq!(
        a.editor.scene.selection_items.get(id).unwrap().name,
        "Upward Faces"
    );
}

/// A kit's rule (`[[selection_op]]`) is in the Add browser in its kit's
/// folder, and its Properties tab has the kit's values; without the kit the
/// tab keeps the row's own settings.
#[test]
fn a_kits_rule_is_in_the_browser_and_shows_its_values() {
    use operandi_core::kits::{kit_contract::KitContract, kit_selection_op::KitSelectionOps};
    let contract = KitContract::parse(
        r#"
[kit]
id = "ui_rules"
name = "UI Rules"
version = "1.0.0"
api_version = 4
licence = "MIT"
[[selection_op]]
id = "far"
label = "Select Far Ones"
callback = "far"
[[selection_op.field]]
key = "reach"
label = "Reach"
kind = "distance"
"#,
    )
    .unwrap();
    let kit = KitSelectionOps::register(
        &contract.kit,
        &contract.selection_ops,
        Box::new(|_| Err("not now".into())),
    );
    let (mut a, ctx, op) = stacked();
    let catalog = crate::mesh_stack_selection_ui::selection_catalog(&a.editor.scene);
    let mut entries = catalog.entries.iter();
    let entry = entries.find(|e| e.label == "Select Far Ones").unwrap();
    assert_eq!(entry.folder, ["New", "UI Rules"]);
    add(&mut a, op, &entry.id);
    draw(&mut a, &ctx, SIZE, vec![]);
    let row = rect_of(&a, OpKey::Sel(op.item, op.op, 0)).center();
    click(&mut a, &ctx, row);
    assert_eq!(a.properties_tab, "Select Far Ones");
    let shown = |a: &mut Operandi| {
        crate::ui_inventory::take_rects();
        draw(a, &ctx, SIZE, vec![]);
        let rects = crate::ui_inventory::take_rects();
        ["Invert", "Reach"].map(|label| rects.contains_key(label))
    };
    assert_eq!(shown(&mut a), [true, true]);
    drop(kit);
    assert_eq!(shown(&mut a), [true, false]);
    assert_eq!(a.properties_tab, "Select Far Ones");
}
