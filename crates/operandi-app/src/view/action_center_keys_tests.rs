//! #144 (Leo, 2026-11-29): Option+A, Option+W and Option+S (Alt on other
//! systems) choose the Automatic, Origin and Selection Action Centers.
//! #1814: Esc clears the Action Center before the selection.
use crate::tests::{box_app, draw, key};
use crate::*;
use operandi_core::{Falloff, RadialFalloff};

const SIZE: Vec2 = vec2(1200., 800.);

fn alt(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::ALT,
    }
}

#[test]
fn alt_a_w_s_choose_automatic_origin_and_selection() {
    let mut a = box_app();
    let ctx = Context::default();
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(pos2(600., 400.))],
    );
    for (key, center, axis) in [
        (Key::A, CenterMode::Automatic, AxisOrientation::World),
        // AC-RULES v6 step 5: the Origin mode is Origin center + Origin axis
        // (A-ORIGIN, World always).
        (Key::W, CenterMode::Origin, AxisOrientation::Origin),
        (Key::S, CenterMode::Selection, AxisOrientation::Selection),
        (Key::A, CenterMode::Automatic, AxisOrientation::World),
    ] {
        draw(&mut a, &ctx, SIZE, vec![alt(key, true)]);
        draw(&mut a, &ctx, SIZE, vec![alt(key, false)]);
        assert_eq!(
            a.editor.action_context,
            ActionContext { center, axis },
            "Alt+{key:?}: {}",
            a.status
        );
    }
}

/// The factory map has the three chords, each on its own, and a saved map
/// that already gave one of them to another action keeps it.
#[test]
fn the_keys_are_free_in_the_factory_map_and_yield_to_a_saved_one() {
    let map = input::default_bindings();
    for (action, chord) in [
        ("Action Center Automatic", "Alt+A"),
        ("Action Center Origin", "Alt+W"),
        ("Action Center Selection", "Alt+S"),
    ] {
        assert_eq!(map[action], chord);
        let (mods, key) = input::chord(chord).unwrap();
        let users: Vec<_> = map
            .iter()
            .filter(|(_, b)| input::matches_chord(b, key, mods))
            .map(|(a, _)| a.as_str())
            .collect();
        assert_eq!(users, [action], "{chord}");
    }
    let dir = std::env::temp_dir().join(format!("operandi-ac-keys-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input.json");
    std::fs::write(&path, r#"{"Loop": "Alt+S"}"#).unwrap();
    let loaded = input::load_bindings(&path);
    assert_eq!(loaded["Loop"], "Alt+S");
    assert_eq!(loaded["Action Center Selection"], "");
    assert_eq!(loaded["Action Center Automatic"], "Alt+A");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Esc pressed and let go over the view, as a person taps it.
fn escape(a: &mut Operandi, ctx: &Context) {
    draw(a, ctx, SIZE, vec![key(Key::Escape)]);
    let mut up = key(Key::Escape);
    if let Event::Key { pressed, .. } = &mut up {
        *pressed = false;
    }
    draw(a, ctx, SIZE, vec![up]);
    draw(a, ctx, SIZE, vec![]);
}

/// A box in Vertex mode, every point selected, the pointer over the view
/// and the Action Center set by `line`.
fn selected_box_with(ctx: &Context, line: &str) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    let n = a.editor.scene.active().unwrap().mesh.vertices.len() as u32;
    a.editor.scene.selection.vertices = (0..n).collect();
    a.execute(line);
    assert_ne!(a.editor.action_context, ActionContext::default(), "{line}");
    draw(&mut a, ctx, SIZE, vec![]);
    let at = a.viewport_rect.center();
    draw(&mut a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    a
}

/// #1814 (Jason, in Modo 2026-12-20): the first Esc over the view sets the
/// Action Center to (none) and keeps the selection; the second Esc clears
/// the selection.
#[test]
fn escape_clears_the_action_center_then_the_selection() {
    let ctx = Context::default();
    let mut a = selected_box_with(&ctx, "action center selection");
    let selected = a.editor.scene.selection.vertices.len();
    escape(&mut a, &ctx);
    assert_eq!(
        a.editor.action_context,
        ActionContext::default(),
        "{}",
        a.status
    );
    assert_eq!(a.editor.scene.selection.vertices.len(), selected);
    escape(&mut a, &ctx);
    assert_eq!(a.editor.action_context, ActionContext::default());
    assert!(a.editor.scene.selection.vertices.is_empty(), "{}", a.status);
}

/// Esc clears a falloff first (FO-02), then the Action Center.
#[test]
fn escape_clears_a_falloff_before_the_action_center() {
    let ctx = Context::default();
    let mut a = selected_box_with(&ctx, "action center local");
    let local = a.editor.action_context;
    a.run(Command::SpatialFalloff(Some(Falloff::Radial(
        RadialFalloff::default(),
    ))));
    escape(&mut a, &ctx);
    assert_eq!(a.editor.spatial_falloff, None);
    assert_eq!(a.editor.action_context, local);
    escape(&mut a, &ctx);
    assert_eq!(a.editor.action_context, ActionContext::default());
    assert!(!a.editor.scene.selection.vertices.is_empty());
}

/// A tool on is dropped first (SC-080): Esc drops it and keeps the Action
/// Center, the next Esc clears the Action Center, the selection stays.
#[test]
fn escape_drops_a_tool_before_the_action_center() {
    let ctx = Context::default();
    let mut a = selected_box_with(&ctx, "action center local");
    let local = a.editor.action_context;
    a.activate(Tool::Move);
    assert!(a.editor.session.has_active_task());
    escape(&mut a, &ctx);
    assert!(!a.editor.session.has_active_task(), "{}", a.status);
    assert_eq!(a.editor.action_context, local);
    escape(&mut a, &ctx);
    assert_eq!(a.editor.action_context, ActionContext::default());
    assert!(!a.editor.scene.selection.vertices.is_empty());
}

/// #1814 (checked in Modo 17.1, factory keymap): the key of the Action
/// Center mode in force sets (none), another mode's key switches straight
/// to its mode. The menu's line picks the mode again and keeps it.
#[test]
fn the_key_of_the_mode_in_force_turns_the_action_center_off() {
    let ctx = Context::default();
    let mut a = selected_box_with(&ctx, "action center automatic");
    let picked = |line: &str| {
        let mut b = box_app();
        b.execute(line);
        b.editor.action_context
    };
    let (auto, local, none) = (
        picked("action center automatic"),
        picked("action center local"),
        ActionContext::default(),
    );
    for (key, want) in [
        (Key::A, none),
        (Key::A, auto),
        (Key::X, local),
        (Key::X, none),
        (Key::X, local),
        (Key::A, auto),
        (Key::A, none),
    ] {
        draw(&mut a, &ctx, SIZE, vec![alt(key, true)]);
        draw(&mut a, &ctx, SIZE, vec![alt(key, false)]);
        assert_eq!(a.editor.action_context, want, "Alt+{key:?}: {}", a.status);
    }
    a.execute("action center local");
    a.execute("action center local");
    assert_eq!(a.editor.action_context, local);
}
