//! The Channels panel's v1.1 parity pass (spec delta CHL-130..226): the
//! greyed add-transform rows, Load Selected order, the Name heading,
//! double-click picking a channel's set, link rows, column hide/move, the
//! S column's marks, flat value text, Haul assignments and Esc.
use crate::anim::channels_list_icons::StateMark;
use crate::anim::channels_list_rows::{self as rows_of, RowFor};
use crate::anim::channels_list_ui::Col;
use crate::anim::channels_list_values::{number_text, parse_number};
use crate::form::status::ChannelStatus;
use crate::tests::box_app;
use crate::tree_list::TreeEvent;
use crate::*;
use operandi_core::animation::ChannelKey;

const SIZE: Vec2 = vec2(420., 900.);

fn frame(a: &mut Operandi, ctx: &Context) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.max_rect();
            a.channels_list_panel(ui, rect);
        });
    });
}

fn app() -> (Operandi, Context, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{id}"));
    let ctx = Context::default();
    theme::install(&ctx);
    frame(&mut a, &ctx);
    (a, ctx, id)
}

fn index_of(a: &Operandi, want: &RowFor) -> u32 {
    a.channels_list
        .rows
        .iter()
        .position(|r| r == want)
        .unwrap_or_else(|| panic!("{want:?} in {:?}", a.channels_list.rows)) as u32
}

#[test]
fn add_rows_put_a_new_entry_on_top_of_the_stack() {
    let (mut a, ctx, id) = app();
    let steps = a.editor.history.undo.len();
    let at = index_of(&a, &RowFor::AddTransform(id, "pos"));
    let lines = a.channels_list_event(TreeEvent::Click {
        key: at,
        how: crate::tree_list::ClickHow::Only,
    });
    assert_eq!(
        lines,
        [format!(
            "operandi.transform.addEntry item:{id} kind:position row:0"
        )],
        "CHL-147"
    );
    a.channels_list_run(lines);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "{}", a.status);
    frame(&mut a, &ctx);
    let rows = &a.channels_list.rows;
    let entry = rows
        .iter()
        .position(|r| matches!(r, RowFor::StackEntry(i, _) if *i == id))
        .expect("the new entry's node");
    let own = index_of(&a, &RowFor::Transform(id, "pos")) as usize;
    assert!(
        entry < own,
        "listed above the item's own Position (CHL-147)"
    );
    let RowFor::StackEntry(_, eid) = rows[entry] else {
        unreachable!()
    };
    let x = RowFor::Channel(vec![ChannelKey::new(id, &format!("xfrm{eid}.pos.X"))]);
    let x_at = index_of(&a, &x) as usize;
    assert!(x_at > entry && x_at < own, "its channels sit in its node");
    // The node's title counts it (CHL-141), and its channels are its own.
    let name = a.editor.scene.item(id).unwrap().name.clone();
    assert_eq!(
        rows_of::entry_title(&a.editor.scene, id, &name, eid),
        format!("Position ({name}) (2)")
    );
    let under = rows_of::channels_under(rows, entry);
    assert_eq!(under.len(), 3, "{under:?}");
    assert!(under.iter().all(|c| c.contains("xfrm")), "{under:?}");
    let own_under = rows_of::channels_under(rows, own);
    assert!(
        !own_under.iter().any(|c| c.contains("xfrm")),
        "{own_under:?}"
    );
    // Delete takes it away again.
    a.channels_list_run(vec![format!(
        "operandi.transform.deleteEntry item:{id} entry:{eid}"
    )]);
    frame(&mut a, &ctx);
    assert!(
        !a.channels_list
            .rows
            .iter()
            .any(|r| matches!(r, RowFor::StackEntry(..))),
        "{}",
        a.status
    );
}

#[test]
fn the_option_hides_the_add_rows() {
    let (mut a, ctx, _) = app();
    a.channels_list.options.add_transforms = false;
    frame(&mut a, &ctx);
    assert!(
        !a.channels_list
            .rows
            .iter()
            .any(|r| matches!(r, RowFor::AddTransform(..))),
        "CHL-205"
    );
}

#[test]
fn item_channels_off_leaves_only_transforms() {
    let (mut a, ctx, _) = app();
    a.channels_list.options.item_channels = false;
    frame(&mut a, &ctx);
    let rows = &a.channels_list.rows;
    assert!(!rows.iter().any(|r| matches!(r, RowFor::TypeGroup(_))));
    assert!(rows.iter().any(|r| matches!(r, RowFor::Transform(..))));
}

#[test]
fn load_selected_puts_the_new_items_on_top() {
    let (mut a, ctx, id) = app();
    a.channels_list_lock(true, false);
    a.run(Command::NewMesh);
    let other = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{other}"));
    a.channels_list_lock(true, true);
    assert_eq!(a.channels_list.locked, Some(vec![other, id]), "CHL-12");
    frame(&mut a, &ctx);
    assert_eq!(a.channels_list.rows[0], RowFor::Item(other));
}

#[test]
fn the_name_heading_names_the_first_item() {
    let (mut a, _, id) = app();
    let scene = &a.editor.scene;
    let name = scene.item(id).unwrap().name.clone();
    assert_eq!(rows_of::name_heading(scene, &[]), "Name");
    assert_eq!(rows_of::name_heading(scene, &[id]), name);
    a.run(Command::NewMesh);
    let other = a.editor.scene.active().unwrap().id;
    assert_eq!(
        rows_of::name_heading(&a.editor.scene, &[id, other]),
        format!("{name}, etc."),
        "CHL-150"
    );
}

#[test]
fn double_click_selects_the_channels_set() {
    let (mut a, _, id) = app();
    let y = RowFor::Channel(vec![ChannelKey::new(id, "pos.Y")]);
    let at = index_of(&a, &y);
    let lines = a.channels_list_event(TreeEvent::DoubleClick(at));
    assert_eq!(lines.len(), 1, "{lines:?}");
    for c in ["pos.X", "pos.Y", "pos.Z"] {
        assert!(lines[0].contains(&format!("{id}:{c}")), "CHL-211 {lines:?}");
    }
    assert!(!lines[0].contains("rot."), "{lines:?}");
}

#[test]
fn a_linked_channel_lists_its_links_when_opened() {
    let (mut a, ctx, id) = app();
    a.run(Command::NewMesh);
    let other = a.editor.scene.active().unwrap().id;
    a.execute(&format!(
        "operandi.rig.linkAdd driven:{id}:scl.Z driver:{other}:pos.X"
    ));
    a.execute(&format!("select.item item:{id}"));
    let k = ChannelKey::new(id, "scl.Z");
    let texts = rows_of::link_texts(&a.editor.scene, &k);
    assert_eq!(texts.len(), 1, "{texts:?} {}", a.status);
    assert!(texts[0].starts_with("From "), "{texts:?}");
    frame(&mut a, &ctx);
    let at = index_of(&a, &RowFor::Channel(vec![k.clone()]));
    let _ = a.channels_list_event(TreeEvent::Attributes(at));
    frame(&mut a, &ctx);
    assert!(
        a.channels_list
            .rows
            .iter()
            .any(|r| matches!(r, RowFor::Link(t) if t.starts_with("From "))),
        "CHL-149 {:?}",
        a.channels_list.rows
    );
}

#[test]
fn columns_hide_and_move() {
    let (mut a, ctx, _) = app();
    a.channels_list.options.columns = vec![Col::Value, Col::State];
    frame(&mut a, &ctx);
    assert_eq!(
        crate::anim::channels_list_ui::spec_for(&a.channels_list.options.columns)
            .columns
            .len(),
        3,
        "Name plus two (CHL-172)"
    );
    a.channels_list.tree.moved_column = Some((2, 1));
    frame(&mut a, &ctx);
    assert_eq!(
        a.channels_list.options.columns,
        vec![Col::State, Col::Value],
        "CHL-173"
    );
}

#[test]
fn state_marks_follow_the_channel_status() {
    assert_eq!(StateMark::of(None), StateMark::Nothing);
    assert_eq!(StateMark::of(Some(ChannelStatus::None)), StateMark::Nothing);
    assert_eq!(
        StateMark::of(Some(ChannelStatus::Driven)),
        StateMark::Driven
    );
    assert_eq!(
        StateMark::of(Some(ChannelStatus::Driver)),
        StateMark::Driver
    );
    let key = StateMark::of(Some(ChannelStatus::Key));
    assert_eq!(key, StateMark::Dot(ChannelStatus::Key));
    assert_eq!(key.words(), "Key at the current time");
}

#[test]
fn flat_numbers_read_back_as_typed() {
    let (mut a, _, id) = app();
    let rot = ChannelKey::new(id, "rot.Y");
    let line =
        crate::anim::channel_row::set_line(&a.editor.scene, &rot, 0.5_f64.to_radians() * 90.);
    a.execute(&line);
    let shown = number_text(&a.editor.scene, &rot).unwrap();
    assert_eq!(shown, "45°", "CHL-220");
    let back = parse_number(&a.editor.scene, &rot, &shown).unwrap();
    assert!((back - 45_f64.to_radians()).abs() < 1e-9, "{back}");
    let pos = ChannelKey::new(id, "pos.X");
    let back = parse_number(&a.editor.scene, &pos, "2 m").unwrap();
    assert!((back - 2.).abs() < 1e-9, "{back}");
    assert_eq!(parse_number(&a.editor.scene, &pos, "nonsense"), None);
}

#[test]
fn escape_line_clears_the_item_selection() {
    let (mut a, _, _) = app();
    assert!(!a.editor.scene.selected_items().is_empty());
    a.execute(crate::anim::channels_list_ui::CLEAR_ITEMS);
    assert!(
        a.editor.scene.selected_items().is_empty(),
        "CHL-213 {}",
        a.status
    );
}

use crate::anim::channel_value_editors::{DragPhase, Edit, edit_lines};

/// Runs a Value-column drag on `key`: a start, `moves` (points), then `end`.
fn drag(a: &mut Operandi, key: &ChannelKey, moves: &[f64], end: DragPhase) {
    let cell = Id::new("drag-test");
    let mut frames = vec![(0., DragPhase::Start)];
    frames.extend(moves.iter().map(|dx| (*dx, DragPhase::Move)));
    frames.push((0., end));
    for (dx, phase) in frames {
        let lines = a.channel_value_drag(cell, std::slice::from_ref(key), true, (dx, phase));
        a.channels_list_run(lines);
    }
}

fn read(a: &Operandi, key: &ChannelKey) -> f64 {
    operandi_core::animation::read(&a.editor.scene, key).unwrap()
}

/// Jason 2026-12-11 (approved departure from CHL-58): dragging a number
/// value scrubs it as one undo step, even past Max Undo Level (Astra).
#[test]
fn dragging_a_value_scrubs_it_as_one_undo_step() {
    let (mut a, _ctx, id) = app();
    a.editor.history.settings.max_undo_level = 3;
    let pos = ChannelKey::new(id, "pos.X");
    let before = read(&a, &pos);
    let undo = a.editor.history.undo.len();
    drag(&mut a, &pos, &[2.; 10], DragPhase::Stop);
    let after = read(&a, &pos);
    assert!(
        (after - before - 0.2).abs() < 1e-9,
        "20 points at 1 cm: {before} -> {after}"
    );
    assert_eq!(
        a.editor.history.undo.len(),
        (undo + 1).min(3),
        "one undo step"
    );
    a.run(Command::Undo);
    assert!(
        (read(&a, &pos) - before).abs() < 1e-12,
        "undo restores the start"
    );
}

/// Astra review 2: a full history, a drag, then Esc: every earlier step
/// survives and the value is back.
#[test]
fn a_cancelled_drag_leaves_a_full_history_alone() {
    let (mut a, _ctx, id) = app();
    a.editor.history.settings.max_undo_level = 3;
    let y = ChannelKey::new(id, "pos.Y");
    for v in [0.1, 0.2, 0.3, 0.4] {
        let lines = edit_lines(&a.editor.scene, std::slice::from_ref(&y), &Edit::Number(v));
        a.channels_list_run(lines);
    }
    let history = a.editor.history.clone();
    let scene = a.editor.scene.clone();
    drag(
        &mut a,
        &ChannelKey::new(id, "pos.X"),
        &[5.; 10],
        DragPhase::Cancel,
    );
    assert!(a.editor.history == history, "history untouched");
    assert!(a.editor.scene == scene, "value back");
}

/// Astra review 2: undo, drag, Esc: Redo still works.
#[test]
fn a_cancelled_drag_keeps_redo() {
    let (mut a, _ctx, id) = app();
    let y = ChannelKey::new(id, "pos.Y");
    let lines = edit_lines(
        &a.editor.scene,
        std::slice::from_ref(&y),
        &Edit::Number(0.5),
    );
    a.channels_list_run(lines);
    a.run(Command::Undo);
    assert!(!a.editor.history.redo.is_empty());
    drag(
        &mut a,
        &ChannelKey::new(id, "pos.X"),
        &[5.; 4],
        DragPhase::Cancel,
    );
    a.run(Command::Redo);
    assert!((read(&a, &y) - 0.5).abs() < 1e-12, "redo still works");
}

/// Astra review 2: with Auto Key on, a drag away and back to the start
/// leaves no key and no undo step.
#[test]
fn a_drag_back_to_the_start_records_nothing() {
    let (mut a, _ctx, id) = app();
    a.editor
        .set_auto_key(operandi_core::animation::AutoKey::All)
        .unwrap();
    let history = a.editor.history.clone();
    let scene = a.editor.scene.clone();
    drag(
        &mut a,
        &ChannelKey::new(id, "pos.X"),
        &[10., -10.],
        DragPhase::Stop,
    );
    assert!(a.editor.history == history, "no undo step");
    assert!(a.editor.scene == scene, "no key, no change");
}
