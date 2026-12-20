//! Channel Haul in a 3D view (FreeHaul stage 1c): a left drag moves the
//! selected channels and is one undo step, focus loss cancels it, an
//! unassigned click selects nothing, Shift is 10 times faster, an
//! unassigned middle press keeps the view's own gestures, and the overlay
//! lists at most six channels.
use crate::tests::{box_app, draw, draw_held};
use crate::*;
use operandi_core::animation::{self, ChannelKey};

const SIZE: Vec2 = vec2(1440., 1000.);

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    draw(a, ctx, SIZE, events);
}
fn press(at: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// The box with pos.X selected as a channel and Channel Haul on, after a
/// few frames so the view has its rect.
fn hauling(ctx: &Context) -> (Operandi, ChannelKey) {
    theme::install(ctx);
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{id}"));
    let x = ChannelKey::new(id, "pos.X");
    a.editor.select_channels(std::slice::from_ref(&x), false);
    a.run(Command::ArmChannelHaul);
    for _ in 0..3 {
        frame(&mut a, ctx, vec![]);
    }
    (a, x)
}
fn value(a: &Operandi, k: &ChannelKey) -> f64 {
    animation::read(&a.editor.scene, k).unwrap()
}
/// A corner of the view away from the box, so a press there would
/// normally select nothing (and deselect).
fn empty_spot(a: &Operandi) -> Pos2 {
    a.viewport_rect.left_top() + vec2(120., 140.)
}

fn drag(a: &mut Operandi, ctx: &Context, button: PointerButton, delta: Vec2) {
    let at = empty_spot(a);
    frame(a, ctx, vec![Event::PointerMoved(at)]);
    frame(a, ctx, vec![press(at, button, true)]);
    frame(a, ctx, vec![Event::PointerMoved(at + delta)]);
    frame(a, ctx, vec![press(at + delta, button, false)]);
}

#[test]
fn clearing_item_transform_hauls_removes_the_explicit_drag() {
    use crate::anim::{channels_list_haul::HaulAsk, properties_haul::haul_lines};

    let ctx = Context::default();
    let (mut a, x) = hauling(&ctx);
    let keys = std::slice::from_ref(&x);
    for action in [HaulAsk::ClearThis, HaulAsk::ClearAll] {
        a.execute(&format!(
            "operandi.channel.haulAssign channels:{} button:right axis:up",
            x.text()
        ));
        let start = value(&a, &x);
        let up = vec2(0., -60.);
        drag(&mut a, &ctx, PointerButton::Secondary, up);
        let moved = value(&a, &x);
        assert!(moved > start);

        let row = a.row_haul(keys, true).unwrap();
        for line in haul_lines(action, &row) {
            a.execute(&line);
        }
        let row = a.row_haul(keys, true).unwrap();
        assert!(!row.own && !row.any);
        assert!(a.editor.anim.selected_channels.contains(&x));

        let steps = a.editor.history.undo.len();
        drag(&mut a, &ctx, PointerButton::Secondary, up);
        assert_eq!(value(&a, &x), moved, "the cleared drag has no effect");
        assert_eq!(a.editor.history.undo.len(), steps);
        drag(&mut a, &ctx, PointerButton::Primary, vec2(60., 0.));
        assert!(value(&a, &x) > moved, "OH-30 selected-channel fallback");
    }
}

#[test]
fn a_vertical_item_transform_haul_ignores_a_sideways_drag() {
    let ctx = Context::default();
    let (mut a, x) = hauling(&ctx);
    a.execute(&format!(
        "operandi.channel.haulAssign channels:{} button:left axis:up",
        x.text()
    ));
    let steps = a.editor.history.undo.len();
    drag(&mut a, &ctx, PointerButton::Primary, vec2(60., 0.));
    assert_eq!(
        value(&a, &x),
        0.,
        "the explicit slot suppresses the fallback"
    );
    // A mostly sideways drag often has a little vertical pointer drift.
    drag(&mut a, &ctx, PointerButton::Primary, vec2(60., -2.));
    assert_eq!(value(&a, &x), 0., "sideways motion with slight drift");
    assert_eq!(a.editor.history.undo.len(), steps);
    drag(&mut a, &ctx, PointerButton::Primary, vec2(2., -60.));
    assert!(value(&a, &x) > 0.);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
}

#[test]
fn a_left_drag_moves_the_channel_as_one_undo_step() {
    let ctx = Context::default();
    let (mut a, x) = hauling(&ctx);
    let at = empty_spot(&a);
    let steps = a.editor.history.undo.len();
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    frame(&mut a, &ctx, vec![press(at, PointerButton::Primary, true)]);
    for dx in [10., 30., 60.] {
        frame(&mut a, &ctx, vec![Event::PointerMoved(at + vec2(dx, 0.))]);
    }
    assert!(value(&a, &x) > 0., "previewed");
    assert_eq!(a.editor.history.undo.len(), steps, "no step mid-drag");
    assert!(
        !a.channel_haul_overlay_lines().is_empty(),
        "the overlay names the channel"
    );
    let moved = value(&a, &x);
    frame(
        &mut a,
        &ctx,
        vec![press(at + vec2(60., 0.), PointerButton::Primary, false)],
    );
    assert_eq!(value(&a, &x), moved, "kept on release");
    assert_eq!(a.editor.history.undo.len(), steps + 1, "ONE undo step");
    a.run(Command::Undo);
    assert_eq!(value(&a, &x), 0.);
}

#[test]
fn losing_focus_mid_drag_cancels_it() {
    let ctx = Context::default();
    let (mut a, x) = hauling(&ctx);
    let at = empty_spot(&a);
    let steps = a.editor.history.undo.len();
    frame(&mut a, &ctx, vec![press(at, PointerButton::Primary, true)]);
    frame(&mut a, &ctx, vec![Event::PointerMoved(at + vec2(50., 0.))]);
    assert!(value(&a, &x) > 0.);
    frame(&mut a, &ctx, vec![Event::WindowFocused(false)]);
    assert_eq!(value(&a, &x), 0.);
    assert_eq!(a.editor.history.undo.len(), steps);
}

#[test]
fn an_unassigned_click_selects_nothing() {
    let ctx = Context::default();
    let (mut a, _) = hauling(&ctx);
    // No channel selected and none assigned: a left click has no job.
    a.editor.select_channels(&[], false);
    let selected = a.editor.scene.selected_items();
    let at = empty_spot(&a);
    frame(&mut a, &ctx, vec![press(at, PointerButton::Primary, true)]);
    frame(&mut a, &ctx, vec![press(at, PointerButton::Primary, false)]);
    assert_eq!(a.editor.scene.selected_items(), selected, "UIC-78");
    assert!(a.editor.session.channel_haul.is_some(), "the tool stays on");
}

#[test]
fn shift_is_ten_times_faster() {
    let ctx = Context::default();
    let (mut a, x) = hauling(&ctx);
    let at = empty_spot(&a);
    frame(&mut a, &ctx, vec![press(at, PointerButton::Primary, true)]);
    // Past the dead zone first, then 20 px with Shift held.
    frame(&mut a, &ctx, vec![Event::PointerMoved(at + vec2(10., 0.))]);
    let plain = value(&a, &x);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    draw_held(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(at + vec2(30., 0.))],
        shift,
    );
    let per_px = plain / 10.;
    assert!(
        (value(&a, &x) - plain - 200. * per_px).abs() < 1e-6,
        "{plain} then {}",
        value(&a, &x)
    );
}

#[test]
fn an_unassigned_middle_press_keeps_the_views_own_gestures() {
    let ctx = Context::default();
    let (a, _) = hauling(&ctx);
    assert!(a.channel_haul_takes_press(PointerButton::Primary, Modifiers::NONE));
    assert!(!a.channel_haul_takes_press(PointerButton::Middle, Modifiers::NONE));
    let orbit = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    assert!(
        !a.channel_haul_takes_press(PointerButton::Primary, orbit),
        "navigation first"
    );
}

#[test]
fn the_overlay_lists_six_channels_then_counts_the_rest() {
    let ctx = Context::default();
    let (mut a, x) = hauling(&ctx);
    let id = x.item;
    let keys: Vec<ChannelKey> = [
        "pos.X", "pos.Y", "pos.Z", "rot.X", "rot.Y", "rot.Z", "scl.X", "scl.Y",
    ]
    .iter()
    .map(|c| ChannelKey::new(id, c))
    .collect();
    a.editor.select_channels(&keys, false);
    let at = empty_spot(&a);
    frame(&mut a, &ctx, vec![press(at, PointerButton::Primary, true)]);
    let lines = a.channel_haul_overlay_lines();
    assert_eq!(lines.len(), 7, "{lines:?}");
    assert_eq!(lines[6], "and 2 more");
}
