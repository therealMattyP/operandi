//! Press-drag pick on pop-up buttons (UIC-25, Jason 2026-12-19): hold a
//! button until its list opens, slide onto an option and let go to pick
//! it. A press that moves first scrolls the tool list and never opens it.
use crate::tests::{draw, pointer};
use crate::toolbox::Category;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);
/// Frames to hold still: half a second at the test's 60 frames a second,
/// past the tool bar's hold.
const HOLD_FRAMES: usize = 30;

fn app(category: Category) -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.category = category;
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn shown(a: &mut Operandi, ctx: &Context, text: &str) -> bool {
    format!("{:?}", draw(a, ctx, SIZE, vec![]).shapes).contains(text)
}

/// Presses `button`'s centre and holds still until its list is open.
fn hold(a: &mut Operandi, ctx: &Context, button: &str) -> Pos2 {
    let at = a.form_rects[button].center();
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    for _ in 0..HOLD_FRAMES {
        draw(a, ctx, SIZE, vec![]);
    }
    at
}

/// Moves the held press from `from` to `to` over a few frames.
fn slide(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    for step in 1..=8 {
        let at = from.lerp(to, step as f32 / 8.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
}

fn release(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}

fn on(a: &Operandi, line: &str) -> bool {
    a.line_state(line).is_some_and(|s| s.on)
}

#[test]
fn holding_tube_then_sliding_onto_solid_sketch_picks_it() {
    let (mut a, ctx) = app(Category::Create);
    let from = hold(&mut a, &ctx, "Tube");
    assert!(
        shown(&mut a, &ctx, "Solid Sketch"),
        "the hold opens the list"
    );
    let row = a.form_rects["hold-row:Solid Sketch"].center();
    slide(&mut a, &ctx, from, row);
    assert!(
        shown(&mut a, &ctx, "Solid Sketch"),
        "the list stays open while the press slides over"
    );
    release(&mut a, &ctx, row);
    assert!(on(&a, "Solid Sketch"), "letting go on it picks it");
    assert!(!on(&a, "Tube"));
    assert!(
        !a.form_rects.contains_key("hold-row:Solid Sketch"),
        "the pick closes the list"
    );
}

#[test]
fn letting_go_off_the_list_picks_nothing() {
    let (mut a, ctx) = app(Category::Create);
    let from = hold(&mut a, &ctx, "Tube");
    let away = from + vec2(500., 300.);
    slide(&mut a, &ctx, from, away);
    release(&mut a, &ctx, away);
    assert!(!on(&a, "Solid Sketch") && !on(&a, "Tube"), "nothing runs");
}

#[test]
fn a_stacked_button_picks_by_press_drag_and_the_list_holds_still() {
    // Deform is longer than the window, so its tool list can scroll; the
    // slide must not scroll it.
    let (mut a, ctx) = app(Category::Deform);
    let from = hold(&mut a, &ctx, "flyout:Soft Drag");
    let button = a.form_rects["flyout:Soft Drag"];
    let row = a.form_rects["Shear"].center();
    slide(&mut a, &ctx, from, row);
    assert_eq!(
        a.form_rects["flyout:Soft Drag"], button,
        "the tool list doesn't scroll under a press-drag pick"
    );
    release(&mut a, &ctx, row);
    // The pick becomes the button's face (with no mesh, the tool itself
    // can't start).
    assert_eq!(
        a.toolbox_rects.get("Shear"),
        Some(&button),
        "letting go on it picks it"
    );
    assert_eq!(
        a.form_rects["flyout:Soft Drag"], button,
        "and doesn't coast"
    );
}

#[test]
fn a_press_that_moves_first_never_opens_the_list() {
    // Before, a slow drag that kept the pointer on the button (the list
    // scrolls along under it) opened the list mid-scroll.
    let (mut a, ctx) = app(Category::Create);
    let at = a.form_rects["Tube"].center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    let mut listed = false;
    for step in 1..=HOLD_FRAMES {
        // Past a click's slop and back, staying on the button.
        let dx = if step < HOLD_FRAMES / 2 { 9. } else { 0. };
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(at + vec2(dx, 0.))],
        );
        listed |= shown(&mut a, &ctx, "Solid Sketch");
    }
    assert!(!listed, "a moving press is a drag, not a hold");
    release(&mut a, &ctx, at);
    assert!(!on(&a, "Solid Sketch"));
}
