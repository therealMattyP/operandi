//! Onion skins in the 3D view and their popover (OS-01..14).
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::anim::actors::onion::{SkinActors, SkinMode};

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);
/// The box's twelve triangles.
const BOX: u64 = 12;

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
}

/// The box sliding along X in an action, the time at frame 12.
fn app(ctx: &Context) -> Operandi {
    let mut a = box_app();
    a.force_resident = true;
    a.run(Command::Mode(Mode::Item));
    a.timeline.open = true;
    for line in [
        "operandi.actor.new from:items",
        "operandi.action.new",
        "operandi.time.set frame:12",
        "operandi.onionSkin.add",
    ] {
        a.execute(line);
        assert!(a.last_failure.is_none(), "{line}: {}", a.status);
    }
    frames(&mut a, ctx, 3);
    a
}

/// The onion skins of the last frame.
fn drawn(a: &Operandi) -> u64 {
    match a.onion_skins_shown() {
        true => a.onion_skins.triangles(),
        false => 0,
    }
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![button(true)]);
    let _ = draw(a, ctx, SIZE, vec![button(false)]);
    frames(a, ctx, 2);
}

#[test]
fn a_view_shows_the_copies_unless_it_is_told_not_to() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    assert_eq!(drawn(&a), 2 * BOX, "one before, one after");
    a.execute("operandi.onionSkin.set before:3");
    frames(&mut a, &ctx, 1);
    assert_eq!(drawn(&a), 4 * BOX);
    a.execute("operandi.view3d.showOnionSkins false");
    frames(&mut a, &ctx, 1);
    assert_eq!(drawn(&a), 0, "{}", a.status);
    a.execute("operandi.view3d.showOnionSkins true");
    // OS-03: not while time runs.
    a.editor.anim.playing = Some(false);
    assert_eq!(drawn(&a), 0);
    a.editor.anim.playing = None;
    a.execute("operandi.onionSkin.show actors:off");
    frames(&mut a, &ctx, 2);
    assert_eq!(drawn(&a), 0);
}

#[test]
fn one_view_has_them_until_every_view_is_asked_for() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let other = a.active_view + 1;
    a.drawing_view = other;
    assert!(!a.onion_skins_shown());
    a.execute("operandi.onionSkin.show everyView:true");
    a.drawing_view = other;
    assert!(a.onion_skins_shown());
}

#[test]
fn a_lazy_update_waits_for_the_button() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let refresh = |a: &mut Operandi, held| a.onion_skins.refresh(&a.editor, held);
    a.execute("operandi.onionSkin.set after:2");
    refresh(&mut a, true);
    assert_eq!(drawn(&a), 2 * BOX, "held: as they were");
    refresh(&mut a, false);
    assert_eq!(drawn(&a), 3 * BOX);
    a.execute("operandi.onionSkin.set after:1 lazy:false");
    refresh(&mut a, true);
    assert_eq!(drawn(&a), 2 * BOX, "not lazy: at once");
    // Another time is never the old copies'.
    a.execute("operandi.onionSkin.set lazy:true after:3");
    a.execute("operandi.time.set frame:14");
    refresh(&mut a, true);
    a.anim_ui.time_moved = false;
    assert_eq!(drawn(&a), 4 * BOX);
}

#[test]
fn the_popover_sets_the_actors_onion_skinning() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("operandi.onionSkin.remove");
    a.actors_ui.open_onion_at(pos2(300., 100.));
    frames(&mut a, &ctx, 2);
    let row = |a: &Operandi, k: &str| a.actors_ui.onion_rect(k).center();
    let has = |a: &Operandi| a.editor.scene.animation.actors.list[0].onion.clone();
    let at = row(&a, "add");
    click(&mut a, &ctx, at);
    assert!(has(&a).is_some(), "{}", a.status);
    // The field is the row's right part.
    let on = a.actors_ui.onion_rect("on");
    click(&mut a, &ctx, on.center());
    if has(&a).unwrap().enabled {
        click(&mut a, &ctx, pos2(on.right() - 8., on.center().y));
    }
    assert!(!has(&a).unwrap().enabled, "{}", a.status);
    let at = row(&a, "remove");
    click(&mut a, &ctx, at);
    assert!(has(&a).is_none(), "{}", a.status);
}

/// The middles of the lines the frame draws.
fn line_middles(shapes: &[egui::epaint::ClippedShape]) -> Vec<Pos2> {
    fn add(shape: &egui::Shape, out: &mut Vec<Pos2>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| add(s, out)),
            egui::Shape::LineSegment { points: [a, b], .. } => out.push(a.lerp(*b, 0.5)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| add(&s.shape, &mut out));
    out
}

#[test]
fn a_locators_copies_stand_where_it_was_and_will_be() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    for line in [
        "item.create locator",
        "operandi.actor.new from:items",
        "operandi.action.new",
        "operandi.key.autoKey mode:all",
    ] {
        a.execute(line);
        assert!(a.last_failure.is_none(), "{line}: {}", a.status);
    }
    let item = a.editor.scene.selection.item.unwrap();
    for (frame, x) in [(0, -2.), (24, 2.)] {
        a.execute(&format!("operandi.time.set frame:{frame}"));
        let mut transform = a.editor.scene.item(item).unwrap().transform.clone();
        transform.translation.x = x;
        a.run(Command::ItemTransform { item, transform });
    }
    a.execute("operandi.time.set frame:12");
    a.execute("operandi.onionSkin.add");
    a.execute("operandi.onionSkin.set frameStep:12");
    frames(&mut a, &ctx, 2);
    let with = line_middles(&draw(&mut a, &ctx, SIZE, vec![]).shapes);
    a.execute("operandi.view3d.showOnionSkins false");
    frames(&mut a, &ctx, 2);
    let without = line_middles(&draw(&mut a, &ctx, SIZE, vec![]).shapes);
    let copies: Vec<Pos2> = with.into_iter().filter(|p| !without.contains(p)).collect();
    let on_screen = |x: f64| {
        let at = a.camera.project(DVec3::new(x, 0., 0.), a.viewport_rect);
        at.expect("in view").0
    };
    for x in [-2., 2.] {
        let there = copies.iter().any(|p| p.distance(on_screen(x)) < 1.);
        assert!(there, "a copy at {x} m: {copies:?}");
    }
    let now = copies.iter().any(|p| p.distance(on_screen(0.)) < 1.);
    assert!(!now, "none where it is");
}

#[test]
fn a_row_runs_its_command() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let before = a.editor.scene.animation.actors.list[0]
        .onion
        .clone()
        .unwrap();
    // Every row's own value given back changes nothing.
    for line in crate::anim::onion_skins_bar::lines_as_they_are(&a) {
        a.execute(&line);
        assert!(a.last_failure.is_none(), "{line}: {}", a.status);
    }
    let after = a.editor.scene.animation.actors.list[0]
        .onion
        .clone()
        .unwrap();
    assert_eq!((after.mode, after.before), (SkinMode::Frames, 1));
    assert_eq!((after.alpha, after.frame_step), (0.3, 5));
    let close = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
    assert!(close(after.color_before, before.color_before));
    assert!(close(after.color_after, before.color_after));
    assert_eq!(a.editor.onion_view.actors, SkinActors::Active);
}

#[test]
fn the_app_wide_choices_are_kept_between_runs() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("operandi.onionSkin.show actors:all everyView:true");
    frames(&mut a, &ctx, 1);
    a.editor.onion_view = Default::default();
    // The next launch.
    a.action_preferences = None;
    frames(&mut a, &ctx, 1);
    assert_eq!(a.editor.onion_view.actors, SkinActors::All);
    assert!(a.editor.onion_view.every_view);
}
