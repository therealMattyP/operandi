//! MP-T11 RED-001..004 app routes for basic Polygon Reduction. The Polygon
//! panel Reduction row, viewport, Number field and Apply/Drop/Cancel buttons
//! receive synthetic egui pointer/key/text events at their drawn bounds; the
//! command routes are the production `execute` entry; a user remap is a
//! synthetic key event over the viewport. Geometry is judged by the core
//! test oracle (shared by path, independent of the reducer) and whole scenes
//! are compared with a separate `Editor` driven through the same kernel; that
//! comparison is integration evidence, not independent geometry parity.
//! These are worker-local synthetic-event checks: no native input, focus,
//! display-scale or native GUI claim is made.
//!
//! Fixture: the admitted original 25-point/32-triangle grid with its common
//! face values, every polygon explicitly selected, plus the fixture's
//! separate tagged unrelated item.
#[path = "../../../operandi-core/tests/support/reduction_oracle.rs"]
mod oracle;

use crate::*;

#[test]
fn reduction_request_does_not_confirm_or_drop_active_pen() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.selection.mode = Mode::Polygon;
    a.camera.view = View::Front;
    a.execute("tool.set prim.pen on");
    assert!(a.editor.session.pen_draft.is_some());
    a.editor.dispatch(Command::PenCapture(DVec3::ZERO)).unwrap();
    let scene = a.editor.scene.clone();
    let draft = a.editor.session.pen_draft.clone();
    let undo = a.editor.history.undo.clone();
    let redo = a.editor.history.redo.clone();
    let ids = a.editor.identities.current.clone();
    a.fields.insert("pen_x".into(), "bad".into());
    let fields = a.fields.clone();
    a.run(Command::ArmReduction);
    assert!(a.editor.session.reduction.is_none());
    assert_eq!(a.editor.session.pen_draft, draft);
    assert_eq!(a.editor.scene, scene);
    assert_eq!(a.editor.identities.current, ids);
    assert!(a.editor.history.undo == undo && a.editor.history.redo == redo);
    assert_eq!(a.fields, fields);
}

/// Jason, 2026-12-14: on a UV-mapped mesh Reduction did nothing, its
/// Number field didn't scrub, and a left/right viewport drag should change
/// Number like other tools. Start it as the toolbox does on a UV-mapped
/// torus: Number shows the current count, a drag left reduces the mesh for
/// real, a drag right brings polygons back.
#[test]
fn reduction_drag_reduces_a_uv_mapped_mesh() {
    use crate::tools::drag_anywhere_tests::Rig;
    let mut rig = Rig::new(Mode::Polygon);
    let torus = operandi_core::torus_mesh(&operandi_core::TorusParameters {
        make_uvs: true,
        ..Default::default()
    })
    .unwrap();
    assert!(!torus.uv_maps.is_empty());
    let source = torus.faces.len();
    rig.a.editor.scene.active_mut().unwrap().mesh = torus.into();
    rig.a.editor.scene.selection.faces.clear();
    rig.a.editor.history.undo.clear();
    rig.a.start_reduction();
    let count = {
        let session = rig.a.editor.session.reduction.as_ref().unwrap();
        assert!(session.initialized(), "{}", rig.a.status);
        session.parameters.number
    };
    assert!(count as usize >= source);
    rig.frame(vec![]);
    let faces = |rig: &Rig| rig.a.editor.scene.active().unwrap().mesh.faces.len();
    rig.drag(rig.corner(), vec2(-80., 0.));
    let reduced = faces(&rig);
    assert!(reduced < source, "{reduced} of {source}: {}", rig.a.status);
    let number = rig
        .a
        .editor
        .session
        .reduction
        .as_ref()
        .unwrap()
        .parameters
        .number;
    assert!(number < count, "{}", rig.a.status);
    // Up/down alone changes nothing (DT-17: one sideways value).
    rig.drag(rig.corner(), vec2(0., -80.));
    assert_eq!(faces(&rig), reduced);
    // Right raises Number again.
    rig.drag(rig.corner(), vec2(40., 0.));
    assert!(faces(&rig) > reduced, "{}", rig.a.status);
    // The Number field scrubs in whole steps, so a drag on it isn't refused.
    assert_eq!(
        crate::controls::scrub::Kind::for_field(crate::polygons::reduction_panel::NUMBER, "", None),
        crate::controls::scrub::Kind::Count
    );
}
