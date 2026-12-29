//! Align to Screen (GS-40..40d).
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1200., 900.);

fn app() -> (Operandi, Rect) {
    let mut a = box_app();
    let ctx = Context::default();
    a.camera.view = View::Perspective;
    draw(&mut a, &ctx, SIZE, vec![]);
    a.execute("operandi.workPlane.alignToScreen on");
    let r = a.nav_rect();
    (a, r)
}

fn spots(r: Rect) -> [Pos2; 3] {
    let c = r.center();
    [c, c + vec2(-90., 40.), c + vec2(70., 110.)]
}

#[test]
fn points_land_on_a_plane_facing_the_view_through_the_origin() {
    let (mut a, r) = app();
    // Panned, the plane still runs through the plane's centre, not through
    // the point the view looks at.
    a.camera.target = DVec3::new(0.4, 1.1, -0.3);
    let forward = a.camera.basis().3;
    for at in spots(r) {
        let p = a.placed_point(at, r, a.workplane_center()).unwrap();
        assert!(p.dot(forward).abs() < 1e-9, "{p}");
        let (back, _) = a.camera.project(p, r).unwrap();
        assert!(back.distance(at) < 0.01, "{back} {at}");
    }
}

#[test]
fn top_and_a_fixed_plane_are_not_affected() {
    let (mut a, r) = app();
    let with_and_without = |a: &mut Operandi| {
        let mut found = Vec::new();
        for on in [true, false] {
            a.units_preferences.align_to_screen = on;
            found.push(spots(r).map(|at| a.placed_point(at, r, a.workplane_center())));
        }
        a.units_preferences.align_to_screen = true;
        found
    };
    a.camera.view = View::Top;
    let top = with_and_without(&mut a);
    assert_eq!(top[0], top[1]);
    a.camera.view = View::Perspective;
    let free = with_and_without(&mut a);
    assert_ne!(free[0], free[1]);
    a.execute("operandi.workPlane.edit 0 1 0 0 0 0");
    let fixed = with_and_without(&mut a);
    assert_eq!(fixed[0], fixed[1]);
}

/// It is the app's setting: no undo step, no change to the scene, kept by
/// New Scene and by the preferences file.
#[test]
fn it_is_an_app_setting() {
    let (mut a, _) = app();
    let scene = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    a.execute("operandi.workPlane.alignToScreen");
    assert!(!a.units_preferences.align_to_screen);
    a.execute("operandi.workPlane.alignToScreen on");
    assert_eq!(a.editor.history.undo.len(), steps);
    assert!(a.editor.scene == scene, "the scene is as it was");
    assert!(!a.editor.scene.workplane.fixed, "the plane isn't on");
    let text = serde_json::to_string(&a.units_preferences).unwrap();
    let back: units_preferences::UnitsPreferences = serde_json::from_str(&text).unwrap();
    assert!(back.align_to_screen);
    a.execute("scene.new");
    assert!(a.units_preferences.align_to_screen);
}

/// The Pen keeps the plane of its first point when the view turns.
#[test]
fn a_pen_draft_stays_on_its_first_plane() {
    let (mut a, r) = app();
    a.run(Command::Mode(Mode::Polygon));
    a.execute("tool.set prim.pen on");
    let normal = a.camera.basis().3;
    let [first, second, third] = spots(r);
    a.pen_press(first, r, false);
    a.camera.yaw += 0.5;
    a.pen_press(second, r, false);
    a.pen_press(third, r, false);
    let draft = a.editor.session.pen_draft.as_ref().expect("a draft");
    assert_eq!(draft.points().len(), 3, "{}", a.status);
    for p in draft.points() {
        assert!(p.dot(normal).abs() < 1e-6, "{p}");
    }
}
