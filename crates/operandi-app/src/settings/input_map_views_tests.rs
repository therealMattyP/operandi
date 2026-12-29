//! The Input Map's views and filters (G10, IM-31, IM-36).
use crate::input_devices::keymap::{Binding, KeyMap, Panel, Scope};
use crate::settings::input_map_views::{self, Chips, View};
use crate::*;

#[test]
fn chips_let_through_exactly_their_modifiers() {
    let shift = Chips {
        shift: true,
        ..Chips::default()
    };
    assert!(Chips::default().pass("Shift+X"));
    assert!(Chips::default().pass(""));
    assert!(shift.pass("Shift+X"));
    assert!(!shift.pass("X"));
    assert!(!shift.pass("Ctrl+Shift+X"), "exactly, not at least");
    assert!(!shift.pass(""), "no key, no match");
    let ctrl_alt = Chips {
        ctrl: true,
        alt: true,
        ..Chips::default()
    };
    assert!(ctrl_alt.pass("Ctrl+Alt+K"));
    assert!(!ctrl_alt.pass("Alt+K"));
}

#[test]
fn by_key_groups_every_command_of_a_key_and_lists_unmapped_keys() {
    let keymap = KeyMap::factory();
    let rows = input_map_views::key_rows(&keymap, "", None, Chips::default(), false, str::to_owned);
    let l = rows.iter().find(|r| r.chord == "L").expect("L is bound");
    let commands: Vec<&str> = l.bindings.iter().map(|b| b.command.as_str()).collect();
    assert!(commands.contains(&"Loop"), "{commands:?}");
    assert!(commands.contains(&"Add Locator"), "{commands:?}");
    // Every key shows once.
    for row in &rows {
        assert_eq!(
            rows.iter()
                .filter(|r| input::same_chord(&r.chord, &row.chord))
                .count(),
            1,
            "{}",
            row.chord
        );
    }
    // A search for a command keeps only its keys.
    let found = input_map_views::key_rows(
        &keymap,
        "add locator",
        None,
        Chips::default(),
        false,
        str::to_owned,
    );
    assert!(
        found
            .iter()
            .all(|r| r.bindings.iter().all(|b| b.command == "Add Locator"))
    );
    // Unmapped keys with the chips' modifiers.
    let ctrl_alt_shift = Chips {
        ctrl: true,
        alt: true,
        shift: true,
        ..Chips::default()
    };
    let unmapped =
        input_map_views::key_rows(&keymap, "", None, ctrl_alt_shift, true, str::to_owned);
    assert!(
        unmapped
            .iter()
            .any(|r| r.bindings.is_empty() && r.chord == "Ctrl+Alt+Shift+K"),
        "Ctrl+Alt+Shift+K runs nothing in the factory map"
    );
    assert!(unmapped.iter().all(|r| ctrl_alt_shift.pass(&r.chord)));
}

#[test]
fn the_mode_filter_keeps_keys_that_work_in_that_mode() {
    let keymap = KeyMap::factory();
    let items = input_map_views::key_rows(
        &keymap,
        "",
        Some(operandi_core::Mode::Item),
        Chips::default(),
        false,
        str::to_owned,
    );
    assert!(
        items.iter().flat_map(|r| &r.bindings).all(|b| b
            .scope
            .when
            .has(operandi_core::Mode::Item, false)
            || b.scope.when.has(operandi_core::Mode::Item, true))
    );
    assert!(
        !items
            .iter()
            .flat_map(|r| &r.bindings)
            .any(|b| b.command == "Loop")
    );
}

#[test]
fn reassign_as_global_moves_a_panel_key_and_replaces_what_it_clashes_with() {
    let mut rows = input::default_bindings();
    let mut extras = vec![
        // Anywhere already: Freeze on Ctrl+Alt+Shift+K.
        Binding {
            chord: "Ctrl+Alt+Shift+K".into(),
            command: "Freeze".into(),
            scope: Scope::default(),
        },
        // Over the Items list: Unhide on the same key.
        Binding {
            chord: "Ctrl+Alt+Shift+K".into(),
            command: "Unhide".into(),
            scope: Scope {
                panel: Panel::ItemsList,
                ..Scope::default()
            },
        },
    ];
    let replaced = input_map_views::reassign_as_global(&mut rows, &mut extras, 1);
    assert_eq!(replaced, ["Freeze"]);
    assert_eq!(extras.len(), 1);
    assert_eq!(extras[0].command, "Unhide");
    assert_eq!(extras[0].scope.panel, Panel::Any);
    // A key with nothing app-wide on its chord just moves.
    let mut extras = vec![Binding {
        chord: "Ctrl+Alt+Shift+J".into(),
        command: "Unhide".into(),
        scope: Scope {
            panel: Panel::View,
            ..Scope::default()
        },
    }];
    assert!(input_map_views::reassign_as_global(&mut rows, &mut extras, 0).is_empty());
    assert_eq!(extras[0].scope.panel, Panel::Any);
}

#[test]
fn the_editor_switches_views_and_reassigns_without_saving() {
    let mut a = Operandi::empty();
    a.open_input_map();
    a.input_map_ui.view = View::ByKey;
    let before = a.global_keys.clone();
    let index = a
        .input_map_ui
        .extra_keys_draft
        .iter()
        .position(|b| b.command == "Add Locator" && b.scope.panel == Panel::ItemsList)
        .expect("the factory Items list L");
    a.input_map_reassign_global(index);
    assert!(a.status.contains("now works anywhere"), "{}", a.status);
    // L anywhere would clash with Loop's L only where both are as
    // specific; Loop's row is scoped to its modes, so it stays unless
    // they tie.
    assert_eq!(a.global_keys, before, "not saved");
}
