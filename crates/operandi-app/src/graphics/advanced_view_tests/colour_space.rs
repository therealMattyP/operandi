//! Viewport colour management (Advanced viewport §6, gpu/view_colour.rs).
use super::*;
use crate::gpu::view_colour;

/// VCM-01: a new view is OCIO. sRGB is left out of saved layouts, as
/// before OCIO became the default, so an older layout keeps its sRGB.
#[test]
fn colour_space_defaults_to_ocio_and_older_layouts_keep_srgb() {
    let options = Options::default();
    assert_eq!(options.color_space, ColorSpace::Ocio);
    let back: Options = serde_json::from_str(&serde_json::to_string(&options).unwrap()).unwrap();
    assert_eq!(back, options);
    let srgb = Options {
        color_space: ColorSpace::Srgb,
        ..options
    };
    let json = serde_json::to_string(&srgb).unwrap();
    assert!(
        !json.contains("color_space"),
        "older layouts stay as they were"
    );
    let back: Options = serde_json::from_str(&json).unwrap();
    assert_eq!(back, srgb);
    let linear = Options {
        color_space: ColorSpace::Linear,
        ..options
    };
    let json = serde_json::to_string(&linear).unwrap();
    let back: Options = serde_json::from_str(&json).unwrap();
    assert_eq!(back, linear);
    // A layout saved before the setting existed reads as sRGB.
    let old: Options = serde_json::from_str("{}").unwrap();
    assert_eq!(old.color_space, ColorSpace::Srgb);
}

#[test]
fn colour_space_is_per_view_and_quality_preset_chooses_ocio() {
    let mut app = Operandi::empty();
    app.start_layouts();
    app.display.settings.active.style = Style::Advanced;
    set(&mut app, "advancedColorSpace", "?");
    assert_eq!(app.status, "OCIO");
    set(&mut app, "advancedColorSpace", "Linear");
    set(&mut app, "advancedColorSpace", "?");
    assert_eq!(app.status, "Linear");
    app.split_view();
    set(&mut app, "advancedColorSpace", "sRGB");
    // VCM-01: the presets view through OCIO too.
    set(&mut app, "advancedPreset", "{Simplified Modelling}");
    assert_eq!(
        app.display.settings.drawing.advanced.color_space,
        ColorSpace::Ocio
    );
    set(&mut app, "advancedColorSpace", "sRGB");
    set(&mut app, "advancedPreset", "Quality");
    assert_eq!(
        app.display.settings.drawing.advanced.color_space,
        ColorSpace::Ocio
    );
    set(&mut app, "advancedColorSpace", "Foo");
    assert!(app.status.contains("Unknown Color Space"), "{}", app.status);
}

/// RP-01: the two built-in ACES configs Default OCIO Config offers bake.
#[test]
fn the_built_in_aces_configs_bake() {
    use operandi_core::ocio_config::{ACES_CG_URI, ACES_STUDIO_URI};
    for uri in [ACES_CG_URI, ACES_STUDIO_URI] {
        let table = view_colour::bake(uri).unwrap_or_else(|e| panic!("{uri}: {e}"));
        assert!(table.label.starts_with(uri), "{}", table.label);
    }
}

/// A config `$OCIO` may name: here the `ocio` crate's built-in one.
#[test]
fn a_config_bakes_a_rising_display_table() {
    let table = view_colour::bake("ocio://default").unwrap();
    let n = view_colour::LUT_SIZE as usize;
    assert_eq!(table.rgba.len(), n * n * n * 4);
    assert!(table.label.contains(" / "), "{}", table.label);
    let grey = |i: usize| table.rgba[((i * n + i) * n + i) * 4];
    assert!(grey(0).abs() < 1e-3, "black stays black: {}", grey(0));
    for i in 1..n {
        assert!(grey(i) > grey(i - 1), "the grey ramp rises at {i}");
    }
    // A display transform, not the identity: the default view tone-maps
    // the brightest viewport value below white.
    assert!(grey(n - 1) < 0.99, "{}", grey(n - 1));
    assert!(view_colour::bake("/no/such/config.ocio").is_err());
}

fn mean_luminance(picture: &image::RgbaImage) -> f64 {
    let lit: Vec<f64> = picture
        .pixels()
        .filter(|p| p[3] == 255)
        .map(|p| f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]))
        .collect();
    lit.iter().sum::<f64>() / lit.len().max(1) as f64
}

#[test]
fn advanced_colour_space_changes_the_picture_and_yields_to_memory() {
    use crate::gpu_memory::Sample;
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Viewport colour management needs a graphics adapter");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    set(&mut app, "advancedDither", "Off");
    let lut_bytes = |app: &Operandi| app.viewport_gpu.as_ref().unwrap().colour_lut_bytes();
    set(&mut app, "advancedColorSpace", "sRGB");
    let srgb = picture(&mut app, &ctx);
    assert_eq!(lut_bytes(&app), 0, "no table until a view asks for OCIO");

    // VCM-02: without `$OCIO`, OCIO shows the standard sRGB view, which
    // is the picture as drawn: no table.
    set(&mut app, "advancedColorSpace", "OCIO");
    assert!(
        picture(&mut app, &ctx) == srgb,
        "OCIO without a config is sRGB"
    );
    assert_eq!(lut_bytes(&app), 0);
    view_colour::use_config_for_tests("ocio://default");

    set(&mut app, "advancedColorSpace", "Linear");
    let linear = picture(&mut app, &ctx);
    assert!(mean_luminance(&linear) < mean_luminance(&srgb));
    assert_eq!(lut_bytes(&app), 0);

    set(&mut app, "advancedColorSpace", "OCIO");
    let ocio = picture(&mut app, &ctx);
    assert_ne!(ocio, srgb);
    assert_ne!(ocio, linear);
    assert_eq!(lut_bytes(&app), view_colour::lut_bytes());
    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [("srgb", &srgb), ("linear", &linear), ("ocio", &ocio)] {
            let path = std::path::Path::new(&folder).join(format!("avp-colour-{label}.png"));
            pixels.save(path).unwrap();
        }
    }

    // RP-01: the scene's config draws the OCIO views; a new config makes
    // a new table, and Standard draws as sRGB again.
    use operandi_core::ocio_config::OcioConfig;
    app.editor.scene.render.ocio_config = OcioConfig::AcesCg;
    app.hand_viewport_ocio_config();
    let aces_cg = picture(&mut app, &ctx);
    assert_eq!(lut_bytes(&app), view_colour::lut_bytes());
    assert_ne!(aces_cg, srgb);
    app.editor.scene.render.ocio_config = OcioConfig::AcesStudio;
    app.hand_viewport_ocio_config();
    let _ = picture(&mut app, &ctx);
    assert_eq!(
        lut_bytes(&app),
        view_colour::lut_bytes(),
        "one table at a time"
    );
    app.editor.scene.render.ocio_config = OcioConfig::Standard;
    app.hand_viewport_ocio_config();
    assert!(
        picture(&mut app, &ctx) == srgb,
        "Standard is the plain picture"
    );
    assert_eq!(lut_bytes(&app), 0);
    view_colour::use_config_for_tests("ocio://default");
    assert!(picture(&mut app, &ctx) == ocio);

    // Memory pressure drops the table: OCIO views draw as sRGB. The first
    // readings may shrink the shadow maps first.
    let budget = view_colour::lut_bytes() * 10;
    for _ in 0..3 {
        app.gpu_memory.set_test_card_reading(Sample {
            used: budget * 9 / 10,
            budget,
        });
        app.watch_gpu_memory();
    }
    assert_eq!(lut_bytes(&app), 0);
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 3 / 4,
        budget,
    });
    // Compared under the same pressure: the shadow maps may be smaller.
    let fallback = picture(&mut app, &ctx);
    assert_eq!(lut_bytes(&app), 0);
    set(&mut app, "advancedColorSpace", "sRGB");
    assert!(
        picture(&mut app, &ctx) == fallback,
        "no table draws as sRGB"
    );
    set(&mut app, "advancedColorSpace", "OCIO");
    app.gpu_memory.set_test_card_reading(Sample {
        used: view_colour::lut_bytes(),
        budget,
    });
    app.watch_gpu_memory();
    assert!(picture(&mut app, &ctx) != fallback, "the table comes back");
    assert_eq!(lut_bytes(&app), view_colour::lut_bytes());
}
