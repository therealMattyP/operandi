//! Jason, 2026-12-31: a handle's tooltip shows just above or below it, not
//! at the top or bottom of the view.
use crate::tests::{box_app, draw};
use crate::*;
use eframe::egui::{AreaState, Order};

const SIZE: Vec2 = vec2(1600., 1000.);
/// The farthest a tooltip's nearest edge may be from the pointer.
const NEAR: f32 = 40.;

fn context() -> Context {
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.;
        s.interaction.show_tooltips_only_when_still = false;
    });
    ctx
}

/// Where the tooltip shows with the pointer at `at`.
fn tip_at(a: &mut Operandi, ctx: &Context, at: Pos2) -> Option<Rect> {
    a.input_preferences.options.tooltip_delay = 0.;
    for _ in 0..4 {
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    ctx.memory(|m| {
        let tip = |l: &egui::LayerId| l.order == Order::Tooltip;
        m.areas().visible_layer_ids().into_iter().find(tip)
    })
    .and_then(|layer| AreaState::load(ctx, layer.id))
    .map(|area| area.rect())
}

/// `name`'s tooltip with the pointer at `at` is beside the pointer, in the
/// view, and not under the pointer.
fn assert_beside(a: &mut Operandi, ctx: &Context, name: &str, at: Pos2) {
    let tip = tip_at(a, ctx, at).unwrap_or_else(|| panic!("{name}: no tooltip at {at}"));
    assert!(
        tip.distance_to_pos(at) <= NEAR && !tip.contains(at),
        "{name}: {tip} for the pointer at {at}"
    );
    assert!(
        a.viewport_rect.expand(1.).contains_rect(tip),
        "{name}: {tip} leaves {}",
        a.viewport_rect
    );
}

/// A box with one polygon selected and `command`'s tool on.
fn with_tool(ctx: &Context, command: &str) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.camera.view = View::Perspective;
    a.execute(command);
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

#[test]
fn every_tools_handle_tip_shows_beside_the_pointer() {
    for command in ["Move", "Rotate", "Scale", "Transform", "Bevel"] {
        let ctx = context();
        let mut a = with_tool(&ctx, command);
        let r = a.viewport_rect;
        let ends: Vec<Pos2> = a
            .handles(r)
            .into_iter()
            .filter(|(id, _, end, _)| r.contains(*end) && a.handle_hit(*end, r) == Some(*id))
            .map(|(_, _, end, _)| end)
            .collect();
        assert!(!ends.is_empty(), "{command}: {}", a.status);
        for end in ends {
            assert_beside(&mut a, &ctx, command, end);
        }
    }
}

#[test]
fn a_falloffs_handle_tip_shows_beside_the_pointer() {
    let ctx = context();
    let mut a = with_tool(&ctx, "Move");
    a.run(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff::default(),
    ))));
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let (start, _) = a.falloff_handles(r)[0];
    let at = a.camera.project(start, r).unwrap().0;
    assert_beside(&mut a, &ctx, "falloff start", at);
}

#[test]
fn dforms_tips_face_away_from_the_mesh() {
    let ctx = context();
    let mut a = box_app();
    a.camera.view = View::Front;
    a.execute("DForm");
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let bend = a.shown_bend().unwrap();
    let on = |a: &Operandi, at: DVec3| a.camera.project(at, r).unwrap().0;
    let ball = on(&a, a.bend_box_ball(&bend, r).unwrap());
    let bottom = on(&a, bend.ring_middle(0));
    assert_beside(&mut a, &ctx, "ball", ball);
    assert_beside(&mut a, &ctx, "bottom ring", bottom);
    assert!(tip_at(&mut a, &ctx, ball).unwrap().bottom() < ball.y);
    assert!(tip_at(&mut a, &ctx, bottom).unwrap().top() > bottom.y);
}

/// The view's edges: the tip turns to the side with room.
#[test]
fn a_tip_near_the_views_edge_stays_in_the_view() {
    let ctx = context();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.execute("Select All");
    a.execute("Move");
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let start = a.camera.target;
    let (_, right, up, _) = a.camera.basis();
    let mut checked = 0;
    for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
        // Slide the view until the handles reach its edge.
        for step in 0..60 {
            a.camera.target = start + (right * x + up * y) * (f64::from(step) * 0.1);
            let near = |p: Pos2| r.contains(p) && !r.shrink(45.).contains(p);
            let at = a.handles(r).into_iter().find(|h| near(h.2)).map(|h| h.2);
            if let Some(at) = at.filter(|p| a.handle_hit(*p, r).is_some()) {
                assert_beside(&mut a, &ctx, "Move at the edge", at);
                checked += 1;
                break;
            }
        }
    }
    assert!(checked >= 3, "{checked} edges reached");
}
