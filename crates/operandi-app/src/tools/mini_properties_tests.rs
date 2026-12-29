//! Mini Properties' key, and the size and typing of the separate window
//! Channel Haul's panel still uses (MP-03, UIC-66, issue #8). The panel
//! Space shows: `window_layout/floating_props_tests.rs`.
use crate::tests::{box_app, draw, pointer};
use crate::*;

/// Issue #8: with an item selected and no tool, Mini Properties showed
/// only about two rows (Name and part of Item Transform) in a pop-over too
/// short to read. It's as tall as its rows, up to `MAX_HEIGHT`, wherever
/// it opens on screen.
#[test]
fn mini_properties_is_tall_enough_for_the_item_rows() {
    for at in [pos2(700., 300.), pos2(700., 880.), pos2(400., 150.)] {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = box_app();
        a.run(Command::Mode(Mode::Item));
        assert!(a.editor.scene.active().is_some());
        a.mini_properties = Some(mini_properties::MiniProperties {
            at,
            moved: Vec2::ZERO,
            top_left: None,
            by_haul: false,
        });
        let size = vec2(1265., 1016.);
        // Opened with nothing selected (one short line), then an item is
        // picked: the pop-over has to grow to its rows.
        let item = a.editor.scene.active().unwrap().id;
        a.editor.scene.select_item(None);
        for _ in 0..2 {
            let _ = draw(&mut a, &ctx, size, vec![]);
        }
        a.editor.scene.select_item(Some(item));
        for _ in 0..4 {
            let _ = draw(&mut a, &ctx, size, vec![]);
        }
        let rect = ctx
            .memory(|m| m.area_rect(Id::new("mini-properties")))
            .expect("Mini Properties drew");
        // Name plus the Item Transform rows: well over 64 points.
        assert!(
            rect.height() > 250.,
            "Mini Properties at {at:?} is only {} tall",
            rect.height()
        );
        assert!(
            rect.top() >= 0. && rect.bottom() <= size.y + 0.5,
            "Mini Properties at {at:?} is off screen: {rect:?}"
        );
    }
}

/// UIC-66 (the maintainer, 2026-11-24): its bottom-right corner drags to
/// resize it; the top-left corner stays put, and the next one opens at the
/// new size.
#[test]
fn mini_properties_corner_drags_to_resize() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let size = vec2(1265., 1016.);
    a.mini_properties = Some(mini_properties::MiniProperties {
        at: pos2(700., 700.),
        moved: Vec2::ZERO,
        top_left: None,
        by_haul: false,
    });
    let rect = |ctx: &Context| {
        ctx.memory(|m| m.area_rect(Id::new("mini-properties")))
            .unwrap()
    };
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, size, vec![]);
    }
    let before = rect(&ctx);
    let start = before.max - vec2(4., 4.);
    let end = start + vec2(120., -150.);
    let mut events = vec![
        Event::PointerMoved(start),
        pointer(start, true, Modifiers::NONE),
    ];
    for k in 1..=5 {
        events.push(Event::PointerMoved(start + (end - start) * k as f32 / 5.));
    }
    for e in events {
        let _ = draw(&mut a, &ctx, size, vec![e]);
    }
    let _ = draw(
        &mut a,
        &ctx,
        size,
        vec![pointer(end, false, Modifiers::NONE)],
    );
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, size, vec![]);
    }
    let after = rect(&ctx);
    assert!(
        (after.min - before.min).length() < 1.,
        "{before:?} -> {after:?}"
    );
    assert!(
        (after.width() - before.width() - 120.).abs() < 4.,
        "{before:?} -> {after:?}"
    );
    assert!(
        (after.height() - before.height() + 150.).abs() < 4.,
        "{before:?} -> {after:?}"
    );
    // Closed and opened again: the same size.
    let wanted = after.size();
    a.mini_properties = None;
    let _ = draw(&mut a, &ctx, size, vec![]);
    a.mini_properties = Some(mini_properties::MiniProperties {
        at: pos2(900., 800.),
        moved: Vec2::ZERO,
        top_left: None,
        by_haul: false,
    });
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, size, vec![]);
    }
    assert!((rect(&ctx).size() - wanted).length() < 2.);
}

/// UIC-66 (Jason, 2026-11-30): Space opens Mini Properties by default, but
/// both keys are remappable: here Space is Select Next Mode, Shift+Space
/// Items and Q Mini Properties (Drop moved off Q), a setup users asked for.
#[test]
fn the_mini_properties_key_is_remappable() {
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(1265., 1016.);
    // A press and its release (a second press with the key still down
    // would be a repeat).
    let tap = |a: &mut Operandi, key, modifiers| {
        for pressed in [true, false] {
            let event = Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            };
            let _ = draw(a, &ctx, size, vec![event]);
        }
    };
    // The factory key.
    let mut a = box_app();
    assert_eq!(a.bindings[mini_properties::ACTION], "Space");
    let _ = draw(
        &mut a,
        &ctx,
        size,
        vec![Event::PointerMoved(pos2(600., 500.))],
    );
    tap(&mut a, Key::Space, Modifiers::NONE);
    assert!(a.floating_props_shown(), "Space opens it by default");
    tap(&mut a, Key::Space, Modifiers::NONE);
    assert!(!a.floating_props_shown(), "Space again closes it");

    // Remapped.
    let mut a = box_app();
    let mut map = a.bindings.clone();
    map.insert(mini_properties::ACTION.into(), "Q".into());
    map.insert("Drop".into(), String::new());
    map.insert("Select Next Mode".into(), "Space".into());
    assert!(input::bindings_valid(&map), "a valid map");
    a.bindings = map;
    a.run(Command::Mode(Mode::Vertex));
    let _ = draw(
        &mut a,
        &ctx,
        size,
        vec![Event::PointerMoved(pos2(600., 500.))],
    );
    tap(&mut a, Key::Space, Modifiers::NONE);
    assert!(!a.floating_props_shown(), "Space no longer opens it");
    assert_eq!(
        a.editor.scene.selection.mode,
        Mode::Edge,
        "Space: next mode"
    );
    tap(&mut a, Key::Space, Modifiers::SHIFT);
    assert_eq!(
        a.editor.scene.selection.mode,
        Mode::Item,
        "Shift+Space: Toggle Item Mode"
    );
    tap(&mut a, Key::Q, Modifiers::NONE);
    assert!(a.floating_props_shown(), "Q opens it");
    tap(&mut a, Key::Q, Modifiers::NONE);
    assert!(!a.floating_props_shown(), "Q again closes it");
}

/// Greg via Jason (2026-12-22): a Mini Properties number field opened for
/// typing, then the nudge of the mouse that lets you see what you type
/// threw it back to dragging. Mini Properties floats over the 3D view, and
/// an idle field lets go of the keyboard when the pointer moves over a
/// view (field_handoff.rs). A Mini Properties field keeps typing wherever
/// the pointer goes, until Enter, Tab, Esc or a click elsewhere.
#[test]
fn a_mini_properties_field_keeps_typing_when_the_pointer_moves_over_it() {
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(1440., 1100.);
    let mut a = box_app();
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = [0].into_iter().collect();
    a.activate(Tool::Move);
    let _ = draw(&mut a, &ctx, size, vec![]);
    a.mini_properties = Some(mini_properties::MiniProperties {
        at: a.viewport_rect.center() + vec2(150., 150.),
        moved: Vec2::ZERO,
        top_left: None,
        by_haul: false,
    });
    for _ in 0..3 {
        let _ = draw(&mut a, &ctx, size, vec![]);
    }
    let pop = ctx
        .memory(|m| m.area_rect(Id::new("mini-properties")))
        .expect("Mini Properties drew");
    assert!(a.viewport_rect.contains_rect(pop), "{pop:?} over the view");
    // Mini Properties draws after the panel, so its field's rect wins.
    let field = *a
        .field_rects
        .iter()
        .find(|(k, r)| !k.ends_with("-link") && pop.contains_rect(**r))
        .unwrap_or_else(|| panic!("a field in {pop:?}: {:?}", a.field_rects))
        .1;
    // A still click on the value opens it for typing (UIC-51).
    let at = pos2(field.left() + 12., field.center().y);
    let _ = draw(&mut a, &ctx, size, vec![Event::PointerMoved(at)]);
    let _ = draw(&mut a, &ctx, size, vec![pointer(at, true, Modifiers::NONE)]);
    let _ = draw(
        &mut a,
        &ctx,
        size,
        vec![pointer(at, false, Modifiers::NONE)],
    );
    let _ = draw(&mut a, &ctx, size, vec![]);
    let typing = ctx.memory(|m| m.focused());
    assert!(typing.is_some(), "the click opened the field for typing");
    for nudge in [vec2(3., 1.), vec2(40., 0.), vec2(-20., 30.)] {
        let _ = draw(&mut a, &ctx, size, vec![Event::PointerMoved(at + nudge)]);
        assert_eq!(ctx.memory(|m| m.focused()), typing, "nudged {nudge:?}");
    }
    // Off it, onto the view, to see what you type: still typing, and the
    // digits go into the field, not to the view's shortcuts.
    let off = pos2(a.viewport_rect.left() + 40., a.viewport_rect.top() + 60.);
    assert!(!pop.contains(off));
    let _ = draw(&mut a, &ctx, size, vec![Event::PointerMoved(off)]);
    let _ = draw(&mut a, &ctx, size, vec![]);
    assert_eq!(ctx.memory(|m| m.focused()), typing, "moved onto the view");
    // A click in the view confirms it and hands the keyboard back.
    let _ = draw(
        &mut a,
        &ctx,
        size,
        vec![pointer(off, true, Modifiers::NONE)],
    );
    let _ = draw(
        &mut a,
        &ctx,
        size,
        vec![pointer(off, false, Modifiers::NONE)],
    );
    let _ = draw(&mut a, &ctx, size, vec![]);
    assert_eq!(ctx.memory(|m| m.focused()), None, "the view has the keys");
}
