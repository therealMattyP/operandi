//! The Work Plane Tool (GS-43).
use super::work_plane_tool::WorkPlaneEdit;
use crate::create_utility::{Utility, UtilityFields};
use crate::tool_form::ToolFields;
use crate::*;

const VIEW: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2::new(800., 600.),
};

fn app() -> Operandi {
    let mut a = crate::tests::box_app();
    a.camera.view = crate::camera::View::Perspective;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 12.;
    // Steep enough that the automatic plane is the ground.
    a.camera.pitch = 0.9;
    a.execute("operandi.workPlane.tool");
    a
}
fn edit(a: &Operandi) -> WorkPlaneEdit {
    match a.utility {
        Some(Utility::WorkPlane(edit)) => edit,
        other => panic!("the tool is off: {other:?}"),
    }
}
fn at(a: &Operandi, p: DVec3) -> Pos2 {
    a.camera.project(p, VIEW).unwrap().0
}
/// Press at `from`, drag to `to` and let go.
fn drag(a: &mut Operandi, from: Pos2, to: Pos2) {
    let kind = a
        .utility_press(from, VIEW, Modifiers::NONE, false)
        .expect("the tool takes the press");
    let input::GestureKind::Utility(held) = kind else {
        panic!("blocked: {}", a.status);
    };
    a.utility_drag(&held, from, to, VIEW);
    a.utility_release(&held, to, VIEW);
}
fn click(a: &mut Operandi, p: DVec3) {
    let p = at(a, p);
    drag(a, p, p);
}
fn set_preview(a: &mut Operandi, preview: bool) {
    let edit = WorkPlaneEdit { preview, ..edit(a) };
    UtilityFields::publish(a, Utility::WorkPlane(edit)).unwrap();
}
fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 0.2
}

/// A click moves only the centre, onto the current plane, even over a
/// polygon; the real plane doesn't change until Preview is unticked.
#[test]
fn a_click_proposes_and_unticking_preview_sets_the_plane() {
    let mut a = app();
    let before = a.editor.scene.workplane.clone();
    assert!(edit(&a).preview && !edit(&a).placed);
    click(&mut a, DVec3::new(2., 0., 3.));
    let placed = edit(&a);
    assert!(near(placed.center, DVec3::new(2., 0., 3.)), "{placed:?}");
    assert_eq!(placed.center.y, 0.);
    assert_eq!(placed.degrees, DVec3::ZERO);
    // Over the box: still on the ground, not on its side.
    let over = at(&a, DVec3::ZERO);
    drag(&mut a, over, over);
    assert_eq!((edit(&a).center.y, edit(&a).degrees), (0., DVec3::ZERO));
    click(&mut a, DVec3::new(2., 0., 3.));
    assert_eq!(a.editor.scene.workplane, before, "only a proposal");

    set_preview(&mut a, false);
    let set = &a.editor.scene.workplane;
    assert!(set.fixed && near(set.center, DVec3::new(2., 0., 3.)));
    assert!(!edit(&a).preview);
    // The next click is a proposal again; the plane stays.
    let set = set.clone();
    click(&mut a, DVec3::new(-1., 0., 1.));
    assert!(edit(&a).preview);
    assert_eq!(a.editor.scene.workplane, set);
}

/// Dropping the tool with Preview ticked leaves nothing behind, and the
/// tool comes back with its last numbers.
#[test]
fn dropping_a_proposal_leaves_nothing_and_the_numbers_are_kept() {
    let mut a = app();
    let (scene, mark) = (a.editor.scene.clone(), a.editor.undo_step_mark());
    click(&mut a, DVec3::new(2., 0., 3.));
    let center = edit(&a).center;
    a.drop_utility();
    assert_eq!(a.editor.scene, scene);
    assert_eq!(a.editor.undo_step_mark(), mark);
    a.execute("operandi.workPlane.tool");
    let again = edit(&a);
    assert_eq!(again.center, center);
    assert!(again.preview && !again.placed, "handles wait for a click");
    // An applied plane stays when the tool goes.
    set_preview(&mut a, false);
    a.execute("operandi.workPlane.tool");
    assert!(a.utility.is_none(), "the command turns it off again");
    assert_eq!(a.editor.scene.workplane.center, center);
}

/// The squares turn the plane about its normal and the arrow lifts it;
/// neither changes anything else.
#[test]
fn the_squares_turn_and_the_arrow_lifts() {
    let mut a = app();
    click(&mut a, DVec3::ZERO);
    let start = edit(&a);
    let far = |a: &Operandi, axis: DVec3, share: f32| {
        let reach = 72. * a.handle_scale_at(start.center) * share;
        let (from, along) = a.handle_arrow(start.center, axis, reach, VIEW).unwrap();
        from + along
    };
    let red = far(&a, DVec3::X, 1.5);
    // Rotation Y 90 takes X to -Z.
    let to = at(&a, DVec3::new(0., 0., -2.));
    drag(&mut a, red, to);
    let turned = edit(&a);
    assert!((turned.degrees.y - 90.).abs() < 5., "{turned:?}");
    assert_eq!((turned.degrees.x, turned.degrees.z), (0., 0.));
    assert_eq!(turned.center, start.center);
    let tip = far(&a, DVec3::Y, 1.);
    let to = tip + (tip - at(&a, start.center));
    drag(&mut a, tip, to);
    let lifted = edit(&a);
    assert!(lifted.center.y > 0.1, "{lifted:?}");
    assert_eq!(
        (lifted.center.x, lifted.center.z),
        (start.center.x, start.center.z)
    );
    assert_eq!(lifted.degrees, turned.degrees);
}

/// Undo with the tool on: first the applying (Preview ticks again), then
/// the last click. Redo goes the same way back.
#[test]
fn undo_takes_back_the_applying_then_the_click() {
    let mut a = app();
    let before = a.editor.scene.workplane.clone();
    click(&mut a, DVec3::new(1., 0., 1.));
    let first = edit(&a);
    click(&mut a, DVec3::new(2., 0., 3.));
    let second = edit(&a);
    set_preview(&mut a, false);
    let set = a.editor.scene.workplane.clone();
    a.execute("Undo");
    assert_eq!(a.editor.scene.workplane, before);
    assert_eq!(edit(&a), second);
    a.execute("Undo");
    assert_eq!(edit(&a), first);
    a.execute("Redo");
    assert_eq!(edit(&a), second);
    a.execute("Redo");
    assert_eq!(a.editor.scene.workplane, set);
    assert!(!edit(&a).preview);
    // A newer step of the scene's own comes first.
    a.execute("operandi.workPlane.reset");
    a.execute("Undo");
    assert_eq!(a.editor.scene.workplane, set);
    assert!(!edit(&a).preview, "the tool's own steps are still there");
    a.execute("Undo");
    assert_eq!(a.editor.scene.workplane, before);
}

/// Typed numbers are a proposal too, one step each, and show their values.
#[test]
fn typed_numbers_are_a_proposal() {
    let mut a = app();
    let before = a.editor.scene.workplane.clone();
    let typed = WorkPlaneEdit {
        center: DVec3::new(0., 1., 0.),
        degrees: DVec3::new(30., 0., 0.),
        ..edit(&a)
    };
    let start = edit(&a);
    UtilityFields::publish(&mut a, Utility::WorkPlane(typed)).unwrap();
    assert_eq!(edit(&a), typed);
    assert_eq!(a.editor.scene.workplane, before);
    set_preview(&mut a, false);
    let (center, degrees) = operandi_core::workplane_edit::edit_values(&a.editor.scene.workplane);
    assert!(center.distance(typed.center) < 1e-9 && degrees.distance(typed.degrees) < 1e-6);
    // A click now lands on the tilted plane itself.
    let plane = a.editor.scene.workplane.clone();
    click(&mut a, DVec3::new(1., 1., 0.));
    let off = (edit(&a).center - plane.center).dot(plane.normal());
    assert!(off.abs() < 1e-9, "{off}");
    a.execute("Undo");
    a.execute("Undo");
    a.execute("Undo");
    assert_eq!(edit(&a), start);
}

/// The handles draw only for a clicked proposal.
#[test]
fn the_handles_show_after_a_click_and_go_when_applied() {
    let mut a = app();
    let shapes = |a: &Operandi| {
        let ctx = Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            a.draw_utility(&painter, VIEW, None);
        });
        output.shapes.len()
    };
    let none = shapes(&a);
    click(&mut a, DVec3::new(1., 0., 1.));
    assert!(shapes(&a) > none);
    set_preview(&mut a, false);
    assert_eq!(shapes(&a), none);
}
