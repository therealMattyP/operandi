//! The Sculpt HUD in the running window (BHD-01..19; `sculpt_hud.rs`).
use crate::sculpting::sculpt_hud::{COMMAND, Slider};
use crate::tests::{draw, key};
use crate::*;
use operandi_core::SculptBrush;

const SIZE: Vec2 = vec2(1440., 900.);

/// A cube, active, with the Push brush on.
fn app() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::primitive::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.editor.history.undo.clear();
    a.category = toolbox::Category::Sculpt;
    a.activate_sculpt(SculptBrush::Push);
    let ctx = Context::default();
    theme::install(&ctx);
    idle(&mut a, &ctx);
    (a, ctx)
}

fn idle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..2 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn press(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    }
}

/// Presses at `from`, drags to `to` and lets go.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![press(from, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(a, ctx, SIZE, vec![press(to, false, Modifiers::NONE)]);
    idle(a, ctx);
}

fn part(a: &Operandi, name: &str) -> Rect {
    a.sculpt.hud.parts[name]
}

fn click(a: &mut Operandi, ctx: &Context, name: &str) {
    let p = part(a, name).center();
    drag(a, ctx, p, p);
}

/// The point `t` along a slider's track.
fn along(a: &Operandi, slider: &str, t: f32) -> Pos2 {
    let r = part(a, slider).shrink2(vec2(4., 0.));
    pos2(r.left() + r.width() * t, r.center().y)
}

fn levels(a: &Operandi) -> Option<(u8, u8)> {
    let m = a.editor.scene.active()?.multires.as_ref()?;
    Some((m.current, m.top()))
}

fn faces(a: &Operandi) -> usize {
    a.editor.scene.active().unwrap().mesh.faces.len()
}

/// Moves a point of the level shown, as a stroke would.
fn sculpt_a_detail(a: &mut Operandi) {
    let item = a.editor.scene.active().unwrap();
    let edit = operandi_core::SculptEdit {
        label: "Push Stroke".into(),
        items: vec![operandi_core::SculptItemEdit {
            item: item.id,
            points: vec![(0, item.mesh.vertices[0] * 1.2)],
        }],
    };
    a.run(Command::SculptStroke(Box::new(edit)));
}

/// BHD-01, BHD-17: every sculpt and weight map brush shows it at the bottom
/// centre of the active view; with no brush on there is none.
#[test]
fn it_shows_for_sculpt_brushes_at_the_bottom_of_the_view() {
    let (mut a, ctx) = app();
    for brush in SculptBrush::every() {
        a.sculpt.brush = Some(brush);
        idle(&mut a, &ctx);
        assert!(a.sculpt_hud_rect().is_some(), "{brush:?}");
    }
    a.sculpt.brush = Some(SculptBrush::Push);
    idle(&mut a, &ctx);
    let (hud, view) = (a.sculpt_hud_rect().unwrap(), a.view_rects[&a.active_view]);
    assert!(view.contains_rect(hud));
    assert!((hud.center().x - view.center().x).abs() < 1.);
    assert!(view.bottom() - hud.bottom() < 20.);
    a.drop_sculpt();
    idle(&mut a, &ctx);
    assert!(a.sculpt_hud_rect().is_none());
}

/// BHD-03, BHD-06, BHD-07, BHD-08: MultiRes, the arrows and the numbers.
#[test]
fn multires_and_the_level_buttons_change_level() {
    let (mut a, ctx) = app();
    // Off: the arrows and the number do nothing.
    for name in ["down", "up", "0"] {
        click(&mut a, &ctx, name);
        assert_eq!(levels(&a), None, "{name}");
    }
    assert!(a.editor.history.undo.is_empty());
    // BHD-15: on gives two levels at once.
    click(&mut a, &ctx, "multires");
    assert_eq!(levels(&a), Some((2, 2)), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), 1);
    // At the top, up adds a level.
    click(&mut a, &ctx, "up");
    assert_eq!(levels(&a), Some((3, 3)));
    click(&mut a, &ctx, "0");
    assert_eq!(levels(&a), Some((0, 3)));
    // At the lowest, down does nothing.
    click(&mut a, &ctx, "down");
    assert_eq!(levels(&a), Some((0, 3)));
    // Below the top, up only steps.
    click(&mut a, &ctx, "up");
    assert_eq!(levels(&a), Some((1, 3)));
    click(&mut a, &ctx, "2");
    assert_eq!(levels(&a), Some((2, 3)));
    click(&mut a, &ctx, "down");
    assert_eq!(levels(&a), Some((1, 3)));
}

/// BHD-04, BHD-14: off asks only when there is sculpted detail, Esc keeps
/// it, OK goes back to the base and one undo brings it all back.
#[test]
fn turning_multires_off_asks_about_sculpted_detail() {
    let (mut a, ctx) = app();
    click(&mut a, &ctx, "multires");
    click(&mut a, &ctx, "multires");
    assert!(!a.sculpt.hud.asks_off(), "nothing sculpted, no question");
    assert_eq!(levels(&a), None);
    assert_eq!(faces(&a), 6);

    click(&mut a, &ctx, "multires");
    sculpt_a_detail(&mut a);
    let sculpted = a.editor.scene.active().unwrap().mesh.clone();
    click(&mut a, &ctx, "multires");
    assert!(a.sculpt.hud.asks_off());
    assert!(a.has_modal());
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    idle(&mut a, &ctx);
    assert!(!a.sculpt.hud.asks_off());
    assert_eq!(levels(&a), Some((2, 2)), "Esc changes nothing");

    click(&mut a, &ctx, "multires");
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    idle(&mut a, &ctx);
    assert!(!a.sculpt.hud.asks_off());
    assert_eq!(levels(&a), None, "{}", a.status);
    assert_eq!(faces(&a), 6);
    a.run(Command::Undo);
    assert_eq!(levels(&a), Some((2, 2)));
    assert_eq!(a.editor.scene.active().unwrap().mesh, sculpted);
}

/// BHD-09, BHD-12: a click on a track jumps there, a drag goes on live, each
/// brush keeps its own, and none of it reaches the brush underneath.
#[test]
fn the_sliders_change_the_brushs_own_settings() {
    let (mut a, ctx) = app();
    let inflate = *a.sculpt.settings.brush(SculptBrush::Inflate);
    let p = along(&a, "Offset", 0.5);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(&mut a, &ctx, SIZE, vec![press(p, true, Modifiers::NONE)]);
    let half = a.sculpt.settings.push.offset_amount;
    assert!((half - 0.5).abs() < 0.01, "the press jumps: {half}");
    let p = along(&a, "Offset", 0.75);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    let live = a.sculpt.settings.push.offset_amount;
    assert!(
        (live - 0.75).abs() < 0.01,
        "live, before the release: {live}"
    );
    // Past the end stays at 100 %, even off the HUD.
    let p = along(&a, "Offset", 1.) + vec2(300., -200.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(&mut a, &ctx, SIZE, vec![press(p, false, Modifiers::NONE)]);
    assert_eq!(a.sculpt.settings.push.offset_amount, 1.);

    let (from, to) = (along(&a, "Step", 0.4), along(&a, "Step", 0.));
    drag(&mut a, &ctx, from, to);
    assert_eq!(a.sculpt.settings.push.step, 0.01, "{}", a.status);
    assert_eq!(*a.sculpt.settings.brush(SculptBrush::Inflate), inflate);
    assert!(a.editor.history.undo.is_empty(), "no stroke, no undo step");

    // The other way round: a value set in Tool Properties shows here.
    a.sculpt.settings.push.offset_amount = 0.123;
    let shown = a.hud_reading(Slider::Offset).value.unwrap();
    assert!((shown - 12.3).abs() < 1e-9);
}

/// Ctrl lands on multiples of 5 % (UIC-53).
#[test]
fn ctrl_snaps_a_slider_to_fives() {
    let (mut a, ctx) = app();
    let p = along(&a, "Offset", 0.37);
    let mods = Modifiers::CTRL;
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    ctx.input_mut(|i| i.modifiers = mods);
    let mut raw = vec![press(p, true, mods)];
    raw.insert(0, Event::PointerMoved(p));
    crate::tests::draw_held(&mut a, &ctx, SIZE, raw, mods);
    assert_eq!(a.sculpt.settings.push.offset_amount, 0.35);
}

/// BHD-18: a slider is greyed, with the same reason, whenever Tool
/// Properties greys its row.
#[test]
fn a_slider_greys_with_tool_properties() {
    let (mut a, ctx) = app();
    assert!(a.hud_reading(Slider::Offset).why.is_none());
    a.sculpt.settings.push.offset_mode = operandi_core::sculpt::OffsetMode::Absolute;
    idle(&mut a, &ctx);
    let why = a.hud_reading(Slider::Offset).why.expect("greyed");
    assert!(why.contains("Absolute"), "{why}");
    let before = a.sculpt.settings.push;
    let p = along(&a, "Offset", 0.9);
    drag(&mut a, &ctx, p, p);
    assert_eq!(
        a.sculpt.settings.push, before,
        "a greyed track does nothing"
    );
    // BHD-18: the weight map Erase has no amount, Scar no Step.
    a.sculpt.brush = Some(SculptBrush::VmErase);
    assert!(a.hud_reading(Slider::Offset).why.is_some());
    a.sculpt.brush = Some(SculptBrush::VmSetValue);
    assert!(a.hud_reading(Slider::Offset).why.is_none());
    a.sculpt.brush = Some(SculptBrush::Scar);
    assert!(a.hud_reading(Slider::Step).why.is_some());
}

/// BHD-10: the × hides it for every brush, the command (the toolbox button)
/// brings it back, and the choice is kept across a restart.
#[test]
fn the_cross_hides_it_for_every_brush_until_the_button() {
    let (mut a, ctx) = app();
    a.load_sculpt_settings();
    idle(&mut a, &ctx);
    click(&mut a, &ctx, "close");
    assert!(a.sculpt_hud_rect().is_none());
    assert!(!a.line_state(COMMAND).unwrap().on);
    a.activate_sculpt(SculptBrush::Clay);
    idle(&mut a, &ctx);
    assert!(a.sculpt_hud_rect().is_none(), "for every brush");
    a.save_sculpt_settings();
    let mut b = Operandi::empty();
    b.environment = a.environment.clone();
    b.load_sculpt_settings();
    assert!(!b.sculpt.settings.hud, "kept after a restart");
    a.execute(COMMAND);
    idle(&mut a, &ctx);
    assert!(a.line_state(COMMAND).unwrap().on);
    assert!(a.sculpt_hud_rect().is_some());
}

/// UIC-332: the value strip stands above the HUD, never on it.
#[test]
fn the_value_strip_stands_above_the_hud() {
    let (mut a, ctx) = app();
    let from = a.view_rects[&a.active_view].left_center() + vec2(60., 0.);
    let button = |pressed| Event::PointerButton {
        pos: from,
        button: PointerButton::Middle,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(&mut a, &ctx, SIZE, vec![button(true)]);
    for k in 1..4 {
        let p = from + vec2(20. * k as f32, 0.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!a.value_strip_keys().is_empty(), "{}", a.status);
    let hud = a.sculpt_hud_rect().unwrap();
    let strip = *a.overlay_rects.last().unwrap();
    assert!(strip.bottom() < hud.top(), "{strip:?} on {hud:?}");
}

/// A narrow view wraps it and keeps it inside; a tiny one has none.
#[test]
fn a_narrow_view_wraps_it() {
    let (mut a, ctx) = app();
    let wide = a.sculpt_hud_rect().unwrap();
    for _ in 0..3 {
        draw(&mut a, &ctx, vec2(820., 900.), vec![]);
    }
    let view = a.view_rects[&a.active_view];
    if view.width() < wide.width() {
        let hud = a.sculpt_hud_rect().expect("still room");
        assert!(view.contains_rect(hud), "{hud:?} in {view:?}");
        assert!(hud.height() > wide.height());
    }
}
