//! Dragging a light's Properties number shows the light changing in the
//! viewport (glyph, handles, viewport lighting) before the release writes
//! it to the scene (light_preview.rs).
use crate::light_preview::LightPreview;
use crate::tests::box_app;
use crate::*;
use operandi_core::camera_light::{LightEdit, LightKind};

fn view_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// A selected spot light in a view that shows lights, in Item mode.
fn spot_app() -> (Operandi, u64) {
    let mut a = box_app();
    a.camera.distance = 20.;
    a.display.settings.drawing.lights = true;
    a.run(Command::Mode(Mode::Item));
    a.add_item(operandi_core::item_list::AddItemKind::Light(
        LightKind::Spot,
    ));
    let id = a.editor.scene.selection.item.unwrap();
    (a, id)
}

/// What `locator_number` does each frame of a Cone Angle drag.
fn drag_cone(a: &mut Operandi, id: u64, radians: f64) {
    a.locator_draft = Some((id, "cone", radians.to_degrees()));
    a.preview_light_row(
        "cone",
        Command::EditLight {
            item: id,
            edit: LightEdit::ConeAngle(radians),
        },
    );
}

fn glyph(a: &Operandi, id: u64) -> Vec<camera_light_ui::Mark> {
    let item = a.editor.scene.item(id).unwrap();
    a.glyph_marks(item, view_rect()).expect("the spot draws")
}

/// The glyph a light with `cone` would draw, from a scene that has it.
fn glyph_with_cone(a: &Operandi, id: u64, cone: f64) -> Vec<camera_light_ui::Mark> {
    let mut light = a.editor.scene.item(id).unwrap().light.clone().unwrap();
    light.cone_angle = cone;
    let world = a.editor.scene.world_matrix(id).unwrap();
    camera_light_ui::light_marks(world, &light, true)
}

#[test]
fn spot_glyph_follows_a_cone_angle_drag_before_release() {
    let (mut a, id) = spot_app();
    let before = a.editor.scene.item(id).unwrap().light.clone().unwrap();
    let wider = before.cone_angle + 0.4;
    drag_cone(&mut a, id, wider);
    assert_eq!(glyph(&a, id), glyph_with_cone(&a, id, wider));
    assert_ne!(glyph(&a, id), glyph_with_cone(&a, id, before.cone_angle));
    // The scene waits for the release (one undo step).
    assert_eq!(
        a.editor.scene.item(id).unwrap().light.as_ref(),
        Some(&before)
    );
}

#[test]
fn preview_ends_when_the_row_lets_go_of_the_draft() {
    let (mut a, id) = spot_app();
    let cone = a
        .editor
        .scene
        .item(id)
        .unwrap()
        .light
        .as_ref()
        .unwrap()
        .cone_angle;
    drag_cone(&mut a, id, cone + 0.4);
    assert!(a.light_preview().is_some());
    // Another row took the draft: the cone preview no longer shows.
    a.locator_draft = Some((id, "edge", 3.));
    assert!(a.light_preview().is_none());
    assert_eq!(glyph(&a, id), glyph_with_cone(&a, id, cone));
}

#[test]
fn spot_handles_follow_the_drag() {
    let (mut a, id) = spot_app();
    a.activate(Tool::Move);
    let r = view_rect();
    let before = a.item_handles(r).expect("Move shows the spot's handles");
    let cone = a
        .editor
        .scene
        .item(id)
        .unwrap()
        .light
        .as_ref()
        .unwrap()
        .cone_angle;
    drag_cone(&mut a, id, cone * 0.5);
    let during = a.item_handles(r).unwrap();
    let grab = |h: &camera_light_handles::Handles| {
        h.grabs
            .iter()
            .find(|(g, _)| *g == camera_light_handles::Grab::SpotCone)
            .unwrap()
            .1
    };
    let at = a.editor.scene.world_matrix(id).unwrap().w_axis.truncate();
    // The cone grab sits on the cone's edge: a narrower cone brings it
    // closer to the light.
    assert!(grab(&during).distance(at) < grab(&before).distance(at));
}

#[test]
fn viewport_lighting_follows_the_drag_only_for_the_dragged_lights() {
    use crate::graphics::viewport_lighting::{lights, lights_shown};
    let (mut a, id) = spot_app();
    let scene = a.editor.scene.clone();
    let head = glam::Vec3::Y;
    let plain = lights(
        &scene,
        Some(crate::view::advanced_view::Lighting::Scene),
        false,
        head,
    );
    let cone = scene.item(id).unwrap().light.as_ref().unwrap().cone_angle;
    drag_cone(&mut a, id, cone * 0.5);
    let shown = lights_shown(
        &scene,
        Some(crate::view::advanced_view::Lighting::Scene),
        false,
        head,
        a.light_preview(),
    );
    assert_ne!(plain, shown);
    let other = LightPreview {
        item: id + 1000,
        key: "cone",
        targets: vec![id + 1000],
        edit: LightEdit::ConeAngle(cone * 0.5),
    };
    assert_eq!(
        plain,
        lights_shown(
            &scene,
            Some(crate::view::advanced_view::Lighting::Scene),
            false,
            head,
            Some(&other)
        )
    );
}
