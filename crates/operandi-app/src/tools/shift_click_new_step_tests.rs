//! Shift+click / Shift+drag with a geometry creation tool keeps the step
//! and starts a new one with its amounts reset; the drag in the same press
//! shapes it (`viewport/shift_new_step.rs`; Jason 2026-12-16: "shift click
//! with the extrude tool active should start a new extrude operation, just
//! like bevel does").
use crate::tests::pointer;
use crate::tools::drag_anywhere_tests::{ONE, Rig, TWO, counts};
use crate::*;

/// The first drag, away from every handle.
const FIRST: Vec2 = vec2(30., -40.);

fn click(rig: &mut Rig, at: Pos2, m: Modifiers) {
    rig.frame(vec![Event::PointerMoved(at)]);
    rig.frame(vec![pointer(at, true, m)]);
    rig.frame(vec![pointer(at, false, m)]);
}

fn cap_z(rig: &Rig) -> f64 {
    let scene = &rig.a.editor.scene;
    let mesh = &scene.active().unwrap().mesh;
    scene
        .selection
        .faces
        .iter()
        .map(|&f| mesh.center(f as usize).z)
        .fold(f64::MIN, f64::max)
}

/// The reported bug: a Shift+drag kept the extrusion but the drag did
/// nothing. Now it is a second extrusion on the first one's cap.
#[test]
fn extrude_shift_drag_stacks_a_second_extrusion() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Extrude);
    let corner = rig.corner();
    rig.drag(corner, FIRST);
    assert_eq!(counts(&rig), ONE, "{}", rig.a.status);
    let first = rig.a.editor.scene.clone();
    rig.drag_with(corner, FIRST, Modifiers::SHIFT);
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
    assert_ne!(rig.a.editor.scene, first);
    assert_eq!(rig.tool(), Some(Tool::Extrude));
    // The new step started from zero: it moved the cap as far again.
    let extent = rig.params().extent;
    assert!(extent.length() > 0., "{extent}");

    rig.a.run(Command::Cancel); // the second extrusion only
    assert_eq!(rig.a.editor.scene, first, "{}", rig.a.status);
}

/// Shift+click alone keeps the extrusion and starts the next at zero,
/// as a fresh Extrude's first click does (DT-Q10); a plain drag then
/// shapes it.
#[test]
fn extrude_shift_click_then_drag_stacks_a_second_extrusion() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Extrude);
    let corner = rig.corner();
    rig.drag(corner, FIRST);
    let first_cap = cap_z(&rig);
    click(&mut rig, corner, Modifiers::SHIFT);
    assert_eq!(rig.params().extent, DVec3::ZERO, "values reset");
    rig.drag(corner, FIRST);
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
    assert!(cap_z(&rig) >= first_cap - 1e-9);
}

/// A Shift+drag on the Extrude gizmo does the same along that handle.
#[test]
fn extrude_shift_drag_on_a_handle_stacks_a_second_extrusion() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Extrude);
    let corner = rig.corner();
    rig.drag(corner, FIRST);
    let r = rig.a.viewport_rect;
    let (axis, start, end, _) = rig
        .a
        .handles(r)
        .into_iter()
        .find(|h| (h.2 - h.1).length() > 20.)
        .expect("Extrude shows its gizmo after a drag");
    let at = start + (end - start) * 0.8;
    assert_eq!(rig.a.handle_hit(at, r), Some(axis));
    rig.drag_with(at, (end - start).normalized() * 20., Modifiers::SHIFT);
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
}

/// Every creation tool that has a step to keep follows the same rule.
/// (Smart Inset is left out: this flat grid gives it nothing to do.)
#[test]
fn creation_tools_shift_drag_start_a_new_step() {
    let tools = [
        (Tool::Bevel, Mode::Polygon),
        (Tool::TwistBevel, Mode::Polygon),
        (Tool::Inset, Mode::Polygon),
        (Tool::Shift, Mode::Polygon),
        (Tool::EdgeExtrude, Mode::Edge),
        (Tool::VertexBevel, Mode::Vertex),
        (Tool::VertexExtrude, Mode::Vertex),
    ];
    for (tool, mode) in tools {
        let mut rig = Rig::new(mode);
        rig.activate(tool);
        let corner = rig.corner();
        rig.drag(corner, vec2(10., -10.));
        let one = counts(&rig);
        assert!(one.1 > 9, "{tool:?}: the first drag made a step");
        rig.drag_with(corner, vec2(10., -10.), Modifiers::SHIFT);
        let two = counts(&rig);
        assert!(
            two.1 > one.1,
            "{tool:?}: {one:?} -> {two:?} {}",
            rig.a.status
        );
        assert_eq!(rig.tool(), Some(tool));
    }
}

/// The new step's amounts start at zero ("reset tool"), so a Shift+click
/// alone adds nothing for the tools that need an amount. (Inset and
/// Extrude make their zero-size step on a click, as their first click
/// does.)
#[test]
fn shift_click_alone_resets_the_amounts() {
    for (tool, mode) in [
        (Tool::Bevel, Mode::Polygon),
        (Tool::VertexExtrude, Mode::Vertex),
    ] {
        let mut rig = Rig::new(mode);
        rig.activate(tool);
        let corner = rig.corner();
        rig.drag(corner, vec2(10., -10.));
        let one = counts(&rig);
        click(&mut rig, corner, Modifiers::SHIFT);
        let p = rig.params();
        assert_eq!((p.inset, p.shift), (0., 0.), "{tool:?}");
        assert_eq!(counts(&rig), one, "{tool:?}: the click adds nothing");
    }
}

/// Edge Extend keeps its own rule (same values again, EXT-RS-Q7); Edge
/// Bevel and Chamfer wait for research (SSN-Q1).
#[test]
fn shift_new_step_tools() {
    use crate::viewport::shift_new_step::shift_click_new_step_tool as new_step;
    assert!(new_step(Tool::Extrude) && new_step(Tool::Bevel) && new_step(Tool::TwistBevel));
    assert!(!new_step(Tool::EdgeExtend));
    assert!(
        !new_step(Tool::EdgeBevel) && !new_step(Tool::EdgeChamfer),
        "SSN-Q1"
    );
    assert!(!new_step(Tool::SmoothShift) && !new_step(Tool::Move));
}
