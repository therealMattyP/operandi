//! Symmetry's unpaired points from the graphics card: the squares the shapes
//! gave, past the 10,000 those stopped at.
use super::*;
use crate::view::camera::View;
use crate::viewport::falloff_marks_gpu::tests::{SIZE, differing, picture, view};
use crate::viewport::falloff_weights::tests::app;
use glam::DVec3;
use operandi_core::Symmetry;

/// A live Move on a grid of `side` x `side` polygons set off the symmetry
/// plane, so none of its points has a partner.
fn lopsided(side: u32) -> Operandi {
    let mut a = app(side);
    a.run(Command::SpatialFalloff(None));
    let item = a.editor.scene.active_mut().unwrap();
    for p in &mut item.mesh.vertices {
        p.x += 3.;
    }
    item.transform.translation = DVec3::new(-3., 0.2, -0.1);
    item.transform.rotation = DVec3::new(20., 0., 10.);
    let faces = item.mesh.faces.len() as u32;
    a.run(Command::Symmetry(Symmetry::x()));
    a.editor.scene.selection.faces = (0..faces).collect::<Vec<_>>().into();
    a.run(Command::Activate(Tool::Move));
    let points = a.editor.scene.active().unwrap().mesh.vertices.len();
    assert_eq!(a.editor.symmetry_unpaired.len(), points, "{}", a.status);
    let item = a.editor.scene.active().unwrap();
    let corner = item.mesh.vertices[points - 1];
    a.camera.target = (a.editor.scene).world_point(item.id, corner - DVec3::new(0.2, 0., 0.2));
    a.camera.distance = 1.;
    a
}

/// Squares stand on whole pixels both ways, so the pictures are the same.
/// A point that falls on the edge of a pixel may round the other way, which
/// moves a whole square, and cards differ in that.
#[test]
fn the_card_draws_the_same_squares() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let mut a = lopsided(40);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    for (kind, ppp) in [
        (View::Perspective, 1.),
        (View::Top, 1.),
        (View::Perspective, 1.5),
        (View::Perspective, 2.),
    ] {
        a.camera.view = kind;
        let item = a.editor.scene.active().unwrap();
        let shapes = picture(&state, ppp, |p| {
            a.paint_unpaired_points(&p.with_clip_rect(view()), view(), item);
        });
        let card = picture(&state, ppp, |p| a.draw_unpaired_points(p, view()));
        let (far, lit) = differing(&shapes, &card, 1);
        println!("{kind:?} {ppp}: {far} of {lit} pixels differ");
        if let Some(dir) = std::env::var_os("OPERANDI_FALLOFF_PICTURES") {
            for (way, pixels) in [("shapes", &shapes), ("card", &card)] {
                let file = format!("unpaired-{kind:?}-{ppp}-{way}.png");
                let path = std::path::Path::new(&dir).join(file);
                let colours = image::ColorType::Rgba8;
                image::save_buffer(path, pixels, SIZE[0], SIZE[1], colours).unwrap();
            }
        }
        assert!(lit > 2_000, "{kind:?} drew only {lit} pixels");
        assert!(far * 50 < lit, "{kind:?} {ppp}: {far} of {lit} differ");
    }
}

/// Every unpaired point of a big mesh is drawn, and the lists go away when
/// the tool does.
#[test]
fn a_big_mesh_shows_every_unpaired_point() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let mut a = lopsided(150);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    a.camera.view = View::Top;
    let points = a.editor.symmetry_unpaired.len();
    assert!(points > 2 * PAINTED_POINTS);
    // The last point alone, against a picture of all but it: the shapes never
    // got that far.
    let all = picture(&state, 1., |p| a.draw_unpaired_points(p, view()));
    let item = a.editor.scene.active().unwrap();
    let last = a
        .editor
        .scene
        .world_point(item.id, *item.mesh.vertices.last().unwrap());
    let (at, _) = a.camera.project(last, view()).unwrap();
    let pixel = at.y as usize * SIZE[0] as usize + at.x as usize;
    assert_eq!(all[pixel * 4..][..3], palette::selection().to_array()[..3]);

    a.viewport_preferences.show_asymmetries = false;
    let none = picture(&state, 1., |p| a.draw_unpaired_points(p, view()));
    assert_eq!(differing(&none, &none, 0).1, 0, "nothing is drawn");
    assert!(a.unpaired_points_memo.points.borrow().is_empty());
}

/// The list is the same one until the points change, and never names a point
/// the mesh hasn't got.
#[test]
fn the_list_is_made_again_only_when_the_points_change() {
    let memo = UnpairedPointsMemo::default();
    let first = memo.points(&[1, 4, 9], 10);
    assert!(Arc::ptr_eq(&first, &memo.points(&[1, 4, 9], 10)));
    assert_eq!(*memo.points(&[1, 4, 9], 9), [1, 4]);
    assert_eq!(*memo.points(&[2], 9), [2]);
}

/// Few points, or no graphics card, are painted as shapes.
#[test]
fn without_a_card_the_squares_are_shapes() {
    let a = lopsided(40);
    let out = Context::default().run(Default::default(), |ctx| {
        a.draw_unpaired_points(&ctx.layer_painter(egui::LayerId::background()), view());
    });
    let squares = (out.shapes.iter())
        .filter(|s| matches!(s.shape, Shape::Rect(_)))
        .count();
    assert_eq!(squares, a.editor.symmetry_unpaired.len());
}

/// Times a frame's share of this on the processor, for a big mesh. Run by
/// hand with `--ignored --nocapture`.
#[test]
#[ignore = "timing, by hand"]
fn unpaired_points_speed() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    for side in [99, 300, 1_000] {
        let mut a = lopsided(side);
        a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
        let item = a.editor.scene.active().unwrap();
        let frames = |card: bool| {
            let mut times = Vec::new();
            for _ in 0..6 {
                let start = std::time::Instant::now();
                picture(&state, 1., |p| {
                    if card {
                        a.draw_unpaired_points(p, view());
                    } else {
                        a.paint_unpaired_points(p, view(), item);
                    }
                });
                times.push(start.elapsed().as_secs_f64() * 1e3);
            }
            times
        };
        let points = a.editor.symmetry_unpaired.len();
        println!(
            "{points} points, shapes (10,000 at most) {:.1?}",
            frames(false)
        );
        println!("{points} points, card {:.1?}", frames(true));
    }
}
