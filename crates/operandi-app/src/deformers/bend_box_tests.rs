//! DForm in the app: its button, its handles and its rows.
use super::deform_tab_tests::{click, deform_tab, drag, screen};
use crate::viewport::bend_box_view::{BoxDrag, BoxPart};
use crate::*;
use operandi_core::BendBoxOptions;

fn options(a: &Operandi) -> BendBoxOptions {
    a.editor
        .session
        .live
        .as_ref()
        .unwrap()
        .params
        .bend_box
        .clone()
}
fn shown(a: &Operandi) -> crate::viewport::bend_box_home::ShownBend {
    a.shown_bend().unwrap()
}
fn vertices(a: &Operandi) -> Vec<DVec3> {
    a.editor.scene.active().unwrap().mesh.vertices.clone()
}
/// The front view with DForm started from its button on a 2 m box.
fn started(ctx: &Context) -> Operandi {
    let mut a = deform_tab(ctx);
    click(&mut a, ctx, "DForm");
    assert_eq!(a.editor.live_tool_label(), Some("DForm"), "{}", a.status);
    a
}

#[test]
fn a_click_changes_nothing_and_a_drag_anywhere_bends() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let before = vertices(&a);
    let r = a.viewport_rect;
    let empty = screen(&a, options(&a).area.end(true)) + vec2(170., -60.);
    assert_eq!(a.bend_box_hit(empty, r), None);
    drag(&mut a, &ctx, empty, Vec2::ZERO);
    assert_eq!((vertices(&a), options(&a).strength), (before.clone(), 0.));
    drag(&mut a, &ctx, empty, vec2(100., 0.));
    let strength = options(&a).strength;
    assert!((strength - 1_f64.to_degrees()).abs() < 0.5, "{strength}");
    assert_ne!(vertices(&a), before);
}

#[test]
fn the_ball_bends_the_way_it_is_dragged() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    let ball = screen(&a, a.bend_box_ball(&shown(&a), r).unwrap());
    assert_eq!(a.bend_box_hit(ball, r), Some(BoxPart::Strength));
    let fitted = options(&a).area;
    drag(&mut a, &ctx, ball, vec2(60., 0.));
    assert!(options(&a).strength > 5., "{}", options(&a).strength);
    // It leans to the right, and the ball went along.
    let moved = screen(&a, a.bend_box_ball(&shown(&a), r).unwrap());
    assert!(moved.x > ball.x + 20., "{ball} to {moved}");
    drag(&mut a, &ctx, moved, vec2(-120., 0.));
    assert!(options(&a).strength < 0., "{}", options(&a).strength);
    assert_eq!(options(&a).area, fitted);
}

#[test]
fn the_ends_set_the_bent_part_and_the_ring_turns_it() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    let area = options(&a).area;
    let top = screen(&a, area.end(true));
    assert_eq!(a.bend_box_hit(top, r), Some(BoxPart::Middle(1)));
    drag(&mut a, &ctx, top, vec2(0., 50.));
    let shorter = options(&a).area;
    assert!(shorter.length() < area.length() - 0.05);
    assert!((shorter.end(false) - area.end(false)).length() < 1e-9);
    assert_eq!(options(&a).strength, 0.);
    // The ring is seen edge-on from the front; its near side goes right.
    let ring = screen(&a, area.end(false)) + vec2(40., 0.);
    assert_eq!(a.bend_box_hit(ring, r), Some(BoxPart::Turn(0)));
    drag(&mut a, &ctx, ring, vec2(30., 0.));
    assert!(
        options(&a).direction.abs() > 4.,
        "{}",
        options(&a).direction
    );
}

#[test]
fn rows_scripts_and_fit() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let fitted = options(&a).area;
    a.execute("tool.attr operandi.bendBox strength 90");
    assert!((options(&a).strength - 90.).abs() < 1e-9, "{}", a.status);
    a.execute("tool.attr operandi.bendBox boxSize1 0.5");
    assert!(
        (options(&a).area.length() - 0.5).abs() < 1e-9,
        "{}",
        a.status
    );
    // A box with no length along its Axis is refused.
    a.execute("tool.attr operandi.bendBox boxSize1 0");
    assert!(
        (options(&a).area.length() - 0.5).abs() < 1e-9,
        "{}",
        a.status
    );
    a.run(Command::FitDeformBox);
    assert_eq!(options(&a).area, fitted);
    a.run(Command::Drop);
    a.execute("tool.set operandi.bendBox on");
    assert_eq!(a.editor.live_tool_label(), Some("DForm"), "{}", a.status);
    a.execute("tool.set operandi.bendBox off");
    assert_eq!(a.editor.live_tool_label(), None);
}

fn middle(a: &Operandi, ring: usize) -> Pos2 {
    let o = options(a);
    screen(a, o.on_curve(o.rings.list[ring].at, DVec3::ZERO))
}
fn green(a: &Operandi, ring: usize) -> Pos2 {
    screen(
        a,
        a.bend_size_square(&shown(a), ring, a.viewport_rect)
            .unwrap(),
    )
}

#[test]
fn the_green_square_sizes_its_ring() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    let before = vertices(&a);
    let from = green(&a, 1);
    assert_eq!(a.bend_box_hit(from, r), Some(BoxPart::Size(1)));
    // Halfway in to the middle: half as wide at the top, bottom as it was.
    let by = (middle(&a, 1) - from) * 0.5;
    drag(&mut a, &ctx, from, by);
    let size = options(&a).rings.list[1].size;
    assert!((size - 0.5).abs() < 0.02, "{size}");
    assert!((green(&a, 1) - (from + (middle(&a, 1) - from) * 0.5)).length() < 1.5);
    for (was, now) in before.iter().zip(vertices(&a)) {
        let wide = if was.y > 0. { size } else { 1. };
        assert!((now.x - was.x * wide).abs() < 1e-6 && now.y == was.y);
    }
    // Far past the middle it stops at nothing and can still be grabbed.
    let from = green(&a, 1);
    let by = (middle(&a, 1) - from) * 3.;
    drag(&mut a, &ctx, from, by);
    assert_eq!(options(&a).rings.list[1].size, 0.);
    let from = green(&a, 1);
    assert_eq!(a.bend_box_hit(from, r), Some(BoxPart::Size(1)));
}

/// Two clicks at one spot, close together.
fn double_click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    drag(a, ctx, at, Vec2::ZERO);
    drag(a, ctx, at, Vec2::ZERO);
}

#[test]
fn a_double_click_on_the_curve_adds_a_ring_that_slides_and_turns() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    let before = vertices(&a);
    let at = middle(&a, 0) + (middle(&a, 1) - middle(&a, 0)) * 0.3;
    assert!(matches!(a.bend_box_hit(at, r), Some(BoxPart::Curve(_))));
    double_click(&mut a, &ctx, at);
    let rings = options(&a).rings;
    assert_eq!((rings.list.len(), rings.current), (3, 1), "{}", a.status);
    assert!((rings.list[1].at - 0.3).abs() < 0.02, "{rings:?}");
    assert_eq!(vertices(&a), before, "a new ring changes nothing yet");
    // It slides along the box, not off it, and not past the top one.
    let from = middle(&a, 1);
    let by = (middle(&a, 2) - from) * 0.5 + vec2(25., 0.);
    drag(&mut a, &ctx, from, by);
    let slid = options(&a).rings.list[1].at;
    assert!((slid - 0.65).abs() < 0.03, "{slid}");
    let from = middle(&a, 1);
    let by = (middle(&a, 2) - from) * 2.;
    drag(&mut a, &ctx, from, by);
    assert!(options(&a).rings.list[1].at < 1.);
    // Its own line turns the bend from there on; nothing twists and
    // Direction stays.
    let from = middle(&a, 1);
    let by = (middle(&a, 0) - from) * 0.5;
    drag(&mut a, &ctx, from, by);
    let line = middle(&a, 1) + vec2(35., 0.);
    assert_eq!(a.bend_box_hit(line, r), Some(BoxPart::Turn(1)));
    drag(&mut a, &ctx, line, vec2(30., 0.));
    let o = options(&a);
    let ring = o.rings.list[1];
    assert!(ring.turn.abs() > 5., "{:?}", o.rings);
    assert_eq!((o.direction, ring.twist), (0., 0.));
    assert_eq!(vertices(&a), before, "no bend yet, nothing to turn");
    // The top ring's line is the one that twists.
    let line = middle(&a, 2) + vec2(35., 0.);
    assert_eq!(a.bend_box_hit(line, r), Some(BoxPart::Turn(2)));
    drag(&mut a, &ctx, line, vec2(30., 0.));
    let o = options(&a);
    assert!(o.rings.list[2].twist.abs() > 5., "{:?}", o.rings);
    assert_eq!((o.rings.list[1], o.direction), (ring, 0.));
}

/// Drags ring `ring`'s red square with Ctrl held.
pub(super) fn ctrl_drag_middle(a: &mut Operandi, ring: usize, by: Vec2) {
    let base = a.shown_bend().unwrap();
    let start = screen(a, base.ring_middle(ring));
    let r = a.viewport_rect;
    let part = BoxPart::Middle(ring);
    a.bend_box_drag(&BoxDrag { base, part }, start, start + by, r, true);
}

/// Jason, 2026-12-30: Ctrl on a red square steps by 5 %, as the Position
/// row does.
#[test]
fn ctrl_steps_the_red_squares_by_five_percent() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let at = middle(&a, 0) + (middle(&a, 1) - middle(&a, 0)) * 0.32;
    double_click(&mut a, &ctx, at);
    let length = middle(&a, 2) - middle(&a, 0);
    ctrl_drag_middle(&mut a, 1, length * 0.24);
    let slid = options(&a).rings.list[1].at;
    assert!((slid - 0.55).abs() < 1e-9, "{slid}");
    // An end moves by 5 % of the box as it was; the ring keeps its share.
    let area = options(&a).area;
    ctrl_drag_middle(&mut a, 2, length * -0.22);
    let o = options(&a);
    assert!((o.area.length() / area.length() - 0.8).abs() < 1e-9);
    assert!(o.area.end(false).distance(area.end(false)) < 1e-9);
    assert_eq!(o.rings.list[1].at, slid);
}

/// Jason, 2026-12-30: a middle ring turned half round makes an S-curve.
#[test]
fn the_ball_bends_an_s() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    a.execute("tool.attr operandi.bendBox ringCount 3");
    a.execute("tool.attr operandi.bendBox ringCurrent 1");
    a.execute("tool.attr operandi.bendBox ringTurn 180");
    assert_eq!(options(&a).rings.list[1].turn, 180., "{}", a.status);
    let ball = screen(&a, a.bend_box_ball(&shown(&a), r).unwrap());
    drag(&mut a, &ctx, ball, vec2(40., 0.));
    let o = options(&a);
    assert!(o.strength > 5., "{}", o.strength);
    // The top leans over to the right but points straight up again.
    let up = o.curve_direction(0.);
    assert!((o.curve_direction(1.) - up).length() < 1e-9);
    let moved = screen(&a, a.bend_box_ball(&a.shown_bend().unwrap(), r).unwrap());
    assert!(moved.x > ball.x + 20., "{ball} to {moved}");
}

#[test]
fn dragging_the_curve_moves_the_whole_box() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let fitted = options(&a).area;
    let at = middle(&a, 0) + (middle(&a, 1) - middle(&a, 0)) * 0.3;
    drag(&mut a, &ctx, at, vec2(40., -20.));
    let o = options(&a);
    assert_eq!((o.area.size, o.strength), (fitted.size, 0.));
    let by = o.area.center - fitted.center;
    assert!(by.x > 0.01 && by.y > 0.01 && by.z.abs() < 1e-9, "{by}");
    let now = middle(&a, 0) + (middle(&a, 1) - middle(&a, 0)) * 0.3;
    assert!((now - (at + vec2(40., -20.))).length() < 1.5);
}

#[test]
fn ring_rows_step_add_and_remove() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let set = |a: &mut Operandi, row: &str| {
        a.execute(&format!("tool.attr operandi.bendBox {row}"));
        options(a).rings
    };
    assert_eq!(set(&mut a, "ringCount 4").list.len(), 4, "{}", a.status);
    // Past the last ring it stops at it.
    assert_eq!(set(&mut a, "ringCurrent 9").current, 3);
    // Scripts give percentages as shares, as for every tool.
    assert!((set(&mut a, "ringSize 0.4").list[3].size - 0.4).abs() < 1e-9);
    assert_eq!(set(&mut a, "ringCurrent 1").current, 1);
    assert!((set(&mut a, "ringTwist 15").list[1].twist - 15.).abs() < 1e-9);
    let turned = set(&mut a, "ringTurn 90").list[1];
    assert!((turned.turn - 90.).abs() < 1e-9 && (turned.twist - 15.).abs() < 1e-9);
    // Only the end rings have a falloff.
    assert_eq!(set(&mut a, "ringFalloff 0.5").list[1].falloff, 0.);
    // Each has its own amount of bend, but for the far end's.
    assert!((set(&mut a, "ringBend 1.5").list[1].bend - 1.5).abs() < 1e-9);
    set(&mut a, "ringCurrent 3");
    assert_eq!(set(&mut a, "ringBend 0.5").list[3].bend, 1.);
    set(&mut a, "ringCurrent 0");
    assert!((set(&mut a, "ringFalloff 0.5").list[0].falloff - 0.5).abs() < 1e-9);
    set(&mut a, "ringCurrent 1");
    let at = set(&mut a, "ringPosition 0.9").list;
    assert!(at[1].at < at[2].at, "{at:?}");
    assert_eq!(set(&mut a, "ringCount 1").list.len(), 2);
}

/// Drags away from the handles: middle steps through the rings, right
/// shapes the current one, as the panel's haul icons say.
#[test]
fn rings_haul_with_the_middle_and_right_buttons() {
    use crate::tools::haul_tests::haul;
    let ctx = Context::default();
    let mut a = started(&ctx);
    let go = |a: &mut Operandi, button, by| {
        let from = a.viewport_rect.left_top() + vec2(80., 120.);
        assert_eq!(a.bend_box_hit(from, a.viewport_rect), None);
        haul(a, &ctx, button, from, from + by, Modifiers::NONE);
        options(a)
    };
    let (middle, right) = (PointerButton::Middle, PointerButton::Secondary);
    a.execute("tool.attr operandi.bendBox ringCount 4");
    let o = go(&mut a, middle, vec2(-300., 0.));
    assert_eq!(o.rings.current, 0);
    let o = go(&mut a, middle, vec2(0., -40.));
    assert!(o.rings.list[0].falloff > 0.1, "{:?}", o.rings);
    // It stops at its ends instead of refusing.
    let o = go(&mut a, middle, vec2(0., 400.));
    assert_eq!(o.rings.list[0].falloff, 0., "{}", a.status);
    assert_eq!(
        o.rings.list[0].bend, 1.,
        "the bottom ring's drag is its Falloff"
    );
    // On a ring in between the same drag is its Bend.
    a.execute("tool.attr operandi.bendBox ringCurrent 1");
    let o = go(&mut a, middle, vec2(0., -40.));
    assert!(o.rings.list[1].bend > 1.1, "{:?}", o.rings);
    a.execute("tool.attr operandi.bendBox ringCurrent 0");
    let o = go(&mut a, middle, vec2(300., 0.));
    assert_eq!(o.rings.current, o.rings.list.len() - 1);
    let o = go(&mut a, right, vec2(0., -40.));
    assert!(o.rings.picked().size > 1.1, "{:?}", o.rings);
    let o = go(&mut a, right, vec2(40., 0.));
    assert!(o.rings.picked().twist > 10., "{:?}", o.rings);
    assert_eq!((o.strength, o.direction), (0., 0.));
}

#[test]
fn a_click_on_the_mesh_starts_the_bend_there() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let fitted = options(&a).area;
    a.execute("tool.attr operandi.bendBox strength 20");
    // Halfway up, to the side of the curve.
    let half = screen(
        &a,
        fitted.center + fitted.rotation * DVec3::new(0.6, 0., 0.),
    );
    assert_eq!(a.bend_box_hit(half, a.viewport_rect), None);
    drag(&mut a, &ctx, half, Vec2::ZERO);
    let o = options(&a);
    assert!(o.area.length() < fitted.length() * 0.7, "{}", a.status);
    assert!((o.area.end(true) - fitted.end(true)).length() < 1e-9);
    assert!((o.strength - 20.).abs() < 1e-9, "the bend is kept");
    // One undo step, and a click in empty space does nothing.
    a.run(Command::Undo);
    assert_eq!(options(&a).area, fitted);
    let empty = screen(&a, fitted.end(true)) + vec2(170., -60.);
    drag(&mut a, &ctx, empty, Vec2::ZERO);
    assert_eq!(options(&a).area, fitted);
}

/// Jason, 2026-12-30: the mesh shades where the current ring acts.
#[test]
fn the_current_ring_shades_its_reach() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let id = a.editor.scene.active().unwrap().id;
    let start = vertices(&a);
    let shaded = |a: &Operandi, wanted: fn(DVec3) -> f32| {
        let tint = a.falloff_tint().expect("shading");
        assert_eq!((tint.item, tint.weights.len()), (id, start.len()));
        for (p, w) in start.iter().zip(tint.weights.iter()) {
            assert!((w - wanted(*p)).abs() < 1e-5, "{p}: {w}");
        }
        tint.weights
    };
    // The top ring is current at the start: the bend shows.
    let first = shaded(&a, |p| f32::from(u8::from(p.y > 0.)));
    // Bending works nothing out again: what it reaches is the same.
    a.execute("tool.attr operandi.bendBox strength 40");
    assert_ne!(vertices(&a), start, "{}", a.status);
    let same = a.falloff_tint().unwrap().weights;
    assert!(std::sync::Arc::ptr_eq(&first, &same));
    // The start's ring shows the bend too, not the part that stays, until
    // it shapes the mesh itself.
    a.execute("tool.attr operandi.bendBox ringCurrent 0");
    shaded(&a, |p| f32::from(u8::from(p.y > 0.)));
    a.execute("tool.attr operandi.bendBox ringSize 0.5");
    shaded(&a, |p| f32::from(u8::from(p.y < 0.)));
    // The falloff shading's own switch hides it, and a real falloff wins.
    a.show_falloffs = false;
    assert!(a.falloff_tint().is_none());
    a.show_falloffs = true;
    a.editor.spatial_falloff = Some(operandi_core::Falloff::Linear(
        operandi_core::LinearFalloff {
            start: DVec3::X * -1.,
            end: DVec3::X,
            ..Default::default()
        },
    ));
    let tint = a.falloff_tint().expect("the falloff's own shading");
    let side = |v: usize| (tint.weights[v] - (1. - start[v].x as f32) / 2.).abs() < 1e-5;
    assert!((0..start.len()).all(side), "{:?}", tint.weights);
    a.editor.spatial_falloff = None;
    a.run(Command::Drop);
    assert!(a.falloff_tint().is_none());
}

/// Every shape DForm paints with the pointer at `hover`.
fn painted(a: &Operandi, ctx: &Context, hover: Option<Pos2>) -> usize {
    let (r, layer) = (a.viewport_rect, egui::LayerId::background());
    ctx.graphics_mut(|g| *g.entry(layer) = Default::default());
    a.draw_bend_box(&egui::Painter::new(ctx.clone(), layer, r), r, hover);
    ctx.graphics(|g| g.get(layer).map_or(0, |list| list.all_entries().count()))
}

/// Jason, 2026-12-30: the view was busy, so the box's outline is a switch,
/// off to start with; the handles stay and the choice is remembered.
#[test]
fn the_box_outline_is_off_until_asked_for() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    assert!(!options(&a).show_box);
    let without = painted(&a, &ctx, None);
    assert!(without > 0, "the handles");
    a.execute("tool.attr operandi.bendBox showBox true");
    assert!(options(&a).show_box, "{}", a.status);
    assert!(painted(&a, &ctx, None) > without);
    a.run(Command::Drop);
    a.execute("tool.set operandi.bendBox on");
    assert!(options(&a).show_box, "remembered");
}

/// Only the current ring and the one pointed at show an arrow and a green
/// square; the others' appear before a press can take them.
#[test]
fn a_ring_shows_its_handles_when_pointed_at() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    let quiet = painted(&a, &ctx, None);
    let o = options(&a);
    let square = |a: &Operandi, i| screen(a, a.bend_size_square(&shown(a), i, r).unwrap());
    for (at, more) in [
        (screen(&a, o.on_curve(0., DVec3::ZERO)), true),
        (square(&a, 0), true),
        (square(&a, 1), false),
    ] {
        assert!(a.bend_box_hit(at, r).is_some());
        assert_eq!(painted(&a, &ctx, Some(at)) > quiet, more, "{at}");
    }
    // On the way from the red square to the green one they stay, whatever
    // is in between; well away from the ring they go.
    let (from, to) = (screen(&a, o.on_curve(0., DVec3::ZERO)), square(&a, 0));
    assert!(from.distance(to) > 40., "{from} {to}");
    for step in 0..=20 {
        let at = from.lerp(to, step as f32 / 20.);
        assert!(painted(&a, &ctx, Some(at)) > quiet, "step {step}");
    }
    let away = r.left_top() + vec2(40., 40.);
    assert_eq!(a.bend_box_hit(away, r), None);
    assert_eq!(painted(&a, &ctx, Some(away)), quiet);
    // Between the squares, but not come from a ring: nothing shows.
    assert_eq!(
        painted(&a, &ctx, Some(from.lerp(to, 0.5) + vec2(0., 12.))),
        quiet
    );
    // The same number whichever ring is current: one shows them all.
    a.execute("tool.attr operandi.bendBox ringCurrent 0");
    assert_eq!(painted(&a, &ctx, None), quiet);
}

/// Scripts, saved toolbox buttons and key maps made while DForm was called
/// Bend++ keep working (renamed 2026-12-31).
#[test]
fn the_old_name_still_works() {
    use crate::input_devices::keymap_file;
    let ctx = Context::default();
    let mut a = started(&ctx);
    a.run(Command::Drop);
    a.execute("Bend++");
    assert_eq!(a.editor.live_tool_label(), Some("DForm"), "{}", a.status);

    let saved = br#"{"version": 2,
        "bindings": [
            {"chord": "Ctrl+Alt+B", "command": "Bend++"},
            {"chord": "Ctrl+Alt+F", "command": "Fit", "scope": {"tools": ["Bend++", "Bend"]}}],
        "removed": [{"chord": "Ctrl+Alt+G", "command": "Bend++"}]}"#;
    let file = keymap_file::read(saved).unwrap();
    assert_eq!(file.bindings[0].command, "DForm");
    assert_eq!(file.bindings[1].scope.tools, ["DForm", "Bend"]);
    assert_eq!(file.removed[0].command, "DForm");
}
