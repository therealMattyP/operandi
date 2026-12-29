use super::*;
use operandi_core::camera_light::{
    LightFalloff, LightKind, LightRender, LightSettings, ShadowType,
};
use operandi_core::{Mesh, MeshSlot, Transform};

fn add_light(app: &mut Operandi, light: LightSettings, position: DVec3, pitch: f64) -> u64 {
    app.editor
        .scene
        .add_light(
            light,
            Transform {
                translation: position,
                rotation: DVec3::new(pitch, 0., 0.),
                ..Default::default()
            },
        )
        .unwrap()
}

fn light(app: &mut Operandi, id: u64) -> &mut LightSettings {
    app.editor
        .scene
        .item_mut(id)
        .unwrap()
        .light
        .as_mut()
        .unwrap()
}

fn set_up(app: &mut Operandi) {
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    app.display.settings.inactive.overlay = view_display::Overlay::Uniform;
    app.editor.scene.select_item(None);
    app.display.settings.drawing.grid = false;
    app.display.settings.drawing.grid_axes = false;
    app.display.settings.drawing.ambient_intensity = 0;
    set(app, "advancedDither", "Off");
    set(app, "advancedDisplay", "{Without Wireframe and Widgets}");
    app.execute("view3d.showGnzShadows false");
}

fn capture(label: &str, image: &image::RgbaImage) {
    if let Some(folder) = std::env::var_os("OPERANDI_LIGHTING_CAPTURE_DIR") {
        image
            .save(std::path::Path::new(&folder).join(format!("{label}.png")))
            .unwrap();
    }
}

fn changed(a: &image::RgbaImage, b: &image::RgbaImage) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(a, b)| (0..3).any(|channel| a.0[channel].abs_diff(b.0[channel]) > 4))
        .count()
}

fn coloured_lights(app: &mut Operandi) -> u64 {
    for (position, colour) in [
        (DVec3::new(-2., 3., 3.), [1., 0., 0.]),
        (DVec3::new(2., 3., 3.), [0., 0., 1.]),
    ] {
        let id = add_light(
            app,
            LightSettings {
                color: colour,
                intensity: 0.65,
                falloff: LightFalloff::None,
                render: if colour[0] > 0. {
                    LightRender::On
                } else {
                    LightRender::Off
                },
                ..LightSettings::new(LightKind::Point)
            },
            position,
            0.,
        );
        if colour[2] > 0. {
            return id;
        }
    }
    unreachable!()
}

#[test]
fn advanced_scene_lights_add_in_basic_and_full_and_skip_simple() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    set_up(&mut app);
    let blue = coloured_lights(&mut app);
    set(&mut app, "advancedLighting", "Scene");
    let full_red = picture(&mut app, &ctx);
    light(&mut app, blue).render = LightRender::On;
    let full_both = picture(&mut app, &ctx);
    assert!(changed(&full_red, &full_both) > 500);
    assert!(
        full_red
            .pixels()
            .zip(full_both.pixels())
            .filter(|(a, b)| b[2] > a[2].saturating_add(10) && a[0] == b[0])
            .count()
            > 500
    );
    capture("two-lights", &full_both);

    set(&mut app, "advancedDetail", "Basic");
    let basic_both = picture(&mut app, &ctx);
    light(&mut app, blue).render = LightRender::Off;
    assert!(changed(&picture(&mut app, &ctx), &basic_both) > 500);
    set(&mut app, "advancedDetail", "Simple");
    app.execute("view3d.showGnzShadows true");
    let simple_red = picture(&mut app, &ctx);
    light(&mut app, blue).render = LightRender::On;
    assert_eq!(picture(&mut app, &ctx), simple_red);
    assert_eq!(app.viewport_gpu.as_ref().unwrap().shadow_bytes(), 0);
}

#[test]
fn advanced_area_samples_resolve_rough_and_smooth_highlights() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    set_up(&mut app);
    let area = add_light(
        &mut app,
        LightSettings {
            intensity: 8.,
            width: 1.6,
            height: 0.8,
            affect_diffuse: 0.,
            ..LightSettings::new(LightKind::Area)
        },
        DVec3::new(0., 2.3, 1.7),
        -0.7,
    );
    set(&mut app, "advancedLighting", "Scene");
    reflection_materials(&mut app, [0.17, 0.65]);
    let sampled = picture(&mut app, &ctx);
    capture("area-light", &sampled);
    set(&mut app, "advancedAreaLightSamples", "1");
    let centre = picture(&mut app, &ctx);
    assert!(changed(&sampled, &centre) > 300);
    set(&mut app, "advancedAreaLightSamples", "16");
    reflection_materials(&mut app, [0.65, 0.17]);
    let swapped = picture(&mut app, &ctx);
    assert!(changed(&sampled, &swapped) > 500);
    light(&mut app, area).affect_specular = 0.;
    let suppressed = picture(&mut app, &ctx);
    assert!(changed(&suppressed, &swapped) > 500);
}

fn add_mesh(app: &mut Operandi, mesh: Mesh, translation: DVec3) {
    app.run(Command::NewMesh);
    let item = app.editor.scene.active_mut().unwrap();
    item.mesh = MeshSlot::from(mesh);
    item.transform.translation = translation;
}

fn shadow_scene(app: &mut Operandi) -> u64 {
    add_mesh(
        app,
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(7., 0.08, 45.)).unwrap(),
        DVec3::new(0., -0.06, -17.),
    );
    for (position, scale) in [
        (DVec3::new(0.3, 0.48, 0.), 0.9),
        (DVec3::new(-0.8, 1.6, -21.), 3.),
    ] {
        add_mesh(
            app,
            operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(scale)).unwrap(),
            position,
        );
    }
    set_up(app);
    app.display.settings.drawing.ambient_intensity = 24;
    app.camera.target = DVec3::new(0., 0., -6.);
    app.camera.distance = 13.;
    app.camera.yaw = 0.;
    app.camera.pitch = 0.48;
    app.camera.view = View::Perspective;
    set(app, "advancedLighting", "Scene");
    set(app, "advancedShadowResolution", "Low");
    let id = add_light(
        app,
        LightSettings {
            intensity: f64::from(crate::display_shading::advanced_key()),
            ..Default::default()
        },
        DVec3::ZERO,
        0.,
    );
    app.editor.scene.item_mut(id).unwrap().transform.rotation =
        operandi_core::camera_light::look_at_rotation(DVec3::ZERO, DVec3::new(0.8, -1., 0.1));
    id
}

#[test]
fn advanced_shadow_cascades_cover_near_and_far_and_yield_before_meshes() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    use crate::gpu_memory::Sample;
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let key = shadow_scene(&mut app);
    set(&mut app, "advancedShadowCascades", "x3");
    let unshadowed = picture(&mut app, &ctx);
    app.execute("view3d.showGnzShadows true");
    let cascaded = picture(&mut app, &ctx);
    capture("near-far-shadows", &cascaded);
    let mut rows = Vec::new();
    for (y, (lit, shadow)) in unshadowed.rows().zip(cascaded.rows()).enumerate() {
        if lit
            .zip(shadow)
            .filter(|(a, b)| a[0] > b[0].saturating_add(15))
            .count()
            > 3
        {
            rows.push(y);
        }
    }
    let middle = cascaded.height() as usize / 2;
    assert!(
        rows.iter().filter(|&&y| y < middle).count() > 5,
        "far shadow rows {rows:?}"
    );
    assert!(
        rows.iter().filter(|&&y| y > middle).count() > 5,
        "near shadow rows {rows:?}"
    );
    assert_eq!(app.viewport_gpu.as_ref().unwrap().shadow_bytes(), 12 << 20);

    light(&mut app, key).shadow = ShadowType::None;
    assert_eq!(picture(&mut app, &ctx), unshadowed);
    light(&mut app, key).shadow = ShadowType::RayTraced;
    assert_eq!(picture(&mut app, &ctx), cascaded);
    let budget = 1 << 30;
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 9 / 10,
        budget,
    });
    app.watch_gpu_memory();
    assert_eq!(app.viewport_gpu.as_ref().unwrap().shadow_bytes(), 0);
    assert!(app.gpu_memory.stand_ins.is_empty());
    // Replay the reading after the maps retire, with enough room for the
    // resident meshes but too little headroom for a single Low map.
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 70 / 100 - (1 << 20),
        budget,
    });
    assert_eq!(picture(&mut app, &ctx), unshadowed);
    assert!(app.gpu_memory.stand_ins.is_empty());
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget / 2,
        budget,
    });
    assert_eq!(picture(&mut app, &ctx), cascaded);
}

#[test]
fn advanced_lighting_baseline_capture() {
    if std::env::var_os("OPERANDI_LIGHTING_BASELINE").is_none() {
        return;
    }
    let state =
        crate::performance_tests::headless_gpu().expect("capture requires a graphics adapter");
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state.clone()));
    sample_scene(&mut app);
    set_up(&mut app);
    let blue = coloured_lights(&mut app);
    light(&mut app, blue).render = LightRender::On;
    set(&mut app, "advancedLighting", "Scene");
    capture("two-lights", &picture(&mut app, &ctx));
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state.clone()));
    sample_scene(&mut app);
    set_up(&mut app);
    add_light(
        &mut app,
        LightSettings {
            intensity: 8.,
            width: 1.6,
            height: 0.8,
            affect_diffuse: 0.,
            ..LightSettings::new(LightKind::Area)
        },
        DVec3::new(0., 2.3, 1.7),
        -0.7,
    );
    set(&mut app, "advancedLighting", "Scene");
    reflection_materials(&mut app, [0.17, 0.65]);
    capture("area-light", &picture(&mut app, &ctx));
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    shadow_scene(&mut app);
    app.execute("view3d.showGnzShadows true");
    capture("near-far-shadows", &picture(&mut app, &ctx));
}

#[test]
fn advanced_source_modes_have_independent_direct_and_environment_pixels() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    reflection_scene(&mut app);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.env_light(&ctx).is_none() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let blue = coloured_lights(&mut app);
    let mut draw = |source| {
        set(&mut app, "advancedLighting", source);
        picture(&mut app, &ctx)
    };
    let scene = draw("Scene");
    let env = draw("Environment");
    let scene_env = draw("{Scene + Environment}");
    let head_env = draw("{Default + Environment}");
    let head = draw("{Default Viewport}");
    assert!(changed(&scene, &scene_env) > 500, "environment adds light");
    assert!(changed(&env, &scene_env) > 500, "scene adds light");
    assert!(
        changed(&scene, &head) > 500,
        "the modeling light, not the scene's"
    );
    assert!(
        changed(&env, &head_env) > 500,
        "built-in light works without scene lights"
    );
    assert!(
        changed(&head, &head_env) > 500,
        "the environment adds to the built-in light"
    );
    light(&mut app, blue).render = LightRender::On;
    set(&mut app, "advancedLighting", "{Default Viewport}");
    assert_eq!(picture(&mut app, &ctx), head, "scene lights stay out");
    set(&mut app, "advancedLighting", "Environment");
    assert_eq!(picture(&mut app, &ctx), env);
    set(&mut app, "advancedLighting", "{Default + Environment}");
    assert_eq!(picture(&mut app, &ctx), head_env);
}

#[test]
fn advanced_point_and_spot_cast_perspective_shadows() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    set_up(&mut app);
    set(&mut app, "advancedLighting", "Scene");
    set(&mut app, "advancedShadowResolution", "Low");
    let id = add_light(
        &mut app,
        LightSettings {
            intensity: 4.,
            falloff: LightFalloff::None,
            cone_angle: 1.7,
            ..LightSettings::new(LightKind::Point)
        },
        DVec3::new(-1., 2.4, 1.2),
        -1.,
    );
    for kind in [LightKind::Point, LightKind::Spot] {
        light(&mut app, id).kind = kind;
        app.execute("view3d.showGnzShadows false");
        let lit = picture(&mut app, &ctx);
        app.execute("view3d.showGnzShadows true");
        let shadowed = picture(&mut app, &ctx);
        assert!(changed(&lit, &shadowed) > 300, "{kind:?} shadow");
        light(&mut app, id).shadow = ShadowType::None;
        assert_eq!(picture(&mut app, &ctx), lit);
        light(&mut app, id).shadow = ShadowType::RayTraced;
    }
}

#[test]
fn advanced_photometric_light_follows_its_ies_file() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    set_up(&mut app);
    set(&mut app, "advancedLighting", "Scene");
    // Shining straight down onto the floor in front of the spheres.
    let id = add_light(
        &mut app,
        LightSettings {
            intensity: 0.6,
            shadow: ShadowType::None,
            ..LightSettings::new(LightKind::Photometric)
        },
        DVec3::new(0., 0.8, 1.3),
        -std::f64::consts::FRAC_PI_2,
    );
    let floor = |x: f64| DVec3::new(x, 0.02, 1.3);
    let point = picture(&mut app, &ctx);
    light(&mut app, id).photometry_file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/photometry/operandi-downlight.ies"
    )
    .into();
    let shaped = picture(&mut app, &ctx);
    capture("photometric_point", &point);
    capture("photometric_ies", &shaped);
    // Straight down is the file's peak, so it matches the point light; 67°
    // out the file gives a little over half.
    let under = [&point, &shaped].map(|p| patch_luminance(&app, p, floor(0.)));
    let side = [&point, &shaped].map(|p| patch_luminance(&app, p, floor(1.9)));
    assert!((under[0] - under[1]).abs() <= 4., "{under:?}");
    assert!(side[1] < side[0] - 10., "{side:?}");
    assert!(side[1] > 0.4 * side[0], "{side:?}");
    // A file brightest at horizontal 270°, which Cycles puts along the
    // light's local +X (here world +X), and dimmest at 90° (local −X).
    let path = std::env::temp_dir().join(format!("operandi-ies-gpu-{}.ies", std::process::id()));
    std::fs::write(&path, SKEWED_FILE).unwrap();
    light(&mut app, id).photometry_file = path.to_str().unwrap().into();
    let skewed = picture(&mut app, &ctx);
    std::fs::remove_file(&path).unwrap();
    capture("photometric_skewed", &skewed);
    let share = |x: f64| {
        let at = DVec3::new(x, 0.02, 1.3);
        patch_luminance(&app, &skewed, at) / patch_luminance(&app, &point, at).max(1.)
    };
    let (plus, minus) = (share(1.2), share(-1.2));
    assert!(plus > minus + 0.3, "local +X {plus}, local -X {minus}");
}

/// Made up for the test: 90° out, 0.9 of the peak at horizontal 270°, 0.1
/// at 90° and 0.3 at 0° and 180°.
const SKEWED_FILE: &str = "IESNA:LM-63-2002
TILT=NONE
1 1000 1 3 5 1 2 0 0 0
1 1 100
0 90 180
0 90 180 270 360
1000 300 0
1000 100 0
1000 300 0
1000 900 0
1000 300 0
";
