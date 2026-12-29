//! The render camera highlight (Operandi addition, Jason 2026-12-22):
//! with two or more cameras, the render camera draws in the Render Camera
//! colour with a marker above it that stays when it's selected, and its
//! Items-list name is that colour too (still bold, CL-21).
//!
//! Acceptance criteria:
//! 1. One camera: no marker, plain name colour (bold kept).
//! 2. Two cameras: only the render camera gets the marker and the
//!    coloured name; Set Render Camera moves both.
//! 3. Selected, the render camera keeps its marker and coloured name.
//! 4. A click on the marker picks its camera.
use crate::camera_light_ui::Mark;
use crate::items_tree::ItemKey;
use crate::tests::box_app;
use crate::*;

fn view_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// The box app in Item mode with cameras shown and `n` cameras spread
/// along X; the selection cleared.
fn scene_with_cameras(n: usize) -> (Operandi, Vec<u64>) {
    let mut a = box_app();
    a.camera.distance = 30.;
    a.display.settings.drawing.cameras = true;
    a.run(Command::Mode(Mode::Item));
    let mut ids = Vec::new();
    for k in 0..n {
        a.run(Command::NewCamera);
        let id = a.editor.scene.selection.item.unwrap();
        a.editor.scene.item_mut(id).unwrap().transform.translation =
            DVec3::new(6. * k as f64 - 3., 0., 0.);
        ids.push(id);
    }
    a.run(Command::ClearSelection);
    (a, ids)
}

fn marker(a: &Operandi, id: u64) -> Option<DVec3> {
    let item = a.editor.scene.item(id).unwrap();
    a.glyph_marks(item, view_rect())
        .expect("the camera draws")
        .into_iter()
        .find_map(|m| match m {
            Mark::RenderMarker(p) => Some(p),
            _ => None,
        })
}

fn name_style(a: &Operandi, id: u64) -> crate::tree_list::NameStyle {
    a.item_rows()
        .into_iter()
        .find(|r| matches!(r.key, ItemKey::Item(_, i) if i == id))
        .expect("the camera's row")
        .style
}

#[test]
fn one_camera_is_not_highlighted() {
    let (a, ids) = scene_with_cameras(1);
    assert_eq!(marker(&a, ids[0]), None);
    let style = name_style(&a, ids[0]);
    assert!(style.bold, "CL-21: the render camera stays bold");
    assert!(!style.render_camera);
}

#[test]
fn only_the_render_camera_is_highlighted_and_it_follows_set_render_camera() {
    let (mut a, ids) = scene_with_cameras(2);
    let render = a.editor.scene.render_camera().unwrap();
    let other = *ids.iter().find(|&&i| i != render).unwrap();
    assert!(marker(&a, render).is_some());
    assert_eq!(marker(&a, other), None);
    assert!(name_style(&a, render).render_camera);
    assert!(!name_style(&a, other).render_camera);
    a.run(Command::SetRenderCamera(other));
    assert!(marker(&a, other).is_some());
    assert_eq!(marker(&a, render), None);
    assert!(name_style(&a, other).render_camera);
    assert!(!name_style(&a, render).render_camera);
}

#[test]
fn a_selected_render_camera_keeps_its_marker_and_name_colour() {
    let (mut a, _) = scene_with_cameras(2);
    let render = a.editor.scene.render_camera().unwrap();
    a.run(Command::SelectItem(Some(render)));
    assert!(marker(&a, render).is_some());
    let style = name_style(&a, render);
    assert!(style.render_camera && style.bold);
    assert_eq!(
        crate::tree_list::name_color(crate::tree_list::Selected::Primary, style),
        theme::viewport::render_camera()
    );
}

#[test]
fn a_click_on_the_marker_picks_its_camera() {
    let (a, _) = scene_with_cameras(2);
    let render = a.editor.scene.render_camera().unwrap();
    let at = marker(&a, render).unwrap();
    let p = a.camera.project(at, view_rect()).unwrap().0;
    assert_eq!(a.pick_glyph(p, view_rect()), Some(render));
}

/// How many times drawing the view's marks looks for the render camera.
fn lookups_in_a_draw(a: &Operandi) -> u64 {
    let before = operandi_core::camera_light::highlight_lookups();
    let ctx = Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        let painter = ctx.layer_painter(egui::LayerId::background());
        a.draw_locators(&painter, view_rect());
    });
    operandi_core::camera_light::highlight_lookups() - before
}

/// Each lookup goes over every item: one per item made a view of 5,000
/// items take more than twice as long.
#[test]
fn more_items_do_not_look_for_the_render_camera_more_often() {
    let (mut a, _) = scene_with_cameras(2);
    let few = lookups_in_a_draw(&a);
    for _ in 0..20 {
        a.run(Command::AddItem(
            operandi_core::item_list::AddItemKind::Locator,
        ));
    }
    a.run(Command::ClearSelection);
    assert_eq!(lookups_in_a_draw(&a), few);
}
