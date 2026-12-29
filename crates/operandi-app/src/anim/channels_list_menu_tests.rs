//! The Channels panel's row menu and keys (channels_list_menu.rs, CHL-62,
//! 65, 80..95): each entry's command lines, the greyed entries and their
//! reasons, undo, and the panel-scoped S / I / O keys.
use crate::anim::channels_list_menu::{Action, Entry, SECTIONS};
use crate::tests::{box_app, draw, key};
use crate::*;
use operandi_core::animation::ChannelKey;

fn app() -> (Operandi, u64) {
    crate::anim_switch::set_for_test(true);
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{id}"));
    (a, id)
}

fn k(id: u64, name: &str) -> Vec<ChannelKey> {
    vec![ChannelKey::new(id, name)]
}

/// Chooses `entry` for `row` as the menu would, and runs it.
fn choose(a: &mut Operandi, entry: Entry, row: &[ChannelKey]) {
    let targets = a.channels_menu_targets(row);
    assert_eq!(a.channels_menu_why(entry, &targets), None, "{entry:?}");
    let action = a.channels_menu_action(entry, &targets);
    a.channels_menu_run(action);
}

fn value(a: &Operandi, key: &ChannelKey) -> f64 {
    operandi_core::animation::read(&a.editor.scene, key).unwrap()
}

#[test]
fn the_menu_has_every_entry_once_in_spec_order() {
    let all: Vec<Entry> = SECTIONS.iter().flat_map(|s| s.iter().copied()).collect();
    assert_eq!(all.len(), 23);
    assert_eq!(all[0], Entry::Cut);
    assert_eq!(all[2], Entry::Paste);
    assert_eq!(SECTIONS[1][0].label(), "Graph Editor");
    // NG-178c: the node port entries follow Add Channel to Schematic.
    let last = SECTIONS.last().unwrap();
    assert_eq!(last[0], Entry::AddToSchematic);
    assert_eq!(last[1].label(), "Add Node Port In");
    assert_eq!(last[2].label(), "Add Node Port Out");
    for (i, e) in all.iter().enumerate() {
        assert!(!all[..i].contains(e), "{e:?} twice");
    }
}

#[test]
fn entries_that_cannot_apply_are_greyed_with_a_reason() {
    let (a, id) = app();
    let row = k(id, "pos.X");
    // CHL-63: Remove Key with no key here.
    assert!(a.channels_menu_why(Entry::RemoveKey, &row).is_some());
    assert!(a.channels_menu_why(Entry::AddKey, &row).is_none());
    assert!(
        a.channels_menu_why(Entry::Paste, &row).is_some(),
        "nothing copied"
    );
    assert!(
        a.channels_menu_why(Entry::NextKey, &row).is_some(),
        "no keys"
    );
    assert!(a.channels_menu_why(Entry::AddToChannelSet, &row).is_some());
    assert!(a.channels_menu_why(Entry::SelectInputItems, &row).is_some());
    assert!(a.channels_menu_why(Entry::Copy, &row).is_none());
}

#[test]
fn entries_act_on_the_selection_when_the_row_is_in_it() {
    let (mut a, id) = app();
    a.execute(&format!(
        "operandi.channel.select channels:{id}:pos.X,{id}:pos.Y"
    ));
    let both = a.channels_menu_targets(&k(id, "pos.X"));
    assert_eq!(both.len(), 2);
    // A row outside the selection acts alone.
    assert_eq!(a.channels_menu_targets(&k(id, "scl.Z")), k(id, "scl.Z"));
}

#[test]
fn copy_paste_and_cut_move_values_between_channels() {
    let (mut a, id) = app();
    let (x, y) = (ChannelKey::new(id, "pos.X"), ChannelKey::new(id, "pos.Y"));
    a.execute(&format!("transform.channel name:pos.X value:2 item:{id}"));
    choose(&mut a, Entry::Copy, &k(id, "pos.X"));
    a.execute(&format!("transform.channel name:pos.Y value:0 item:{id}"));
    // Copied by name: pasting on pos.Y finds no pos.Y copied, so in order.
    choose(&mut a, Entry::Paste, &k(id, "pos.Y"));
    assert_eq!(value(&a, &y), 2.);
    a.execute("app.undo");
    assert_eq!(value(&a, &y), 0.);
    // Cut: copies, then back to the default.
    choose(&mut a, Entry::Cut, &k(id, "pos.X"));
    assert_eq!(value(&a, &x), 0.);
    choose(&mut a, Entry::Paste, &k(id, "pos.Y"));
    assert_eq!(value(&a, &y), 2.);
}

#[test]
fn paste_only_goes_between_compatible_channels() {
    let (mut a, id) = app();
    a.execute(&format!("transform.channel name:rot.X value:0.5 item:{id}"));
    choose(&mut a, Entry::Copy, &k(id, "rot.X"));
    // An angle onto a distance changes nothing (CHL-80).
    let before = a.editor.scene.clone();
    a.execute(&format!("operandi.channel.paste channels:{id}:pos.X"));
    assert_eq!(a.editor.scene, before);
    a.execute(&format!("operandi.channel.paste channels:{id}:rot.Y"));
    assert_eq!(value(&a, &ChannelKey::new(id, "rot.Y")), 0.5);
}

#[test]
fn lock_refuses_value_edits_and_unlock_allows_them() {
    let (mut a, id) = app();
    let x = ChannelKey::new(id, "pos.X");
    choose(&mut a, Entry::LockToggle, &k(id, "pos.X"));
    assert!(a.editor.scene.is_channel_locked(&x));
    assert!(a.channels_menu_locked(&k(id, "pos.X")));
    let before = a.editor.scene.clone();
    a.execute(&format!("transform.channel name:pos.X value:3 item:{id}"));
    assert_eq!(a.editor.scene, before, "{}", a.status);
    // Cut and Remove All are value edits too.
    a.execute(&format!("operandi.key.reset channels:{id}:pos.X"));
    assert_eq!(a.editor.scene, before);
    // The other channels stay editable.
    a.execute(&format!("transform.channel name:pos.Y value:3 item:{id}"));
    assert_eq!(value(&a, &ChannelKey::new(id, "pos.Y")), 3.);
    // The same entry now unlocks; undo brings the lock back.
    choose(&mut a, Entry::LockToggle, &k(id, "pos.X"));
    assert!(!a.editor.scene.is_channel_locked(&x));
    a.execute(&format!("transform.channel name:pos.X value:3 item:{id}"));
    assert_eq!(value(&a, &x), 3.);
}

#[test]
fn add_key_and_remove_key_work_at_the_current_time() {
    let (mut a, id) = app();
    let x = ChannelKey::new(id, "pos.X");
    choose(&mut a, Entry::AddKey, &k(id, "pos.X"));
    assert!(a.editor.scene.animation.is_animated(&x));
    choose(&mut a, Entry::RemoveKey, &k(id, "pos.X"));
    assert!(!a.editor.scene.animation.is_animated(&x));
    a.execute("app.undo");
    assert!(a.editor.scene.animation.is_animated(&x));
}

#[test]
fn key_navigation_moves_the_current_time() {
    let (mut a, id) = app();
    let row = k(id, "pos.X");
    for f in [0, 10, 20] {
        a.execute(&format!("operandi.time.set frame:{f}"));
        a.execute(&format!("operandi.key.set channels:{id}:pos.X"));
    }
    let frame = |a: &Operandi| {
        operandi_core::animation::frames(a.editor.scene.time.rate, a.editor.key_time()).round()
            as i64
    };
    choose(&mut a, Entry::FirstKey, &row);
    assert_eq!(frame(&a), 0);
    choose(&mut a, Entry::NextKey, &row);
    assert_eq!(frame(&a), 10);
    choose(&mut a, Entry::LastKey, &row);
    assert_eq!(frame(&a), 20);
    choose(&mut a, Entry::PreviousKey, &row);
    assert_eq!(frame(&a), 10);
}

#[test]
fn remove_value_keeps_the_first_keys_value_and_remove_all_the_default() {
    let (mut a, id) = app();
    let x = ChannelKey::new(id, "pos.X");
    a.execute("operandi.time.set frame:0");
    a.execute(&format!("transform.channel name:pos.X value:1 item:{id}"));
    a.execute(&format!("operandi.key.set channels:{id}:pos.X"));
    a.execute("operandi.time.set frame:10");
    a.execute(&format!("transform.channel name:pos.X value:2 item:{id}"));
    a.execute(&format!("operandi.key.set channels:{id}:pos.X"));
    // CHL-88: at frame 10 the value is 2, the first key's is 1.
    choose(&mut a, Entry::RemoveValue, &k(id, "pos.X"));
    assert!(!a.editor.scene.animation.is_animated(&x));
    assert_eq!(value(&a, &x), 1.);
    a.execute("app.undo");
    assert!(a.editor.scene.animation.is_animated(&x));
    assert_eq!(value(&a, &x), 2.);
    // CHL-89: Remove All returns to the default.
    choose(&mut a, Entry::RemoveAll, &k(id, "pos.X"));
    assert!(!a.editor.scene.animation.is_animated(&x));
    assert_eq!(value(&a, &x), 0.);
}

#[test]
fn add_to_the_current_channel_set() {
    let (mut a, id) = app();
    a.execute(&format!("operandi.channelSet.create channels:{id}:pos.X"));
    choose(&mut a, Entry::AddToChannelSet, &k(id, "rot.Y"));
    let set = a.editor.scene.current_channel_set().unwrap();
    assert!(set.members.contains(&ChannelKey::new(id, "rot.Y")));
}

#[test]
fn select_input_and_output_items_follow_channel_links() {
    let (mut a, id) = app();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::Locator,
    ));
    let other = a.editor.scene.items.last().unwrap().id;
    a.execute(&format!(
        "operandi.rig.linkAdd driven:{id}:scl.Z driver:{other}:pos.X"
    ));
    choose(&mut a, Entry::SelectInputItems, &k(id, "scl.Z"));
    assert_eq!(a.editor.scene.selected_items(), vec![other]);
    choose(&mut a, Entry::SelectOutputItems, &k(other, "pos.X"));
    assert_eq!(a.editor.scene.selected_items(), vec![id]);
}

#[test]
fn add_channel_to_the_schematic_makes_a_page() {
    let (mut a, id) = app();
    choose(&mut a, Entry::AddToSchematic, &k(id, "pos.X"));
    assert!(a.schematic.open);
    assert_eq!(a.editor.scene.animation.rig.workspaces.len(), 1);
}

#[test]
fn graph_editor_and_groups_open_as_palettes() {
    let (mut a, id) = app();
    let row = k(id, "pos.X");
    choose(&mut a, Entry::Groups, &row);
    choose(&mut a, Entry::GraphEditor, &row);
    choose(&mut a, Entry::ChannelLinks, &row);
    assert!(a.links.open);
    // Channel Links is a toggle: choosing it again keeps it open.
    choose(&mut a, Entry::ChannelLinks, &row);
    assert!(a.links.open);
}

#[test]
fn the_menu_acts_for_a_whole_merged_row() {
    let (a, id) = app();
    let both = vec![ChannelKey::new(id, "pos.X"), ChannelKey::new(id, "pos.Y")];
    assert!(matches!(
        a.channels_menu_action(Entry::AddKey, &both),
        Action::Lines(l) if l[0].ends_with(&format!("{id}:pos.X,{id}:pos.Y"))
    ));
}

// ---- keys (CHL-62, 65)

const SIZE: Vec2 = vec2(1440., 900.);

/// The app after a few frames with the Channels panel open as a palette,
/// and a point inside it.
fn drawn() -> (Operandi, Context, u64, Pos2) {
    let (mut a, id) = app();
    a.execute("operandi.panel.popover panel:channels");
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    let (_, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(Id::new("channels-list-key-rects")))
        .expect("the Channels panel was drawn");
    (a, ctx, id, rects[0].center())
}

fn press(a: &mut Operandi, ctx: &Context, at: Pos2, k: Key) {
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at), key(k)]);
    let release = Event::Key {
        key: k,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let _ = draw(a, ctx, SIZE, vec![release]);
}

#[test]
fn s_over_the_panel_keys_the_selected_channels_in_any_mode() {
    for mode in [Mode::Vertex, Mode::Item] {
        let (mut a, ctx, id, at) = drawn();
        a.run(Command::Mode(mode));
        a.execute(&format!("operandi.channel.select channels:{id}:pos.X"));
        press(&mut a, &ctx, at, Key::S);
        assert!(
            a.editor
                .scene
                .animation
                .is_animated(&ChannelKey::new(id, "pos.X")),
            "{mode:?}: {}",
            a.status
        );
    }
}

#[test]
fn i_and_o_over_the_panel_select_linked_items() {
    let (mut a, ctx, id, at) = drawn();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::Locator,
    ));
    let other = a.editor.scene.items.last().unwrap().id;
    a.execute(&format!(
        "operandi.rig.linkAdd driven:{id}:scl.Z driver:{other}:pos.X"
    ));
    a.execute(&format!("operandi.channel.select channels:{id}:scl.Z"));
    press(&mut a, &ctx, at, Key::I);
    assert_eq!(a.editor.scene.selected_items(), vec![other], "{}", a.status);
    a.execute(&format!("operandi.channel.select channels:{other}:pos.X"));
    press(&mut a, &ctx, at, Key::O);
    assert_eq!(a.editor.scene.selected_items(), vec![id], "{}", a.status);
}

#[test]
fn the_panel_keys_never_clash_with_app_wide_keys() {
    use crate::input_devices::{
        input,
        keymap::{Panel, default_extra_keys},
    };
    let extras = default_extra_keys();
    let rows = input::default_bindings();
    for chord in ["S", "I", "O"] {
        let b = extras
            .iter()
            .find(|b| b.chord == chord && b.scope.panel == Panel::ChannelsList)
            .unwrap_or_else(|| panic!("a Channels panel {chord}"));
        assert!(
            crate::input_map_editor::clashes_with(&rows, &extras, b).is_empty(),
            "{chord}"
        );
    }
    assert!(crate::input_map_editor::warnings(&rows, &extras).is_empty());
}

#[test]
fn a_locked_row_is_greyed_in_the_value_cell() {
    let (mut a, id) = app();
    let x = ChannelKey::new(id, "pos.X");
    assert_eq!(
        crate::anim::channel_value_editors::refusal(&a.editor.scene, &x),
        None
    );
    choose(&mut a, Entry::LockToggle, &k(id, "pos.X"));
    assert!(crate::anim::channel_value_editors::refusal(&a.editor.scene, &x).is_some());
}

/// NG-178c: Add Node Port In maps the clicked row's channel on its item's
/// node as the node's + IN does, in one undo step; then In is greyed with
/// the map command's own reason (NG-17b).
#[test]
fn ng178c_add_node_port_in_maps_the_rows_channel_on_its_node() {
    use operandi_core::rigging::rig_node_maps::map_of;
    let (mut a, id) = app();
    let row = k(id, "pos.X");
    assert_eq!(a.channels_menu_why(Entry::AddKey, &row), None);
    assert_eq!(a.node_port_why(&row, true), None);
    let action = a.channels_menu_action(Entry::AddNodePortIn, &row);
    assert_eq!(
        action,
        Action::Lines(vec![format!(
            "operandi.graph.map node:item:{id} channel:pos.X as:input"
        )])
    );
    a.channels_menu_run(action);
    let inputs = |a: &Operandi| {
        map_of(&a.editor.scene, id)
            .map(|m| m.inputs.clone())
            .unwrap_or_default()
    };
    assert_eq!(inputs(&a), ["pos.X"], "{}", a.status);
    let why = a.node_port_why(&row, true).expect("greyed once mapped");
    assert!(why.contains("already mapped"), "{why}");
    // One undo step takes it back.
    a.run(Command::Undo);
    assert!(inputs(&a).is_empty());
    assert_eq!(a.node_port_why(&row, true), None);
}

/// NG-178c: the entries act on the clicked row even when other channels
/// are selected, map a composed row as its group (NG-17d), and are greyed
/// for a shader layer's settings.
#[test]
fn ng178c_node_port_entries_follow_the_row_clicked() {
    use crate::form::node_ports::port_target;
    let (mut a, id) = app();
    a.execute(&format!("operandi.channel.select channels:{id}:rot.Y"));
    let row = k(id, "pos.X");
    let action = a.channels_menu_action(Entry::AddNodePortOut, &row);
    assert_eq!(
        action,
        Action::Lines(vec![format!(
            "operandi.graph.map node:item:{id} channel:pos.X as:output"
        )])
    );
    let composed: Vec<ChannelKey> = ["pos.X", "pos.Y", "pos.Z"]
        .iter()
        .map(|c| ChannelKey::new(id, c))
        .collect();
    assert_eq!(port_target(&composed), Some((id, "pos".into())));
    let mixed = vec![ChannelKey::new(id, "pos.X"), ChannelKey::new(id, "rot.Y")];
    assert_eq!(port_target(&mixed), None);
    let layer = vec![ChannelKey::layer(3, "color")];
    assert!(a.node_port_why(&layer, true).is_some());
}
