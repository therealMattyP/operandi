//! The Checker's pictures as the fill shader and the card see them.
use super::*;
use crate::Operandi;
use crate::gpu_memory::{GIB, Sample};
use eframe::egui::{Context, vec2};

/// The shader's sizes add up to the buffer's.
#[test]
fn a_place_holds_every_size_of_a_picture() {
    let pixels = Picture::named("arrows").unwrap().pixels().unwrap();
    assert_eq!(pixels.levels.concat().len(), TEXELS as usize);
    // Where the shader looks for each size (`op_checker_level`).
    let mut start = 0;
    for (level, held) in pixels.levels.iter().enumerate() {
        let n = SIZE >> level;
        assert_eq!(4 * (SIZE * SIZE - n * n) / 3, start);
        start += held.len() as u32;
    }
}

fn drawn(app: &mut Operandi, ctx: &Context) -> Vec<u8> {
    for _ in 0..3 {
        crate::tests::draw(app, ctx, vec2(900., 600.), vec![]);
    }
    let gpu = app.viewport_gpu.as_ref().unwrap();
    gpu.read_view(app.active_view).unwrap().1
}

/// From here on every reading of the card says this, however often the app
/// asks and whatever else runs on the machine: a real one can land between
/// two frames and bring a dropped picture back.
fn card_reads(app: &mut Operandi, used: u64) {
    let budget = 64 * GIB;
    app.gpu_memory
        .set_test_card_reading(Sample { used, budget });
}

/// UVC-11, 16: each picture shows on a plain cube at once, a colour one in
/// colour; the card holds those shown, and without room for them the cube
/// has Numbered.
#[test]
fn each_picture_shows_on_the_model() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("the Checker's pictures need a graphics adapter");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = crate::tests::box_app();
    app.viewport_gpu = Some(ViewportGpu::new(state));
    card_reads(&mut app, GIB);
    let plain = drawn(&mut app, &ctx);
    app.execute("operandi.view3d.showChecker true");
    let numbered = drawn(&mut app, &ctx);
    assert!(plain != numbered, "the cube has no check");
    let held = |app: &Operandi| {
        app.viewport_gpu
            .as_ref()
            .unwrap()
            .checker_pictures
            .held
            .len()
    };
    assert_eq!(held(&app), 0, "Numbered needs no pixels");
    let mut seen = vec![plain, numbered.clone()];
    for name in ["numbered_color", "arrows", "lines"] {
        app.execute(&format!("operandi.view3d.checkerImage name:{name}"));
        let now = drawn(&mut app, &ctx);
        assert!(!seen.contains(&now), "{name} looks like another");
        seen.push(now);
    }
    assert!(held(&app) > 0);
    // Over the mark for optional pictures, under the one for meshes.
    card_reads(&mut app, 48 * GIB);
    assert!(drawn(&mut app, &ctx) == numbered, "no room: Numbered");
    assert_eq!(held(&app), 0);
    card_reads(&mut app, GIB);
    let lines = seen.last().unwrap();
    assert!(drawn(&mut app, &ctx) == *lines, "room again: Lines");
}
