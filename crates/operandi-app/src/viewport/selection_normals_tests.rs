//! Show Selection Normals: a line out of each selected polygon, by shapes or
//! by the graphics card.
use super::*;
use crate::view::camera::View;
use crate::viewport::falloff_marks_gpu::tests::{SIZE, differing, picture, view};
use crate::viewport::falloff_weights::tests::app;

#[test]
fn one_line_per_selected_polygon_pointing_out() {
    let mut a = crate::tests::box_app();
    let id = a.editor.scene.items[0].id;
    a.editor.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    assert!(
        lines_of(&sources(&a.editor.scene)).is_empty(),
        "nothing selected"
    );
    let mesh = a.editor.scene.items[0].mesh.clone();
    a.editor.scene.selection.faces = vec![0, 2].into();
    let lines = lines_of(&sources(&a.editor.scene));
    assert_eq!(lines.len(), 2);
    for (line, f) in lines.iter().zip([0usize, 2]) {
        let along = (line[1] - line[0]).normalize();
        let world = a.editor.scene.world_matrix(id).unwrap();
        let expected = world.transform_vector3(mesh.normal(f)).normalize();
        assert!(along.dot(expected) > 0.999, "{along} vs {expected}");
    }
    // Other modes draw none.
    a.editor.scene.selection.mode = Mode::Vertex;
    assert!(lines_of(&sources(&a.editor.scene)).is_empty());
}

/// A wavy sheet of `side` x `side` polygons, all selected, far from the
/// world's centre.
fn wavy(side: u32) -> Operandi {
    let mut a = app(side);
    a.run(Command::SpatialFalloff(None));
    let item = a.editor.scene.active_mut().unwrap();
    for p in &mut item.mesh.vertices {
        p.y = 0.1 * (p.x * 9.).sin() * (p.z * 7.).cos();
    }
    item.transform.translation = DVec3::new(2_000., 0.2, -0.1);
    item.transform.rotation = DVec3::new(20., 30., 10.);
    let count = item.mesh.faces.len() as u32;
    a.camera.target = item.transform.translation;
    a.editor.scene.selection.faces = (0..count).collect::<Vec<_>>().into();
    a.display.settings.drawing.selection_normals = true;
    a
}

/// The same dashes, but for the softness of their rims and ends.
/// OPERANDI_NORMALS_PICTURES names a folder to keep the pictures in.
#[test]
fn the_card_draws_the_same_dashes() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let mut a = wavy(40);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    for (kind, ppp, distance) in [
        (View::Perspective, 1., 0.5),
        (View::Front, 1., 0.5),
        (View::Perspective, 2., 0.3),
    ] {
        a.camera.view = kind;
        a.camera.distance = distance;
        let shapes = picture(&state, ppp, |p| {
            let sources = sources(&a.editor.scene);
            a.paint_selection_normals(&p.with_clip_rect(view()), view(), &sources);
        });
        let card = picture(&state, ppp, |p| a.draw_selection_normals(p, view()));
        let light = |pixels: &[u8]| -> u64 { pixels.iter().map(|&v| u64::from(v)).sum() };
        let black = light(&picture(&state, ppp, |_| {}));
        let (far, lit) = differing(&shapes, &card, 48);
        let (before, after) = (light(&shapes) - black, light(&card) - black);
        println!("{kind:?} {ppp}: {far} of {lit} pixels differ, light {before} to {after}");
        if let Some(dir) = std::env::var_os("OPERANDI_NORMALS_PICTURES") {
            for (way, pixels) in [("shapes", &shapes), ("card", &card)] {
                let file = format!("normals-{kind:?}-{ppp}-{way}.png");
                let path = std::path::Path::new(&dir).join(file);
                let colours = image::ColorType::Rgba8;
                image::save_buffer(path, pixels, SIZE[0], SIZE[1], colours).unwrap();
            }
        }
        assert!(lit > 1_000, "{kind:?} drew only {lit} pixels");
        assert!(far * 30 < lit, "{kind:?} {ppp}: {far} of {lit} differ");
        assert!(before.abs_diff(after) * 20 < before, "{before} to {after}");
    }
}

/// The lines are kept until the selection or the mesh changes, and let go
/// once no view has drawn them for a frame.
#[test]
fn lines_are_made_again_only_when_something_changes() {
    let mut a = wavy(40);
    let memo = SelectionNormalsMemo::default();
    let made = |a: &Operandi, frame| {
        memo.lines(&sources(&a.editor.scene), frame);
        memo.0.borrow().as_ref().unwrap().from[0].1.as_ptr()
    };
    let first = made(&a, 1);
    assert_eq!(made(&a, 2), first);
    let tip = lines_of(&sources(&a.editor.scene))[5][1];
    a.editor.scene.active_mut().unwrap().mesh.vertices[5].y += 0.1;
    made(&a, 3);
    assert_ne!(lines_of(&sources(&a.editor.scene))[5][1], tip);
    let current = a.editor.scene.active().unwrap().mesh.shared().clone();
    let kept = || memo.0.borrow().as_ref().map(|m| m.from[0].0.clone());
    assert!(Shared::same(&kept().unwrap(), &current));

    // Another view that doesn't show them leaves them be.
    memo.release_unused(3, None);
    memo.release_unused(4, None);
    assert!(kept().is_some());
    memo.release_unused(5, None);
    assert!(kept().is_none());
}

/// Times a frame's share of this on the processor. Run by hand with
/// `--ignored --nocapture`.
#[test]
#[ignore = "timing, by hand"]
fn selection_normals_speed() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    for side in [50, 100, 300] {
        let mut a = wavy(side);
        a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
        a.camera.distance = 1.;
        for card in [false, true] {
            let mut times = Vec::new();
            for _ in 0..4 {
                let start = std::time::Instant::now();
                picture(&state, 1., |p| {
                    if card {
                        a.draw_selection_normals(p, view());
                    } else {
                        a.paint_selection_normals(p, view(), &sources(&a.editor.scene));
                    }
                });
                times.push(start.elapsed().as_secs_f64() * 1e3);
            }
            println!("{} polygons, card {card}: {times:.1?}", side * side);
        }
    }
}
