//! The Channels panel (channels_list_ui.rs): the selected items' channels
//! on the shared tree list, row clicks selecting channels, folding, the
//! value field editing as one undo step.
use crate::anim::channels_list_ui::{RowFor, listed_channels};
use crate::panel_registry::{Category, PanelKind, REGISTRY};
use crate::tests::box_app;
use crate::tree_list::{ClickHow, TreeEvent};
use crate::*;
use operandi_core::animation::ChannelKey;

const SIZE: Vec2 = vec2(420., 900.);

/// Draws only the panel, as its palette window would.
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

fn row_of(a: &Operandi, want: &RowFor) -> u32 {
    a.channels_list
        .rows
        .iter()
        .position(|r| r == want)
        .unwrap_or_else(|| panic!("{want:?} in {:?}", a.channels_list.rows)) as u32
}

#[test]
fn registered_under_data_lists_with_the_tree_list_shape() {
    let t = REGISTRY
        .iter()
        .find(|t| t.kind == PanelKind::Channels)
        .unwrap();
    assert_eq!(t.name, "Channels");
    assert_eq!(t.category, Category::DataLists);
    assert!(
        crate::palettes::SHIPPED
            .iter()
            .any(|(name, text)| name.contains("channels") && text.contains("\"Channels\"")),
        "Layout > Palettes opens it as a floating window"
    );
}

#[test]
fn lists_the_selected_items_channels_transforms_first() {
    let (a, _, id) = app();
    let names = listed_channels(&a.editor.scene, id);
    assert_eq!(names.first().map(String::as_str), Some("pos.X"));
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "no channel twice: {names:?}");
    // The panel (CHL-140): the item's node, the three greyed add rows, the
    // Position node with its Transform matrix, then its channels.
    let rows = &a.channels_list.rows;
    assert_eq!(rows[0], RowFor::Item(id));
    assert_eq!(rows[1], RowFor::AddTransform(id, "pos"));
    assert_eq!(rows[3], RowFor::AddTransform(id, "scl"));
    assert_eq!(rows[4], RowFor::Transform(id, "pos"));
    assert!(matches!(
        rows[5],
        RowFor::Computed {
            label: "Transform",
            ..
        }
    ));
    assert_eq!(rows[6], RowFor::Channel(vec![ChannelKey::new(id, "pos.X")]));
    // Every listed channel has its row (CHL-140); the type group closes
    // with "(add user channel)" (CHL-144).
    for n in &names {
        assert!(
            rows.contains(&RowFor::Channel(vec![ChannelKey::new(id, n)])),
            "{n}"
        );
    }
    assert!(rows.contains(&RowFor::TypeGroup(id)));
    assert_eq!(rows.last(), Some(&RowFor::AddUser(id)));
    assert!(!rows[..4].iter().any(|r| matches!(r, RowFor::AddUser(_))));
    assert_eq!(
        crate::anim::channels_list_ui::display_name(&a.editor.scene, &ChannelKey::new(id, "rot.Y")),
        "Rotation Y"
    );
}

#[test]
fn nothing_selected_shows_an_empty_list() {
    let (mut a, ctx, _) = app();
    a.editor.scene.selection.item = None;
    a.editor.scene.selection.also.clear();
    frame(&mut a, &ctx);
    assert!(
        a.channels_list.rows.is_empty(),
        "{:?}",
        a.channels_list.rows
    );
}

#[test]
fn clicking_names_selects_channels_with_no_undo_step() {
    let (mut a, ctx, id) = app();
    let steps = a.editor.history.undo.len();
    let rot = ChannelKey::new(id, "rot.Y");
    let pos = ChannelKey::new(id, "pos.X");
    let key = row_of(&a, &RowFor::Channel(vec![rot.clone()]));
    for l in a.channels_list_event(TreeEvent::Click {
        key,
        how: ClickHow::Only,
    }) {
        a.execute(&l);
    }
    let sel = &a.editor.anim.selected_channels;
    assert!(sel.contains(&rot) && sel.len() == 1, "{sel:?}");
    // Cmd/Ctrl adds another (UIC-32).
    let key = row_of(&a, &RowFor::Channel(vec![pos.clone()]));
    for l in a.channels_list_event(TreeEvent::Click {
        key,
        how: ClickHow::Toggle,
    }) {
        a.execute(&l);
    }
    assert_eq!(a.editor.anim.selected_channels.len(), 2);
    assert_eq!(
        a.editor.history.undo.len(),
        steps,
        "selection is no undo step"
    );
    // The item's row selects all its channels.
    frame(&mut a, &ctx);
    for l in a.channels_list_event(TreeEvent::Click {
        key: 0,
        how: ClickHow::Only,
    }) {
        a.execute(&l);
    }
    let channel_rows = a
        .channels_list
        .rows
        .iter()
        .filter(|r| matches!(r, RowFor::Channel(_)))
        .count();
    assert_eq!(a.editor.anim.selected_channels.len(), channel_rows);
}

#[test]
fn the_items_triangle_folds_its_channels_away() {
    let (mut a, ctx, id) = app();
    let _ = a.channels_list_event(TreeEvent::Disclosure {
        key: 0,
        subtree: false,
    });
    frame(&mut a, &ctx);
    assert_eq!(a.channels_list.rows, vec![RowFor::Item(id)]);
    let _ = a.channels_list_event(TreeEvent::Disclosure {
        key: 0,
        subtree: false,
    });
    frame(&mut a, &ctx);
    assert!(a.channels_list.rows.len() > 1);
}

#[test]
fn title_case_reads_internal_names() {
    use crate::anim::channels_list_ui::title_case;
    assert_eq!(title_case("drawSize"), "Draw Size");
    assert_eq!(title_case("pivot.X"), "Pivot X");
}

#[test]
fn header_toggles_and_merged_rows() {
    let (mut a, ctx, id) = app();
    // A second item, both selected.
    a.run(Command::NewMesh);
    let other = a.editor.scene.active().unwrap().id;
    assert_ne!(other, id, "{}", a.status);
    a.editor.scene.selection.also = vec![id].into();
    let o = &mut a.channels_list.options;
    o.transforms = false;
    frame(&mut a, &ctx);
    assert!(
        !a.channels_list
            .rows
            .iter()
            .any(|r| matches!(r, RowFor::Transform(..))),
        "CHL-15 hides transforms"
    );
    a.channels_list.options.transforms = true;
    a.channels_list.options.merged = true;
    frame(&mut a, &ctx);
    let both = a.channels_list.rows.iter().find_map(|r| match r {
        RowFor::Channel(ks) if ks[0].channel == "pos.X" => Some(ks.len()),
        _ => None,
    });
    assert_eq!(both, Some(2), "merged: one row for both items (CHL-30)");
    let items = a
        .channels_list
        .rows
        .iter()
        .filter(|r| matches!(r, RowFor::Item(_)))
        .count();
    assert_eq!(items, 1);
    // Animated Only with nothing animated: no channel rows (CHL-14).
    a.channels_list.options.animated_only = true;
    frame(&mut a, &ctx);
    assert!(
        !a.channels_list
            .rows
            .iter()
            .any(|r| matches!(r, RowFor::Channel(_)))
    );
}

#[test]
fn lock_keeps_the_list_and_load_adds_the_selection() {
    let (mut a, ctx, id) = app();
    a.channels_list_lock(true, false);
    a.editor.scene.selection.item = None;
    a.editor.scene.selection.also.clear();
    frame(&mut a, &ctx);
    assert_eq!(a.channels_list.rows[0], RowFor::Item(id), "CHL-11");
    a.channels_list_lock(false, false);
    frame(&mut a, &ctx);
    assert!(
        a.channels_list.rows.is_empty(),
        "unlocked follows the selection"
    );
}

#[test]
fn a_value_set_from_its_row_is_one_undo_step() {
    let (mut a, _, id) = app();
    let k = ChannelKey::new(id, "pos.X");
    let steps = a.editor.history.undo.len();
    let line = crate::anim::channel_row::set_line(&a.editor.scene, &k, 1.5);
    a.execute(&line);
    let read = |a: &Operandi| operandi_core::animation::read(&a.editor.scene, &k);
    assert_eq!(read(&a), Some(1.5), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert_eq!(read(&a), Some(0.));
}

#[test]
fn columns_follow_the_reference_order() {
    // Jason 2026-12-11: the reference's order, Name, Value, S, Source,
    // Haul (CHL-40, CHL-170) in this panel.
    let spec = crate::anim::channels_list_ui::spec();
    spec.check_shape().unwrap();
    let words: Vec<String> = spec
        .columns
        .iter()
        .map(|c| format!("{:?}", c.heading))
        .collect();
    assert_eq!(
        words,
        [
            "Word(\"Name\")",
            "Word(\"Value\")",
            "Word(\"S\")",
            "Word(\"Source\")",
            "Word(\"Haul\")"
        ]
    );
}

#[test]
fn a_light_click_keys_but_never_removes_a_key() {
    use crate::anim::channels_list_ui::{light_click_lines, source};
    let (mut a, _, id) = app();
    let k = ChannelKey::new(id, "pos.X");
    let at = a.editor.key_time();
    assert_eq!(source(&a.editor.scene, at, &k), "");
    let lines = light_click_lines(&a.editor.scene, at, std::slice::from_ref(&k));
    assert_eq!(lines.len(), 2, "select, then key: {lines:?}");
    for l in &lines {
        a.execute(l);
    }
    assert!(a.editor.anim.selected_channels.contains(&k), "CHL-61a");
    let state = operandi_core::channel_state::state(&a.editor.scene, &k, at);
    assert_eq!(
        state,
        operandi_core::channel_state::ChannelState::Key,
        "{}",
        a.status
    );
    assert_eq!(source(&a.editor.scene, at, &k), "keys");
    // A second click only selects: the key stays (CHL-61).
    let lines = light_click_lines(&a.editor.scene, at, std::slice::from_ref(&k));
    assert_eq!(lines.len(), 1, "{lines:?}");
}
