//! GitHub #24: the Scale tool's handles reach 0% (they stopped at 0.1%),
//! and a drag that starts at 0 can grow again.
use crate::tests::box_app;
use crate::*;

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

fn delta(a: &Operandi) -> DVec3 {
    a.editor.session.live.as_ref().unwrap().params.delta
}

#[test]
fn scale_handles_reach_zero_and_grow_back() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    let original = a.editor.scene.active().unwrap().mesh.clone();
    a.activate(Tool::Scale);
    let start = pos2(400., 300.);
    // The center handle: far left/down goes to exactly 0, not 0.1%.
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    a.update_handle(
        viewport::SCALE_UNIFORM_HANDLE,
        base,
        start,
        start + vec2(-400., 400.),
        Tool::Scale,
        rect(),
    );
    assert_eq!(delta(&a), DVec3::ZERO, "{}", a.status);
    // From 0 a drag right grows all three axes together.
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    a.update_handle(
        viewport::SCALE_UNIFORM_HANDLE,
        base,
        start,
        start + vec2(50., 0.),
        Tool::Scale,
        rect(),
    );
    let grown = 50. * crate::viewport::FREE_SCALE_PER_PX;
    assert!(
        (delta(&a) - DVec3::splat(grown)).abs().max_element() < 1e-9,
        "{}",
        delta(&a)
    );
    // An axis handle dragged far back past its centre stops at 0.
    let handles = a.handles(rect());
    let (axis, origin, end, _) = handles
        .iter()
        .find(|h| h.0 < 3)
        .cloned()
        .expect("an axis handle");
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    a.update_handle(
        axis,
        base,
        end,
        origin - (end - origin) * 40.,
        Tool::Scale,
        rect(),
    );
    let d = delta(&a);
    assert_eq!(d[axis], 0., "{d}");
    assert!(d.is_finite());
    // The preview is finite and the drop is one undo step that undoes.
    let steps = a.editor.history.undo.len();
    a.run(Command::Drop);
    let after = a.editor.scene.active().unwrap().mesh.clone();
    assert!(after.vertices.iter().all(|v| v.is_finite()));
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    a.run(Command::Undo);
    assert_eq!(*a.editor.scene.active().unwrap().mesh, *original);
}

#[test]
fn negative_scale_handles_mirror_items() {
    use crate::viewport::plane_handles::PLANE_HANDLE_BASE;

    for (handle, constrain, expected) in [
        (0, false, DVec3::new(-1., 1., 1.)),
        (0, true, -DVec3::ONE),
        (viewport::SCALE_UNIFORM_HANDLE, false, -DVec3::ONE),
        (PLANE_HANDLE_BASE + 2, false, DVec3::new(-1., -1., 1.)),
    ] {
        let mut a = box_app();
        a.camera.view = View::Front;
        a.run(Command::Mode(Mode::Item));
        let id = a.editor.scene.active().unwrap().id;
        a.run(Command::SelectItem(Some(id)));
        a.activate(Tool::Scale);
        let mut base = a.editor.session.live.as_ref().unwrap().params.clone();
        base.negative_scale = true;
        a.run(Command::Preview(base.clone()));
        a.handle_constrain = constrain;

        let start = pos2(400., 300.);
        let (start, travel) = if handle == viewport::SCALE_UNIFORM_HANDLE {
            (start, vec2((-2. / viewport::FREE_SCALE_PER_PX) as f32, 0.))
        } else if handle >= PLANE_HANDLE_BASE {
            let circle = a.plane_ellipse(handle, rect()).unwrap().center;
            let center = a
                .camera
                .project(a.transform_handle_center(), rect())
                .unwrap()
                .0;
            (circle, (center - circle).normalized() * 200.)
        } else {
            let direction = a.handle_axis(0);
            let (_, right, up, _) = a.camera.basis();
            let screen = vec2(direction.dot(right) as f32, -direction.dot(up) as f32);
            (start, -screen * 200.)
        };
        // The drag crosses zero without making the item's matrix singular.
        a.update_handle(
            handle,
            base.clone(),
            start,
            start + travel * 0.5,
            Tool::Scale,
            rect(),
        );
        assert!(
            (delta(&a).abs().min_element() - 0.001).abs() < 1e-6,
            "handle {handle}: {} ({})",
            delta(&a),
            a.status
        );
        assert!(
            a.editor
                .session
                .live
                .as_ref()
                .unwrap()
                .preview_error
                .is_none()
        );
        a.update_handle(handle, base, start, start + travel, Tool::Scale, rect());
        assert!(
            delta(&a).abs_diff_eq(expected, 1e-5),
            "handle {handle}: {} ({})",
            delta(&a),
            a.status
        );
        let scale = a.editor.scene.active().unwrap().transform.scale;
        assert!(
            scale.abs_diff_eq(expected, 1e-5),
            "handle {handle}: {scale}"
        );
    }
}
