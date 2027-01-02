//! Extra keys in the Input Map (IM-32..35): the Add Key form, the words
//! for a scope, what a key already does, saving and loading.
use crate::input_devices::keymap::{Panel, default_extra_keys};
use crate::settings::input_map_editor::clashes_with;
use crate::settings::input_map_extra_keys::{NewKey, ToolState, already_does, scope_words};
use crate::tests::{draw, pointer};
use crate::*;
use egui::accesskit::{self, Role};
use operandi_core::Mode;

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<accesskit::Node> {
    draw(a, ctx, vec2(1440., 1000.), events)
        .platform_output
        .accesskit_update
        .expect("AccessKit enabled")
        .nodes
        .into_iter()
        .map(|(_, n)| n)
        .collect()
}

/// Clicks the first enabled button labelled `label`.
fn click(a: &mut Operandi, ctx: &Context, label: &str) {
    // The window takes a frame to settle after its contents change size.
    frame(a, ctx, vec![]);
    let nodes = frame(a, ctx, vec![]);
    let node = nodes
        .iter()
        .find(|n| n.role() == Role::Button && n.label() == Some(label) && !n.is_disabled())
        .unwrap_or_else(|| panic!("{label} button"));
    let b = node.bounds().expect("bounds");
    let at = pos2(((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32);
    frame(a, ctx, vec![Event::PointerMoved(at)]);
    frame(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
    frame(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn a_new_key_never_reaches_beyond_where_its_command_works() {
    // Loop works in the component modes, tool or no tool (UIC-307).
    let mut form = NewKey::new("Loop");
    assert_eq!(form.modes, [true, true, true, false]);
    form.chord = "Ctrl+Alt+Shift+L".into();
    form.modes = [true; 4];
    form.tool = ToolState::Any;
    let key = form.binding();
    assert!(!key.scope.when.has(Mode::Item, false), "Items mode");
    assert!(key.scope.when.has(Mode::Edge, true), "with a tool");
    assert_eq!(
        scope_words(&key.scope),
        "Anywhere · Vertices, Edges, Polygons"
    );
    form.panel = Panel::View;
    form.modes = [false, true, false, false];
    assert_eq!(scope_words(&form.binding().scope), "Over a view · Edges");
}

#[test]
fn the_form_says_what_a_key_already_does_and_who_wins() {
    let rows = input::default_bindings();
    let extras = default_extra_keys();
    // Freeze on L anywhere: Loop and Add Locator are more specific.
    let mut form = NewKey::new("Freeze");
    form.chord = "L".into();
    let lines = already_does(&rows, &extras, &form.binding());
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Loop (") && l.ends_with("that key wins where both apply")),
        "{lines:?}"
    );
    // Freeze on L over the Items list: as specific as the Items list's L
    // in the modes both work in, a clash; over Loop it wins.
    form.panel = Panel::ItemsList;
    form.tool = ToolState::Idle;
    let lines = already_does(&rows, &extras, &form.binding());
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Add Locator") && l.contains("a clash")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Loop (") && l.ends_with("this key wins where both apply")),
        "{lines:?}"
    );
}

#[test]
fn add_a_second_key_save_and_reload_it() {
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.enable_accesskit();
    let mut a = Operandi::empty();
    a.open_input_map();
    a.input_map_ui.search = "Freeze".into();
    for _ in 0..2 {
        frame(&mut a, &ctx, vec![]);
    }
    click(&mut a, &ctx, "+");
    assert!(a.input_map_ui.adding.is_some());
    let chord = Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT;
    frame(&mut a, &ctx, vec![press(Key::K, chord)]);
    assert_eq!(
        a.input_map_ui.adding.as_ref().unwrap().chord,
        "Ctrl+Alt+Shift+K"
    );
    click(&mut a, &ctx, "Add Key");
    assert!(a.input_map_ui.adding.is_none());
    let added = a.input_map_ui.extra_keys_draft.last().unwrap().clone();
    assert_eq!(
        (added.command.as_str(), added.chord.as_str()),
        ("Freeze", "Ctrl+Alt+Shift+K")
    );
    // Live only after Save; the row's own key is untouched.
    assert_eq!(a.global_keys.extras, default_extra_keys());
    click(&mut a, &ctx, "Save Input Map");
    assert_eq!(a.status, "Input map saved");
    assert!(a.global_keys.extras.contains(&added));
    assert_eq!(a.bindings["Freeze"], input::default_bindings()["Freeze"]);
    let loaded = input::load_keys(&a.environment.paths().input_map());
    assert!(loaded.extras.contains(&added));
    // Remove it again.
    a.open_input_map();
    a.input_map_ui.search = "Freeze".into();
    frame(&mut a, &ctx, vec![]);
    click(&mut a, &ctx, "Remove");
    assert!(!a.input_map_ui.extra_keys_draft.contains(&added));
}

#[test]
fn a_clashing_key_is_kept_with_a_warning_and_saves() {
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.enable_accesskit();
    let mut a = Operandi::empty();
    a.open_input_map();
    a.assign("Move", "R".into());
    assert_eq!(a.input_map_ui.clash.as_ref().unwrap().others, ["Scale"]);
    frame(&mut a, &ctx, vec![]);
    click(&mut a, &ctx, "Keep Both");
    assert!(a.input_map_ui.clash.is_none());
    click(&mut a, &ctx, "Save Input Map");
    assert_eq!(a.status, "Input map saved");
    assert_eq!(
        (a.bindings["Move"].as_str(), a.bindings["Scale"].as_str()),
        ("R", "R")
    );
    let loaded = input::load_bindings(&a.environment.paths().input_map());
    assert_eq!(
        (loaded["Move"].as_str(), loaded["Scale"].as_str()),
        ("R", "R")
    );
}

/// Tap W for Move, hold W for Rotate: a tool's extra key can be a hold.
#[test]
fn a_tool_can_go_on_a_held_key() {
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.enable_accesskit();
    let mut a = Operandi::empty();
    a.open_input_map();
    a.input_map_ui.search = "Edge Bevel".into();
    for _ in 0..2 {
        frame(&mut a, &ctx, vec![]);
    }
    click(&mut a, &ctx, "+");
    frame(&mut a, &ctx, vec![press(Key::W, Modifiers::NONE)]);
    click(&mut a, &ctx, "While held");
    click(&mut a, &ctx, "Add Key");
    let added = a.input_map_ui.extra_keys_draft.last().unwrap().clone();
    assert_eq!(added.chord, "Hold+W");
    assert!(
        clashes_with(
            &a.input_map_ui.bindings_draft,
            &a.input_map_ui.extra_keys_draft,
            &added
        )
        .is_empty(),
        "Move keeps its tap"
    );
    click(&mut a, &ctx, "Save Input Map");
    let loaded = input::load_keys(&a.environment.paths().input_map());
    assert!(loaded.extras.contains(&added));
}
