//! Painting: how long a stroke's start takes (press to first dab on
//! screen) and its frames, on a Sub-D sphere with a 2048 image. Opt-in
//! probe, run optimised:
//! `cargo test --release -p operandi-app paint_stroke_speed_probe -- --ignored --nocapture`
use crate::tests::{draw, pointer};
use crate::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);

/// A Sub-D sphere with a black `resolution` texture and Paintbrush on,
/// drawn.
fn subd_sphere(resolution: u32) -> Option<(Operandi, Context)> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.run(Command::InsertUnit {
        tool: Tool::Sphere,
        destination: operandi_core::UnitDestination::ExistingMesh,
    });
    a.run(Command::ToggleSubdivision(
        operandi_core::subdivision::Toggle::Subdivision,
    ));
    a.execute(&format!(
        "operandi.paint.addTexture kind:color resolution:{resolution} color:0,0,0"
    ));
    a.camera.view = crate::camera::View::Front;
    a.frame(false);
    a.execute("operandi.paint.paintbrush");
    a.execute("operandi.paint.set size:20");
    for _ in 0..4 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    Some((a, ctx))
}

/// One stroke: (press frame, slowest drag frame, release frame).
pub(crate) fn timed_stroke(a: &mut Operandi, ctx: &Context, at: egui::Vec2) -> [Duration; 3] {
    let c = a.viewport_rect.center() + at;
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(c)]);
    let t = Instant::now();
    let _ = draw(a, ctx, SIZE, vec![pointer(c, true, Modifiers::NONE)]);
    let press = t.elapsed();
    let mut worst = Duration::ZERO;
    for k in 1..12 {
        let t = Instant::now();
        let _ = draw(
            a,
            ctx,
            SIZE,
            vec![Event::PointerMoved(c + vec2(k as f32 * 3., 0.))],
        );
        worst = worst.max(t.elapsed());
    }
    let t = Instant::now();
    let _ = draw(
        a,
        ctx,
        SIZE,
        vec![pointer(c + vec2(33., 0.), false, Modifiers::NONE)],
    );
    let release = t.elapsed();
    for _ in 0..2 {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
    [press, worst, release]
}

/// Optimised: every stroke's press frame (first dab on screen) and drag
/// frames stay within a 60 Hz frame (16 ms), its release within two.
/// Before the stroke-start work (2026-11-18): press 260-310 ms, drag
/// frames ~51 ms, release ~48 ms.
#[test]
#[ignore = "speed probe: run with --release --ignored --nocapture"]
fn paint_stroke_speed_probe() {
    // OPERANDI_PAINT_SIZE=4096 probes another image size (1024..8192).
    let resolution = std::env::var("OPERANDI_PAINT_SIZE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(2048);
    let Some((mut a, ctx)) = subd_sphere(resolution) else {
        println!("no graphics device");
        return;
    };
    let gate = resolution <= 2048 && !cfg!(debug_assertions);
    for (n, at) in [
        vec2(0., 0.),
        vec2(-40., 20.),
        vec2(30., -30.),
        vec2(10., 40.),
    ]
    .into_iter()
    .enumerate()
    {
        let [press, worst, release] = timed_stroke(&mut a, &ctx, at);
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        println!(
            "stroke {n}: press {:.1} ms, slowest drag frame {:.1} ms, release {:.1} ms",
            ms(press),
            ms(worst),
            ms(release)
        );
        if gate {
            assert!(ms(press) < 16., "stroke {n}: press {:.1} ms", ms(press));
            assert!(
                ms(worst) < 16.,
                "stroke {n}: drag frame {:.1} ms",
                ms(worst)
            );
            assert!(
                ms(release) < 32.,
                "stroke {n}: release {:.1} ms",
                ms(release)
            );
        }
    }
}

/// A press builds nothing the last stroke already had (the texels are kept
/// per mesh, level, map and size, and made before the first press), and a
/// stroke sends only its changed rectangles to the card: no whole picture
/// is uploaded while it runs or at its release.
#[test]
fn a_stroke_starts_without_rebuilding_or_uploading() {
    let Some((mut a, ctx)) = subd_sphere(512) else {
        println!("no graphics device");
        return;
    };
    let builds = operandi_core::paint_stroke::surface_builds();
    let (uploads, patches) = a.viewport_gpu.as_ref().unwrap().image_traffic();
    let painted = |a: &Operandi| {
        let image = a.current_image().unwrap();
        a.editor.scene.paint.buffers[&image].clone()
    };
    let before = painted(&a);
    for at in [vec2(0., 0.), vec2(-30., 10.), vec2(20., -20.)] {
        let _ = timed_stroke(&mut a, &ctx, at);
    }
    assert_eq!(
        operandi_core::paint_stroke::surface_builds(),
        builds,
        "made before the first press, kept after"
    );
    let (now_uploads, now_patches) = a.viewport_gpu.as_ref().unwrap().image_traffic();
    assert_eq!(now_uploads, uploads, "no whole picture uploaded");
    assert!(now_patches > patches, "rectangles written instead");
    // The strokes are recorded, one undo step each.
    assert!(!Arc::ptr_eq(&before, &painted(&a)));
    for _ in 0..3 {
        a.execute("app.undo");
    }
    assert!(Arc::ptr_eq(&before, &painted(&a)), "undone to the start");
    // An undo writes the strokes' tiles back into the card's picture:
    // rectangles, no whole picture, and the card shows the press's pixels.
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    let gpu = a.viewport_gpu.as_ref().unwrap();
    let (undo_uploads, undo_patches) = gpu.image_traffic();
    assert_eq!(
        undo_uploads, uploads,
        "no whole picture uploaded at the undo"
    );
    assert!(undo_patches > now_patches, "the undo wrote rectangles");
    let image = a.current_image().unwrap();
    let key = a
        .resident_cache
        .painted_texture(image)
        .expect("on the card");
    assert_eq!(
        gpu.painted_pixels(key).expect("a painted picture"),
        crate::gpu_scene::painted_image(&before).rgba,
        "the card shows the undone pixels"
    );
    // Redo likewise.
    for _ in 0..3 {
        a.execute("app.redo");
    }
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    let gpu = a.viewport_gpu.as_ref().unwrap();
    assert_eq!(gpu.image_traffic().0, uploads, "no upload at the redo");
    let key = a
        .resident_cache
        .painted_texture(image)
        .expect("on the card");
    assert_eq!(
        gpu.painted_pixels(key).expect("a painted picture"),
        crate::gpu_scene::painted_image(&painted(&a)).rgba,
        "the card shows the redone pixels"
    );
}

/// The UV view's, Image Viewer's and Images list's picture of an image is
/// one texture, its changed tiles written in place (PNT-Q19), not a new
/// texture per change.
#[test]
fn a_changed_picture_keeps_its_egui_texture() {
    use operandi_core::paint::pixels::{Depth, Format, Layout, PaintImage};
    let ctx = Context::default();
    let layout = Layout {
        width: 256,
        height: 256,
        format: Format::Rgba,
        depth: Depth::U8,
    };
    let first = Arc::new(PaintImage::new(layout).unwrap());
    let t = crate::painting_viewer::texture_of(&ctx, "test-picture", 7u64, &first);
    let mut next = (*first).clone();
    next.set(70 * 256 + 130, [1., 0., 0., 1.]);
    let next = Arc::new(next);
    assert_eq!(next.changed_tiles(&first).unwrap(), vec![(2, 1)]);
    let u = crate::painting_viewer::texture_of(&ctx, "test-picture", 7u64, &next);
    assert_eq!(t.id(), u.id(), "the same texture, patched");
    let again = crate::painting_viewer::texture_of(&ctx, "test-picture", 7u64, &next);
    assert_eq!(again.id(), t.id());
}
