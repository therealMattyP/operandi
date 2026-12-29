//! The Haul column's scene-backed assignments and the Channel Haul tool
//! slot (FreeHaul stage 1): assign runs the command and turns the tool on,
//! Clear This / Clear All, the mixed and implicit marks, C and Q, and the
//! Tool Properties rows.
use crate::anim::channel_haul_ui::slot_text;
use crate::anim::channels_list_haul::{CellMark, HaulAsk, cell_mark, shown_items};
use crate::input_devices::keymap::{Here, KeyMap, Panel};
use crate::tests::box_app;
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::haul::{Axis, Button, Slot};

const MIDDLE_UP: Slot = Slot {
    button: Button::Middle,
    axis: Axis::Up,
};

fn app() -> (Operandi, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{id}"));
    (a, id)
}

/// Runs what a Haul cell asked, like the panel does.
fn ask(a: &mut Operandi, keys: &[ChannelKey], ask: HaulAsk) {
    let lines = a.channels_list_haul(keys, ask);
    a.channels_list_run(lines);
}

#[test]
fn an_assignment_drag_sets_it_selects_and_turns_the_tool_on() {
    let (mut a, id) = app();
    let k = ChannelKey::new(id, "pos.X");
    assert!(a.editor.session.channel_haul.is_none());
    let steps = a.editor.history.undo.len();
    ask(&mut a, std::slice::from_ref(&k), HaulAsk::Assign(MIDDLE_UP));
    assert_eq!(a.editor.scene.animation.hauls.get(&k), Some(&MIDDLE_UP));
    assert!(a.editor.anim.selected_channels.contains(&k), "CHL-183");
    assert!(a.editor.session.channel_haul.is_some(), "tool on");
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one undo step");
    // With the tool already on, another drag leaves it on.
    ask(
        &mut a,
        std::slice::from_ref(&k),
        HaulAsk::Assign(Slot::IMPLICIT),
    );
    assert!(a.editor.session.channel_haul.is_some());
    assert_eq!(a.editor.scene.haul_slot(&k), Slot::IMPLICIT);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.haul_slot(&k), MIDDLE_UP);
}

#[test]
fn clear_this_and_clear_all_run_the_clear_command() {
    let (mut a, id) = app();
    let x = ChannelKey::new(id, "pos.X");
    let y = ChannelKey::new(id, "pos.Y");
    ask(&mut a, std::slice::from_ref(&x), HaulAsk::Assign(MIDDLE_UP));
    ask(&mut a, std::slice::from_ref(&y), HaulAsk::Assign(MIDDLE_UP));
    ask(&mut a, std::slice::from_ref(&x), HaulAsk::ClearThis);
    assert!(!a.editor.scene.animation.hauls.contains_key(&x));
    assert!(a.editor.scene.animation.hauls.contains_key(&y));
    // Clear All reaches the items the panel shows (OH-Q9): fake the rows.
    a.channels_list.rows = vec![crate::anim::channels_list_rows::RowFor::Channel(vec![
        y.clone(),
    ])];
    assert_eq!(shown_items(&a.channels_list.rows).len(), 1);
    ask(&mut a, &[], HaulAsk::ClearAll);
    assert!(a.editor.scene.animation.hauls.is_empty(), "CHL-184");
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.animation.hauls.len(), 1, "one step");
}

#[test]
fn the_cell_shows_implicit_explicit_and_mixed_marks() {
    let (mut a, id) = app();
    let x = ChannelKey::new(id, "pos.X");
    let y = ChannelKey::new(id, "pos.Y");
    let scene = |a: &Operandi| a.editor.scene.clone();
    // Not selected, nothing assigned: blank. Selected: the implicit one.
    assert_eq!(
        cell_mark(&scene(&a), std::slice::from_ref(&x), false),
        CellMark::Empty
    );
    assert_eq!(
        cell_mark(&scene(&a), std::slice::from_ref(&x), true),
        CellMark::One(Slot::IMPLICIT)
    );
    // An explicit assignment shows with or without the selection and the
    // implicit one never overwrites it.
    ask(&mut a, std::slice::from_ref(&x), HaulAsk::Assign(MIDDLE_UP));
    assert_eq!(
        cell_mark(&scene(&a), std::slice::from_ref(&x), false),
        CellMark::One(MIDDLE_UP)
    );
    assert_eq!(
        cell_mark(&scene(&a), std::slice::from_ref(&x), true),
        CellMark::One(MIDDLE_UP)
    );
    // A merged row whose channels disagree is mixed, not the first found.
    assert_eq!(
        cell_mark(&scene(&a), &[x.clone(), y.clone()], true),
        CellMark::Mixed
    );
    assert_eq!(
        cell_mark(&scene(&a), &[y.clone(), x.clone()], false),
        CellMark::Mixed
    );
    ask(&mut a, &[x.clone(), y.clone()], HaulAsk::Assign(MIDDLE_UP));
    assert_eq!(
        cell_mark(&scene(&a), &[x, y], false),
        CellMark::One(MIDDLE_UP)
    );
}

#[test]
fn the_tool_toggles_drops_and_is_replaced() {
    let (mut a, _) = app();
    a.execute("Channel Haul");
    assert!(a.editor.session.channel_haul.is_some());
    assert_eq!(a.editor.session.open_task_slots(), 1);
    assert_eq!(a.tool_properties_title(), "Channel Haul");
    // Its own button toggles it off.
    a.execute("Channel Haul");
    assert!(a.editor.session.channel_haul.is_none());
    // `tool.set channel.haul on` is the same tool.
    a.execute("tool.set channel.haul on");
    assert!(a.editor.session.channel_haul.is_some());
    // Q drops it (UIC-66).
    a.run(Command::Drop);
    assert!(a.editor.session.channel_haul.is_none());
    // Another tool replaces it, and it replaces another tool.
    a.execute("Channel Haul");
    a.activate(Tool::Box);
    assert!(a.editor.session.channel_haul.is_none());
    assert!(a.editor.session.live.is_some());
    a.execute("Channel Haul");
    assert!(a.editor.session.channel_haul.is_some());
    assert!(a.editor.session.live.is_none());
    assert_eq!(a.editor.session.open_task_slots(), 1);
    a.run(Command::Cancel);
    assert!(a.editor.session.channel_haul.is_none(), "Esc drops it");
}

#[test]
fn c_over_a_view_toggles_channel_haul() {
    let map = KeyMap::factory();
    let runs = |panel: Panel, mode: Mode| -> Vec<String> {
        let at = Here {
            panel,
            mode,
            live: false,
            tool: None,
            region: None,
        };
        map.resolve(|b| b.chord == "C" && b.scope.applies(&at))
            .into_iter()
            .map(|b| b.command.clone())
            .collect()
    };
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        assert_eq!(runs(Panel::View, mode), ["Channel Haul"], "{mode:?}");
    }
    // The Render window's C stays Compare there.
    assert!(!runs(Panel::RenderWindow, Mode::Item).contains(&"Channel Haul".to_string()));
}

#[test]
fn tool_properties_lists_what_a_drag_would_haul() {
    let (mut a, id) = app();
    let x = ChannelKey::new(id, "pos.X");
    let y = ChannelKey::new(id, "pos.Y");
    ask(&mut a, std::slice::from_ref(&x), HaulAsk::Assign(MIDDLE_UP));
    // Selected channel Y has none of its own: implicit. X's explicit
    // assignment counts because its item is selected.
    a.editor.anim.selected_channels.clear();
    a.editor.anim.selected_channels.insert(y.clone());
    let rows = a.channel_haul_rows();
    assert_eq!(
        rows.iter()
            .map(|r| (r.key.clone(), r.slot))
            .collect::<Vec<_>>(),
        vec![(x, MIDDLE_UP), (y, Slot::IMPLICIT)]
    );
    assert!(rows[0].name.contains("Position X"), "{}", rows[0].name);
    assert_eq!(slot_text(MIDDLE_UP), "Middle button, up and down");
    assert_eq!(slot_text(Slot::IMPLICIT), "Left button, sideways");
}

/// UIC-326 (Jason 2026-12-14): a channel row's haul menu entry assigns,
/// and its own ticked entry clears.
#[test]
fn the_haul_menu_assigns_and_its_ticked_entry_clears() {
    use crate::anim::channels_list_haul::channel_menu_pick;
    let one = CellMark::One(MIDDLE_UP);
    assert_eq!(
        channel_menu_pick(one, true, Slot::IMPLICIT),
        HaulAsk::Assign(Slot::IMPLICIT)
    );
    assert_eq!(channel_menu_pick(one, true, MIDDLE_UP), HaulAsk::ClearThis);
    // The implicit mark isn't the row's own: picking it makes it so.
    assert_eq!(
        channel_menu_pick(CellMark::One(Slot::IMPLICIT), false, Slot::IMPLICIT),
        HaulAsk::Assign(Slot::IMPLICIT)
    );
    assert_eq!(
        channel_menu_pick(CellMark::Mixed, true, MIDDLE_UP),
        HaulAsk::Assign(MIDDLE_UP)
    );
}

#[test]
fn c_opens_the_haul_panel_at_the_views_bottom_and_turning_off_closes_it() {
    // Jason 2026-12-16: C shows the hauled channels in a panel centred at
    // the bottom of the 3D view, and the status line names the tool.
    let (mut a, _) = app();
    a.viewport_rect = Rect::from_min_size(pos2(100., 50.), vec2(800., 600.));
    a.execute("Channel Haul");
    let m = a.mini_properties.expect("the panel opened");
    assert!(m.by_haul);
    let width = crate::tools::mini_properties::width(&a);
    let right = m.at.x - crate::tools::mini_properties::OFFSET;
    assert!((right - width / 2. - 500.).abs() < 0.5, "centred: {right}");
    assert!(m.at.y < 650. + crate::tools::mini_properties::OFFSET);
    assert!(a.mini_shows_tool(), "it shows the tool's rows");
    assert_eq!(a.status, "Channel Haul [Snap: OFF]");
    a.run(Command::Drop);
    a.channel_haul_panel_frame();
    assert!(a.mini_properties.is_none(), "closes with the tool");
    assert!(!a.status.starts_with("Channel Haul ["), "{}", a.status);
}

#[test]
fn the_haul_panel_is_narrower_and_see_through_by_preference() {
    // Jason 2026-12-16: about 30% narrower than Mini Properties, 60%
    // opaque by default, the opacity a preference.
    use crate::tools::mini_properties::{WIDTH, width};
    let (mut a, _) = app();
    a.mini_properties = Some(crate::tools::mini_properties::MiniProperties {
        at: Pos2::ZERO,
        moved: Vec2::ZERO,
        top_left: None,
        by_haul: false,
    });
    assert_eq!(width(&a), WIDTH);
    let solid = a.mini_properties_fill();
    a.mini_properties = None;
    a.execute("Channel Haul");
    assert!((width(&a) - WIDTH * 0.7).abs() < 0.5, "{}", width(&a));
    let see = a.mini_properties_fill();
    assert!(see.a() < solid.a(), "{see:?} vs {solid:?}");
    assert_eq!(a.handle_preferences.haul_panel_opacity, 60);
    a.handle_preferences.haul_panel_opacity = 100;
    assert_eq!(a.mini_properties_fill(), solid);
}

#[test]
fn a_space_opened_mini_properties_stays_when_channel_haul_turns_off() {
    let (mut a, _) = app();
    a.execute(crate::tools::mini_properties::SPACE_LINE);
    assert!(a.floating_props_shown());
    a.execute("Channel Haul");
    assert!(a.mini_properties.is_none(), "one panel, not two");
    a.run(Command::Drop);
    a.channel_haul_panel_frame();
    assert!(a.floating_props_shown(), "UIC-66: only Space closes it");
}

#[test]
fn space_closes_the_haul_panel_first() {
    let (mut a, _) = app();
    a.execute("Channel Haul");
    assert!(a.mini_properties.is_some_and(|m| m.by_haul));
    a.execute(crate::tools::mini_properties::SPACE_LINE);
    assert!(a.mini_properties.is_none());
    assert!(!a.floating_props_shown());
    a.execute(crate::tools::mini_properties::SPACE_LINE);
    assert!(a.floating_props_shown(), "then the floating panel");
}

#[test]
fn the_haul_panel_lists_hauled_channels_and_a_typed_value_is_one_step() {
    // The rows' values are the Channels panel's (one setValues line).
    let (mut a, id) = app();
    let k = ChannelKey::new(id, "pos.X");
    ask(&mut a, std::slice::from_ref(&k), HaulAsk::Assign(MIDDLE_UP));
    let rows = a.channel_haul_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, k);
    let steps = a.editor.history.undo.len();
    let v = crate::anim::channels_list_values::parse_number(&a.editor.scene, &k, "0.25").unwrap();
    let line = operandi_core::channel_set_values::line(&[(k.clone(), v)], a.editor.key_time());
    a.channels_list_run(vec![line]);
    assert_eq!(
        operandi_core::animation::read(&a.editor.scene, &k),
        Some(0.25)
    );
    assert_eq!(a.editor.history.undo.len(), steps + 1);
}

#[test]
fn the_haul_panel_reopens_where_it_was_left_and_tracks_edits() {
    // CC-41: it remembers its place; CC-42: values count as edited from
    // when the panel first listed them, until the tool turns off.
    let ctx = Context::default();
    theme::install(&ctx);
    let (mut a, id) = app();
    let k = ChannelKey::new(id, "pos.X");
    a.editor.select_channels(std::slice::from_ref(&k), false);
    a.execute("Channel Haul");
    let mut m = a.mini_properties.expect("open");
    m.moved = vec2(-40., -30.);
    a.mini_properties = Some(m);
    for _ in 0..2 {
        let _ = crate::tests::draw(&mut a, &ctx, vec2(1400., 900.), vec![]);
    }
    assert_eq!(a.haul_panel_starts.get(&k), Some(&0.), "start noted");
    assert_eq!(
        a.channel_haul_rows()[0].name,
        "Position X",
        "one channel: no item"
    );
    a.run(Command::Drop);
    a.channel_haul_panel_frame();
    assert!(a.mini_properties.is_none());
    assert!(a.haul_panel_starts.is_empty(), "edits reset with the tool");
    a.execute("Channel Haul");
    assert_eq!(a.mini_properties.map(|m| m.moved), Some(vec2(-40., -30.)));
}
