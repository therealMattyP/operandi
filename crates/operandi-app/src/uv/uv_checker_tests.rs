//! The UV view's Checker button, pressed in the real UV layout (#3151).
use crate::tests::{draw, pointer};
use crate::uv_editing_tests::uv_app;
use crate::*;

/// Wide enough that the UV view's header shows its Checker button.
const SIZE: Vec2 = vec2(2400., 1000.);

fn uv_layout() -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = uv_app(&ctx);
    // `uv_app` turned its 3D view to UV space; the layout has both.
    a.uv_views.clear();
    a.execute("layout.restore UV");
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

/// Where the UV view's Checker button is drawn.
fn checker_button(a: &mut Operandi, ctx: &Context) -> Pos2 {
    let out = draw(a, ctx, SIZE, vec![]);
    let found = out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == "Checker" => {
            Some(t.visual_bounding_rect().center())
        }
        _ => None,
    });
    found.expect("the UV view's Checker button")
}

fn press_checker(a: &mut Operandi, ctx: &Context) {
    let at = checker_button(a, ctx);
    for pressed in [true, false] {
        let events = vec![
            Event::PointerMoved(at),
            pointer(at, pressed, Modifiers::NONE),
        ];
        draw(a, ctx, SIZE, events);
    }
    draw(a, ctx, SIZE, vec![]);
}

/// Whether each view on screen, in the order UV views then 3D views, shows
/// the check.
fn shown(a: &Operandi) -> (Vec<bool>, Vec<bool>) {
    let (uv, model): (Vec<u32>, Vec<u32>) =
        a.view_rects.keys().partition(|&&view| a.is_uv_view(view));
    (
        uv.iter().map(|v| a.uv_views[v].show_checker).collect(),
        model
            .iter()
            .map(|v| a.displays[v].settings.drawing.checker)
            .collect(),
    )
}

#[test]
fn the_uv_views_checker_shows_on_the_model_too() {
    let (mut a, ctx) = uv_layout();
    let (uv, model) = shown(&a);
    assert!(!uv.is_empty() && !model.is_empty(), "{uv:?} {model:?}");
    press_checker(&mut a, &ctx);
    let (uv, model) = shown(&a);
    assert!(uv.contains(&true), "behind the UVs");
    assert!(model.iter().all(|&on| on), "on the model: {model:?}");
    press_checker(&mut a, &ctx);
    let (uv, model) = shown(&a);
    assert!(!uv.contains(&true) && !model.contains(&true), "both off");
}

/// Which view was clicked last makes no difference.
#[test]
fn the_uv_views_checker_reaches_an_active_3d_view() {
    let (mut a, ctx) = uv_layout();
    let model = *a
        .view_rects
        .keys()
        .find(|&&view| !a.is_uv_view(view))
        .unwrap();
    a.activate_view(model);
    press_checker(&mut a, &ctx);
    assert_eq!(shown(&a).1, [true]);
    a.activate_view(model);
    assert!(a.display.settings.drawing.checker);
}

/// One 3D view's own switch leaves the UV view alone.
#[test]
fn a_3d_views_own_checker_is_still_its_own() {
    let (mut a, ctx) = uv_layout();
    let model = *a
        .view_rects
        .keys()
        .find(|&&view| !a.is_uv_view(view))
        .unwrap();
    a.activate_view(model);
    a.execute("operandi.view3d.showChecker true");
    draw(&mut a, &ctx, SIZE, vec![]);
    let (uv, model) = shown(&a);
    assert!(!uv.contains(&true));
    assert_eq!(model, [true]);
}
