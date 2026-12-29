//! #2721: Element Push, Soft Drag and the Soft Selection tools keep what a
//! drag did when the next one works on another element or selection.
use crate::drag_anywhere_tests::Rig;
use crate::*;

const DRAG: Vec2 = vec2(12., -30.);
const TOLERANCE: f64 = 1e-6;

fn preset_rig(preset: &str) -> Rig {
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.run(Command::ActivatePreset(preset.into()));
    rig.frame(vec![]);
    rig
}

/// Element Push with nothing selected, so it works on the whole grid.
fn push_rig() -> Rig {
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.editor.scene.selection.faces = vec![].into();
    rig.a.run(Command::ActivatePreset("ElementPush".into()));
    rig.frame(vec![]);
    rig
}

/// Drag from the grid's own position (x, y).
fn drag_at(rig: &mut Rig, x: f64, y: f64) {
    let view = rig.a.viewport_rect;
    let from = rig.a.camera.project(DVec3::new(x, y, 0.), view).unwrap().0;
    rig.drag(from, DRAG);
}

fn points(rig: &Rig) -> Vec<DVec3> {
    rig.a.editor.scene.active().unwrap().mesh.vertices.clone()
}

/// How far point `v` of the grid is from where it started.
fn moved(rig: &Rig, v: usize) -> DVec3 {
    points(rig)[v] - DVec3::new((v % 4) as f64, (v / 4) as f64, 0.)
}

fn open_preset(rig: &Rig) -> Option<String> {
    rig.a.editor.session.preset.as_ref().map(|p| p.id.clone())
}

#[test]
fn element_push_keeps_each_push_and_starts_the_next_at_zero() {
    let mut rig = push_rig();
    let start = points(&rig);
    // Polygon 0's middle, then polygon 8's: they share no point.
    drag_at(&mut rig, 0.5, 0.5);
    let first = points(&rig);
    let push = moved(&rig, 0).z;
    assert!(push.abs() > TOLERANCE, "{}", rig.a.status);
    drag_at(&mut rig, 2.5, 2.5);
    assert!((moved(&rig, 0).z - push).abs() < TOLERANCE);
    assert!((moved(&rig, 15).z - push).abs() < TOLERANCE);
    let second = points(&rig);
    // Undo steps back one push at a time, and Redo puts it back.
    rig.a.run(Command::Undo);
    assert_eq!(points(&rig), first);
    rig.a.run(Command::Redo);
    assert_eq!(points(&rig), second);
    // Drop keeps both as one step.
    rig.a.run(Command::Drop);
    assert_eq!(points(&rig), second);
    rig.a.run(Command::Undo);
    assert_eq!(points(&rig), start);
}

#[test]
fn undoing_a_push_goes_back_to_its_own_element() {
    let mut rig = push_rig();
    drag_at(&mut rig, 0.5, 0.5);
    let first = rig.a.editor.falloff_element;
    drag_at(&mut rig, 0.5, 0.5);
    let twice = points(&rig);
    assert!(moved(&rig, 0).length() > TOLERANCE);
    drag_at(&mut rig, 2.5, 2.5);
    rig.a.run(Command::Undo);
    assert_eq!(points(&rig), twice);
    rig.a.run(Command::Undo);
    assert_eq!(rig.a.editor.falloff_element, first);
}

#[test]
fn cancel_takes_back_every_push() {
    let mut rig = push_rig();
    let start = points(&rig);
    drag_at(&mut rig, 0.5, 0.5);
    drag_at(&mut rig, 2.5, 2.5);
    assert!(moved(&rig, 0).length() > TOLERANCE);
    assert!(moved(&rig, 15).length() > TOLERANCE);
    rig.a.run(Command::Cancel);
    assert_eq!(points(&rig), start);
}

#[test]
fn soft_drag_keeps_each_drag() {
    let mut rig = preset_rig("xfrm.softDrag");
    let start = points(&rig);
    // The circle reaches only the point pressed on.
    drag_at(&mut rig, 1., 1.);
    let first = points(&rig);
    let by = moved(&rig, 5);
    assert!(by.length() > TOLERANCE, "{}", rig.a.status);
    drag_at(&mut rig, 2., 2.);
    assert!(moved(&rig, 5).distance(by) < TOLERANCE);
    assert!(moved(&rig, 10).distance(by) < TOLERANCE);
    rig.a.run(Command::Undo);
    assert_eq!(points(&rig), first);
    rig.a.run(Command::Undo);
    assert_eq!(points(&rig), start);
}

#[test]
fn soft_drag_stays_open_after_a_drag_that_reached_nothing() {
    let mut rig = preset_rig("xfrm.softDrag");
    let start = points(&rig);
    // The middle of a polygon: no point is inside the circle.
    drag_at(&mut rig, 0.5, 0.5);
    assert_eq!(points(&rig), start);
    drag_at(&mut rig, 2., 1.);
    assert_eq!(open_preset(&rig).as_deref(), Some("xfrm.softDrag"));
    let mut reference = preset_rig("xfrm.softDrag");
    drag_at(&mut reference, 2., 1.);
    assert!(moved(&rig, 6).distance(moved(&reference, 6)) < TOLERANCE);
    assert_eq!(moved(&rig, 5), DVec3::ZERO);
}

#[test]
fn move_with_an_element_falloff_keeps_each_drag() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.run(Command::SpatialFalloff(Some(Falloff::Element(
        Default::default(),
    ))));
    rig.activate(Tool::Move);
    rig.a.editor.scene.selection.faces = vec![].into();
    drag_at(&mut rig, 0.5, 0.5);
    let by = moved(&rig, 0);
    assert!(by.length() > TOLERANCE, "{}", rig.a.status);
    drag_at(&mut rig, 2.5, 2.5);
    assert!(moved(&rig, 0).distance(by) < TOLERANCE);
    assert!(moved(&rig, 15).distance(by) < TOLERANCE);
}

#[test]
fn soft_selection_move_goes_on_to_another_selection() {
    let mut rig = preset_rig("SoftSelectionMove");
    let mut falloff = rig.a.editor.spatial_falloff.unwrap();
    let Falloff::SoftSelection(soft) = &mut falloff else {
        panic!("the Soft Selection falloff");
    };
    soft.radius = 0.25;
    rig.a.run(Command::SpatialFalloff(Some(falloff)));
    let corner = rig.corner();
    rig.drag(corner, DRAG);
    let first = points(&rig);
    let selected = rig.a.editor.scene.selection.faces.len();
    rig.a.execute("select.expand");
    assert!(rig.a.editor.scene.selection.faces.len() > selected);
    assert_eq!(points(&rig), first, "the first drag stays");
    assert_eq!(open_preset(&rig).as_deref(), Some("SoftSelectionMove"));
    assert_eq!(rig.a.editor.spatial_falloff, Some(falloff), "its Radius");
    // Dropping it gives back the falloff the user had: none.
    rig.a.run(Command::Drop);
    assert_eq!(rig.a.editor.spatial_falloff, None);
}

/// An edit in the Schematic sets the open tool aside (#2719); a tool preset
/// comes back with the radius it had.
#[test]
fn soft_selection_move_keeps_its_radius_over_a_graph_edit() {
    let mut rig = preset_rig("SoftSelectionMove");
    let mut falloff = rig.a.editor.spatial_falloff.unwrap();
    let Falloff::SoftSelection(soft) = &mut falloff else {
        panic!("the Soft Selection falloff");
    };
    soft.radius = 0.25;
    rig.a.run(Command::SpatialFalloff(Some(falloff)));
    let pages = rig.a.editor.scene.animation.rig.workspaces.len();
    rig.a
        .schematic_run(vec!["operandi.rig.workspaceAdd name:{Page}".into()]);
    assert_eq!(rig.a.last_failure, None);
    assert_eq!(rig.a.editor.scene.animation.rig.workspaces.len(), pages + 1);
    assert_eq!(open_preset(&rig).as_deref(), Some("SoftSelectionMove"));
    assert_eq!(rig.a.editor.spatial_falloff, Some(falloff), "its Radius");
}
