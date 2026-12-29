use crate::Operandi;
use crate::camera::{Camera, View};
use crate::layouts_tests::{data_root, launch};
use eframe::egui::Context;
use glam::DVec3;

/// A view turned, rolled, panned and zoomed away from the default look.
fn crooked(view: View) -> Camera {
    Camera {
        view,
        target: DVec3::new(3., -1., 2.),
        distance: 21.,
        yaw: 2.1,
        pitch: -0.4,
        roll: 0.9,
        lens: Camera::default().lens * 2.,
        near_depth: 0.5,
        near_distance: 21.,
        ..Camera::default()
    }
}

/// Jason, 2026-12-28: the app opened at the crooked angle left at quit.
#[test]
fn the_app_opens_at_the_default_look() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    a.camera = crooked(View::Perspective);
    a.persist_layout_on_exit();
    drop(a);
    let mut b = launch(&root, &ctx);
    assert_eq!(b.camera, Camera::default());
    // Turning it and leaving the layout keeps the angle in this session.
    b.camera = crooked(View::Perspective);
    let left = b.camera.clone();
    b.execute("layout.restore UV");
    b.execute("layout.restore Model");
    assert_eq!(b.camera, left);
}

#[test]
fn a_flat_view_stays_flat_and_locked_after_a_restart() {
    let root = data_root();
    let ctx = Context::default();
    let mut a = launch(&root, &ctx);
    a.camera = Camera {
        lock: Some(Default::default()),
        ..crooked(View::Top)
    };
    a.persist_layout_on_exit();
    drop(a);
    let b = launch(&root, &ctx);
    assert_eq!(b.camera.view, View::Top);
    assert!(b.camera.lock.is_some());
    assert_eq!(b.camera.target, DVec3::ZERO);
    assert_eq!(b.camera.distance, Camera::default().distance);
}

#[test]
fn a_new_scene_opens_at_the_default_look_and_the_old_one_keeps_its_view() {
    let mut a = Operandi::empty();
    a.initialize_new_document();
    a.camera = crooked(View::Perspective);
    let left = a.camera.clone();
    a.new_scene_tab();
    assert_eq!(a.camera, Camera::default());
    assert!(a.switch_scene(0));
    assert_eq!(a.camera, left);
}

#[test]
fn closing_the_last_scene_leaves_the_default_look() {
    let mut a = Operandi::empty();
    a.initialize_new_document();
    a.camera = crooked(View::Perspective);
    a.close_active_scene();
    assert_eq!(a.camera, Camera::default());
}

/// A view looking through a camera keeps doing so; leaving it goes to the
/// default look.
#[test]
fn a_camera_view_keeps_looking_through_its_camera() {
    let mut view = crooked(View::Perspective);
    view.own_view = Some(view.pose());
    view.through = true;
    let home = view.at_home();
    assert!(home.through);
    assert_eq!(home.pose(), view.pose());
    assert_eq!(home.own_view, Some(Camera::default().pose()));
}
