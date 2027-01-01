//! The falloff's dots and Show Edge lines from the graphics card: the
//! pictures the shapes gave, at any size, sending only what changed.
use super::*;
use crate::uv_view::speed_tests::render;
use crate::view::camera::View;
use crate::viewport::falloff_weights::tests::app;
use crate::*;
use eframe::egui;
use glam::DVec3;
use operandi_core::{LinearFalloff, SoftSelectionFalloff};

pub(crate) const SIZE: [u32; 2] = [640, 480];

pub(crate) fn view() -> Rect {
    // Off the corner, as a view beside a panel is.
    Rect::from_min_max(pos2(40., 30.), pos2(SIZE[0] as f32, SIZE[1] as f32))
}

/// What `paint` draws over black, with egui's own shapes and the card's.
pub(crate) fn picture(
    state: &egui_wgpu::RenderState,
    pixels_per_point: f32,
    paint: impl Fn(&egui::Painter),
) -> Vec<u8> {
    let ctx = Context::default();
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            pos2(0., 0.),
            vec2(SIZE[0] as f32, SIZE[1] as f32) / pixels_per_point,
        )),
        ..Default::default()
    };
    ctx.set_pixels_per_point(pixels_per_point);
    let out = ctx.run(input, |ctx| {
        paint(&ctx.layer_painter(egui::LayerId::background()));
    });
    for (id, delta) in &out.textures_delta.set {
        (state.renderer.write()).update_texture(&state.device, &state.queue, *id, delta);
    }
    let jobs = ctx.tessellate(out.shapes, pixels_per_point);
    render(state, &jobs, SIZE, pixels_per_point)
}

/// Pixels further apart than `most` in some colour, and the lit ones in `a`.
pub(crate) fn differing(a: &[u8], b: &[u8], most: u8) -> (usize, usize) {
    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    let far = |(a, b): &(&[u8; 4], &[u8; 4])| (0..3).any(|k| a[k].abs_diff(b[k]) > most);
    let lit = |a: &&[u8; 4]| a[..3].iter().any(|&v| v > 0);
    (
        a.iter().zip(b).filter(far).count(),
        a.iter().filter(lit).count(),
    )
}

/// A grid of 41 x 41 points with a falloff across it, turned and moved.
fn placed_app(state: &egui_wgpu::RenderState) -> Operandi {
    let mut a = app(40);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    let item = a.editor.scene.active_mut().unwrap();
    item.transform.translation = DVec3::new(0.1, 0.2, -0.1);
    item.transform.rotation = DVec3::new(20., 30., 10.);
    a.camera.distance = 1.6;
    a
}

/// The same picture, but for the rims' softness. OPERANDI_FALLOFF_PICTURES
/// names a folder to keep the pictures in.
#[test]
fn the_card_draws_the_shapes_picture() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let mut a = placed_app(&state);
    for (kind, ppp) in [
        (View::Perspective, 1.),
        (View::Top, 1.),
        (View::Perspective, 2.),
    ] {
        a.camera.view = kind;
        let shown = a.falloff_weights().unwrap();
        let item = a.editor.scene.active().unwrap().clone();
        let some: Arc<[u32]> = (0..item.mesh.vertices.len() as u32).step_by(3).collect();
        for (name, marks) in [
            ("dots", Marks::EveryPoint),
            ("some dots", Marks::Points(&some)),
            ("lines", Marks::Edges),
        ] {
            let shapes = picture(&state, ppp, |p| {
                a.paint_falloff_marks(&p.with_clip_rect(view()), view(), &item, &shown, marks);
            });
            let card = picture(&state, ppp, |p| {
                let paint = a.marks_paint(view(), &item, &shown, marks).unwrap();
                p.add(egui_wgpu::Callback::new_paint_callback(view(), paint));
            });
            let (far, lit) = differing(&shapes, &card, 48);
            println!("{kind:?} {ppp} {name}: {far} of {lit} pixels differ");
            if let Some(dir) = std::env::var_os("OPERANDI_FALLOFF_PICTURES") {
                for (way, pixels) in [("shapes", &shapes), ("card", &card)] {
                    let file = format!("{kind:?}-{ppp}-{name}-{way}.png");
                    let path = std::path::Path::new(&dir).join(file);
                    let kind = image::ColorType::Rgba8;
                    image::save_buffer(path, pixels, SIZE[0], SIZE[1], kind).unwrap();
                }
            }
            assert!(lit > 2_000, "{kind:?} {name} drew only {lit} pixels");
            // Soft rims differ a little, most where lines meet.
            assert!(far * 25 < lit, "{kind:?} {name}: {far} of {lit} differ");
        }
    }
}

/// Greg's report, one step on: a big mesh shows its dots and lines too, and
/// the view has nothing to say about it.
#[test]
fn a_big_mesh_shows_dots_and_show_edge() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let mut a = app(200);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.display
        .set_style(crate::view_display::Style::Wireframe, false);
    a.editor.scene.selection.faces = vec![0].into();
    a.run(Command::SpatialFalloff(Some(Falloff::SoftSelection(
        SoftSelectionFalloff {
            radius: 0.5,
            show_edge: true,
            show_vertex: true,
            ..Default::default()
        },
    ))));
    assert!(a.editor.scene.active().unwrap().mesh.vertices.len() > 20_000);
    let callbacks = |a: &Operandi| {
        let out = Context::default().run(egui::RawInput::default(), |ctx| {
            a.draw_falloff(&ctx.layer_painter(egui::LayerId::background()), view());
        });
        (out.shapes.iter())
            .filter(|s| matches!(s.shape, Shape::Callback(_)))
            .count()
    };
    assert_eq!(callbacks(&a), 2, "lines and dots");
    assert!(a.falloff_notes().is_empty());
    a.display
        .set_style(crate::view_display::Style::Shaded, false);
    assert_eq!(callbacks(&a), 1, "a shaded view has only the lines");
    a.show_falloffs = false;
    assert_eq!(callbacks(&a), 0);
    let made = a.falloff_marks_memo.0.borrow();
    assert!(made.points.is_none(), "holds a mesh");
}

/// A falloff that goes away gives its room on the card back.
#[test]
fn the_card_lets_go_with_the_falloff() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let mut a = placed_app(&state);
    a.display
        .set_style(crate::view_display::Style::Wireframe, false);
    let held = || {
        let renderer = state.renderer.read();
        (renderer.callback_resources.get::<Resources>()).map(|res| res.lists.len())
    };
    picture(&state, 1., |p| a.draw_falloff(p, view()));
    assert_eq!(held(), Some(2), "points and weights");
    a.show_falloffs = false;
    picture(&state, 1., |p| a.draw_falloff(p, view()));
    assert_eq!(held(), Some(0));
}

/// A drag of the falloff sends its weights again and nothing else; a moved
/// point sends the points.
#[test]
fn only_what_changed_is_made_again() {
    let mut a = app(40);
    let lists = |a: &Operandi| {
        let shown = a.falloff_weights().unwrap();
        let mesh = a.editor.scene.active().unwrap().mesh.shared().clone();
        (a.falloff_marks_memo).lists(&mesh, Some(&shown.weights), Marks::Edges)
    };
    let same = |a: &Lists, b: &Lists| {
        let pairs = |l: &Lists| l.marks.clone().unwrap();
        [
            Arc::ptr_eq(&a.points, &b.points),
            Arc::ptr_eq(&a.weights, &b.weights),
            Arc::ptr_eq(&pairs(a), &pairs(b)),
        ]
    };
    let first = lists(&a);
    assert_eq!(same(&first, &lists(&a)), [true; 3]);
    a.run(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff {
            end: DVec3::X,
            ..Default::default()
        },
    ))));
    let second = lists(&a);
    assert_eq!(same(&first, &second), [true, false, true]);
    a.editor.scene.active_mut().unwrap().mesh.vertices[0].x += 0.01;
    assert_eq!(same(&second, &lists(&a)), [false, false, true]);
}

/// Every row is whole, whatever the count.
#[test]
fn lists_fill_whole_rows() {
    for (count, bytes) in [
        (0, 4),
        (1, 4),
        (5, 20),
        (SIDE, SIDE * 4),
        (SIDE + 1, SIDE * 8),
    ] {
        let list = rows(count, WEIGHT_BYTES, |i, out| {
            out.copy_from_slice(&(i as u32).to_le_bytes());
        });
        assert_eq!((list.count, list.bytes.len()), (count, bytes));
    }
}
