//! Advanced settings through the command, layout, and offscreen drawing paths.
use crate::view::advanced_view::{
    Anisotropic, ColorSpace, CurvatureDisplay, CurvatureMode, Detail, DisplayOverride, Dither,
    Lighting, MsaaSamples, Options, ScreenReflections, ShadowCascades, ShadowResolution, SurfaceAa,
    WireframeAa,
};
use crate::view_display::Style;
use crate::*;

mod colour_space;
mod lighting;
mod progressive_dof;
mod raster_aa;
mod transparency;
mod wireframe_aa;

const OPTIONS: &[(&str, &str)] = &[
    ("advancedNormalMaps", "false"),
    ("advancedSurfaceAa", "MSAA"),
    ("advancedMultisampleCount", "4x"),
    ("advancedWireframeAa", "Off"),
    ("advancedProgressiveAa", "16"),
    ("advancedProgressiveDof", "true"),
    ("advancedBumpMaps", "false"),
    ("advancedTextures", "false"),
    ("advancedEnvironmentReflections", "true"),
    ("advancedCurvatureDisplay", "Material"),
    ("advancedCurvatureIntensity", "75"),
    ("advancedCurvatureMode", "{Screen-Space Geometric}"),
    ("advancedScreenSpaceReflections", "Blurry"),
    ("advancedDetail", "Basic"),
    ("advancedLighting", "{Scene + Environment}"),
    ("advancedShadowResolution", "Low"),
    ("advancedShadowCascades", "x3"),
    ("advancedAreaLightSamples", "8"),
    ("advancedShadowFilter", "false"),
    ("advancedDither", "Off"),
    ("advancedColorSpace", "Linear"),
    ("advancedAnisotropic", "{GPU Max}"),
    ("advancedDisplay", "{Without Wireframe and Widgets}"),
];

fn set(app: &mut Operandi, setting: &str, value: &str) {
    app.execute(&format!("operandi.view3d.{setting} {value}"));
}

#[test]
fn advanced_options_roundtrip_the_layout_and_keep_older_views() {
    let mut app = Operandi::empty();
    app.start_layouts();
    app.display.settings.active.style = Style::Advanced;
    let history = app.editor.history.undo.len();
    for (setting, value) in OPTIONS {
        set(&mut app, setting, value);
        set(&mut app, setting, "?");
        assert_eq!(&app.status, value, "{setting}");
    }
    assert_eq!(app.editor.history.undo.len(), history);
    let expected = Options {
        progressive_aa: 16,
        progressive_dof: true,
        surface_aa: SurfaceAa::Msaa,
        msaa_samples: MsaaSamples::Four,
        wireframe_aa: WireframeAa::Off,
        normal_maps: false,
        bump_maps: false,
        textures: false,
        detail: Detail::Basic,
        lighting: Some(Lighting::SceneEnvironment),
        shadow_resolution: ShadowResolution::Low,
        shadow_cascades: ShadowCascades::X3,
        area_light_samples: 8,
        shadow_filter: false,
        transparency: Default::default(),
        rough_reflections: true,
        screen_reflections: ScreenReflections::Blurry,
        dither: Dither::Off,
        color_space: ColorSpace::Linear,
        anisotropic: Anisotropic::GpuMax,
        display_override: DisplayOverride::NoWidgets,
        curvature_display: CurvatureDisplay::Material,
        curvature_mode: CurvatureMode::Geometric,
        curvature_intensity: 75,
        occlusion: Default::default(),
        // New views start on the Simple preset, which sets these.
        simple: crate::view::advanced_view::SimpleLevels {
            ambient: crate::view::advanced_view::SIMPLE_DEFAULT_LOOK.0,
            key: crate::view::advanced_view::SIMPLE_DEFAULT_LOOK.1,
            smooth: true,
        },
    };
    assert_eq!(app.display.settings.drawing.advanced, expected);
    set(&mut app, "advancedShadowResolution", "99");
    assert!(app.status.contains("Unknown Shadow Resolution"));
    assert_eq!(app.display.settings.drawing.advanced, expected);
    app.split_view();
    let other_view = app.active_view;
    set(&mut app, "advancedDetail", "Simple");
    set(&mut app, "advancedScreenSpaceReflections", "Fast");
    app.activate_view(0);
    assert_eq!(app.display.settings.drawing.advanced, expected);
    app.persist_layout_file();
    let mut reopened = Operandi::empty();
    reopened.environment = app.environment.clone();
    reopened.start_layouts();
    assert_eq!(reopened.display.settings.drawing.advanced, expected);
    assert_eq!(reopened.display.settings.active.style, Style::Advanced);
    reopened.activate_view(other_view);
    assert_eq!(
        reopened.display.settings.drawing.advanced.detail,
        Detail::Simple
    );
    assert_eq!(
        reopened
            .display
            .settings
            .drawing
            .advanced
            .screen_reflections,
        ScreenReflections::Fast
    );
    let mut old = serde_json::to_value(app.display.settings).unwrap();
    old["drawing"].as_object_mut().unwrap().remove("advanced");
    let migrated: view_display::Settings = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(migrated.drawing.advanced, Options::default());
    old["drawing"]["advanced"] = serde_json::json!({ "version": "1", "bump_maps": false });
    let migrated: view_display::Settings = serde_json::from_value(old).unwrap();
    assert!(!migrated.drawing.advanced.bump_maps);
    assert!(migrated.drawing.advanced.normal_maps);
    assert_eq!(
        migrated.drawing.advanced.screen_reflections,
        ScreenReflections::Off
    );
}

#[test]
fn advanced_presets_update_only_the_advanced_settings_of_the_view() {
    let mut app = Operandi::empty();
    app.display.settings.active.style = Style::Advanced;
    let initial = app.display.settings;
    set(&mut app, "advancedPreset", "{Simplified Modelling}");
    let simple = app.display.settings;
    assert_eq!(
        simple.drawing.advanced,
        Options {
            normal_maps: false,
            bump_maps: false,
            detail: Detail::Basic,
            progressive_aa: 16,
            lighting: Some(Lighting::DefaultViewport),
            curvature_display: CurvatureDisplay::Viewport,
            curvature_mode: CurvatureMode::Normals,
            ..Options::default()
        }
    );
    assert!(!simple.drawing.shadows);
    set(&mut app, "advancedPreset", "Quality");
    let quality = app.display.settings;
    assert_eq!(
        quality.drawing.advanced,
        Options {
            lighting: Some(Lighting::DefaultEnvironment),
            shadow_cascades: ShadowCascades::X2,
            surface_aa: SurfaceAa::Off,
            wireframe_aa: WireframeAa::Full,
            color_space: ColorSpace::Ocio,
            ..Options::default()
        }
    );
    assert_eq!(quality.drawing.ambient_intensity, 15);
    assert!(quality.drawing.shadows);
    assert_eq!(quality.active, initial.active);
    assert_eq!(quality.inactive, initial.inactive);
    assert_eq!(quality.drawing.background, initial.drawing.background);
}

#[test]
fn advanced_lighting_sources_choose_the_requested_light_and_ibl() {
    use crate::graphics::viewport_lighting::lights;
    use operandi_core::camera_light::{LightKind, LightRender, LightSettings, ShadowType};
    let mut scene = operandi_core::Scene::default();
    for (position, color, shadow, render) in [
        (
            DVec3::X,
            [1., 0., 0.],
            ShadowType::None,
            LightRender::Default,
        ),
        (
            DVec3::Y,
            [0., 1., 0.],
            ShadowType::RayTraced,
            LightRender::On,
        ),
        (
            DVec3::Z,
            [0., 0., 1.],
            ShadowType::RayTraced,
            LightRender::Off,
        ),
    ] {
        scene
            .add_light(
                LightSettings {
                    color,
                    shadow,
                    render,
                    ..LightSettings::new(LightKind::Point)
                },
                operandi_core::Transform {
                    translation: position,
                    ..Default::default()
                },
            )
            .unwrap();
    }
    let head = glam::Vec3::Z;
    let direct = lights(&scene, Some(Lighting::Scene), false, head);
    assert_eq!(direct.len(), 2);
    assert_eq!(direct[0].rows[2][..3], [3., 0., 0.]);
    assert_eq!(direct[1].rows[2][..3], [0., 3., 0.]);
    assert!(!direct[0].casts);
    assert!(direct[1].casts);
    for (mode, count, environment) in [
        (Lighting::DefaultViewport, 1, false),
        (Lighting::Scene, 2, false),
        (Lighting::Environment, 0, true),
        (Lighting::SceneEnvironment, 2, true),
        (Lighting::DefaultEnvironment, 1, true),
    ] {
        assert_eq!(lights(&scene, Some(mode), false, head).len(), count);
        assert_eq!(mode.environment(), environment);
    }
    assert_eq!(lights(&scene, None, true, head), direct);
    assert!(
        lights(
            &operandi_core::Scene::default(),
            Some(Lighting::Scene),
            false,
            head
        )
        .is_empty()
    );
    assert_eq!(
        lights(&operandi_core::Scene::default(), None, true, head).len(),
        1
    );
}

#[test]
fn advanced_shader_options_reach_independent_uniform_fields() {
    let mut look = crate::gpu::Look::of(view_display::Group {
        style: Style::Advanced,
        ..Default::default()
    });
    let defaults = look.advanced_uniform();
    // Colour code 2: a new view is OCIO (VCM-01).
    assert_eq!(
        defaults,
        [2., 1., 1., 1., 1., 1., 16., 0., 2., 0.72, 0.28, 0.]
    );
    for (index, edit) in [
        (
            0,
            (|opt: &mut Options| opt.detail = Detail::Simple) as fn(&mut Options),
        ),
        (1, |opt| opt.textures = false),
        (2, |opt| opt.normal_maps = false),
        (3, |opt| opt.bump_maps = false),
        (4, |opt| opt.dither = Dither::Off),
        (5, |opt| opt.shadow_filter = false),
    ] {
        look.advanced = Options::default();
        edit(&mut look.advanced);
        let mut expected = defaults;
        expected[index] = 0.;
        assert_eq!(look.advanced_uniform(), expected);
    }
    assert!(!Detail::Simple.shadows());
    assert!(Detail::Basic.shadows());
    assert!(Detail::Full.shadows());
    assert_eq!(Anisotropic::Off.clamp(), 1);
    assert_eq!(Anisotropic::GpuMax.clamp(), 16);
    for (size, mib) in [
        (ShadowResolution::Low, 4),
        (ShadowResolution::Mid, 16),
        (ShadowResolution::High, 64),
    ] {
        assert_eq!(
            crate::gpu_memory::shadow_map_bytes(size.pixels()),
            mib << 20
        );
    }
}

// Purely generated floor and material samples, shared by the capture and
// GPU frame checks. No file from a user's scene is used.
fn sample_scene(app: &mut Operandi) {
    use operandi_core::{Material, preset::matcap::sphere};
    let mut add = |mesh, translation| {
        app.run(Command::NewMesh);
        let item = app.editor.scene.active_mut().unwrap();
        item.mesh = operandi_core::MeshSlot::from(mesh);
        item.transform.translation = translation;
    };
    add(
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(4.3, 0.08, 3.2)).unwrap(),
        DVec3::new(0., -0.06, 0.),
    );
    add(
        sphere(48, 24, "Copper").unwrap(),
        DVec3::new(-0.72, 0.52, 0.0),
    );
    add(sphere(48, 24, "Blue").unwrap(), DVec3::new(0.64, 0.52, 0.1));
    for (tag, color, specular) in [
        ("Copper", [0.62, 0.19, 0.08], 0.77),
        ("Blue", [0.04, 0.30, 0.62], 0.55),
    ] {
        app.editor.scene.materials.insert(
            tag.into(),
            Material {
                color,
                specular,
                diffuse: 1.,
                ..Default::default()
            },
        );
    }
    app.editor.scene.select_item(None);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    app.display.settings.drawing.grid = false;
    app.display.settings.inactive.overlay = view_display::Overlay::Uniform;
    app.camera.view = View::Perspective;
    app.frame(false);
}

fn picture(app: &mut Operandi, ctx: &Context) -> image::RgbaImage {
    for _ in 0..3 {
        let _ = crate::tests::draw(app, ctx, vec2(1260., 820.), vec![]);
    }
    let ([w, h], pixels) = app
        .viewport_gpu
        .as_ref()
        .unwrap()
        .read_view(app.active_view)
        .unwrap();
    image::RgbaImage::from_raw(w, h, pixels).unwrap()
}

#[test]
fn advanced_offscreen_presets_change_the_picture() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Advanced capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);

    // The previous defaults for this untextured scene.
    set(&mut app, "advancedShadowResolution", "Mid");
    set(&mut app, "advancedDither", "Off");
    let before = picture(&mut app, &ctx);
    set(&mut app, "advancedPreset", "Quality");
    let quality = picture(&mut app, &ctx);
    assert_eq!(app.viewport_gpu.as_ref().unwrap().shadow_bytes(), 128 << 20);
    set(&mut app, "advancedPreset", "{Simplified Modelling}");
    let simplified = picture(&mut app, &ctx);
    assert_ne!(before, quality);
    assert_ne!(quality, simplified);
    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [
            ("before", before),
            ("quality", quality),
            ("simplified", simplified),
        ] {
            pixels
                .save(std::path::Path::new(&folder).join(format!("avp-{label}.png")))
                .unwrap();
        }
    }

    set(&mut app, "advancedPreset", "Quality");
    let filtered = picture(&mut app, &ctx);
    set(&mut app, "advancedShadowFilter", "false");
    assert_ne!(picture(&mut app, &ctx), filtered);
    // The sample hides the grid. Hide the ground axes too so the comparison
    // below only toggles widgets painted outside the GPU picture.
    app.display.settings.drawing.grid_axes = false;
    let fill_with_wire = picture(&mut app, &ctx);
    set(&mut app, "advancedDisplay", "{Without Wireframe}");
    let with_widgets = picture(&mut app, &ctx);
    assert_ne!(with_widgets, fill_with_wire);
    assert!(!app.advanced_widgets_hidden());
    set(
        &mut app,
        "advancedDisplay",
        "{Without Wireframe and Widgets}",
    );
    assert!(app.advanced_widgets_hidden());
    assert_eq!(picture(&mut app, &ctx), with_widgets);
    set(&mut app, "advancedDetail", "Simple");
    let flat = picture(&mut app, &ctx);
    app.execute("view3d.showGnzShadows false");
    assert_eq!(picture(&mut app, &ctx), flat);
    set(&mut app, "advancedDetail", "Full");
    let ordered = picture(&mut app, &ctx);
    set(&mut app, "advancedDither", "Off");
    assert_ne!(picture(&mut app, &ctx), ordered);
}

fn add_test_maps(app: &mut Operandi) {
    use operandi_core::shader_tree::{NewLayer, NodeKind, TextureEffect, TextureSource};
    let folder = app.environment.paths().data_root().to_owned();
    let path = folder.join("avp-test-map.png");
    let pixels = image::RgbImage::from_fn(64, 64, |x, y| {
        let ramp = ((x + y) % 16) as u8;
        image::Rgb([32 + ramp * 12, 128, 240])
    });
    pixels.save(&path).unwrap();
    let scene = &mut app.editor.scene;
    scene.images.push(operandi_core::backdrop::SceneImage {
        id: 100,
        name: "Generated relief map".into(),
        path: path.to_string_lossy().into_owned(),
        width: 64,
        height: 64,
        colorspace: Default::default(),
        sequence: None,
    });
    let tree = &mut scene.shader_tree;
    let base = tree.material_for_tag("Default").unwrap();
    let mut node = tree.get(base).unwrap().clone();
    if let NodeKind::Material(m) = &mut node.kind {
        m.bump_amplitude = 0.09;
    }
    tree.replace(node).unwrap();
    for effect in [
        TextureEffect::DiffuseColor,
        TextureEffect::Normal,
        TextureEffect::Bump,
    ] {
        let id = tree.add(NewLayer::Constant, Some(base)).unwrap();
        let mut node = tree.get(id).unwrap().clone();
        if let NodeKind::Texture(t) = &mut node.kind {
            t.effect = effect;
            t.source = TextureSource::ImageMap {
                image: Some(100),
                settings: Default::default(),
            };
        }
        tree.replace(node).unwrap();
    }
}

#[test]
fn advanced_texture_and_relief_switches_change_pixels_without_repacking_geometry() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Advanced texture render skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    add_test_maps(&mut app);
    app.execute("view3d.showGnzShadows false");
    set(&mut app, "advancedDisplay", "{Without Wireframe}");
    let mapped = picture(&mut app, &ctx);
    let built = app.resident_cache.builds();
    set(&mut app, "advancedNormalMaps", "false");
    let without_normals = picture(&mut app, &ctx);
    assert_ne!(without_normals, mapped);
    set(&mut app, "advancedNormalMaps", "true");
    set(&mut app, "advancedBumpMaps", "false");
    let without_bump = picture(&mut app, &ctx);
    assert_ne!(without_bump, mapped);
    assert_ne!(without_bump, without_normals);
    set(&mut app, "advancedAnisotropic", "{GPU Max}");
    let _ = picture(&mut app, &ctx);
    assert!(app.viewport_gpu.as_ref().unwrap().anisotropic_enabled());
    set(&mut app, "advancedTextures", "false");
    assert_ne!(picture(&mut app, &ctx), without_bump);
    assert!(!app.viewport_gpu.as_ref().unwrap().anisotropic_enabled());
    assert_eq!(app.resident_cache.builds(), built);
}

// Three generated patches viewed head-on. A positive coefficient makes a
// ridge toward the camera, a negative coefficient makes a valley.
fn curvature_patch(bend: f64) -> operandi_core::Mesh {
    const CELLS: u32 = 12;
    let mut mesh = operandi_core::Mesh::default();
    for row in 0..=CELLS {
        for col in 0..=CELLS {
            let x = f64::from(col) / f64::from(CELLS) - 0.5;
            let y = f64::from(row) / f64::from(CELLS) - 0.5;
            mesh.vertices
                .push(DVec3::new(x, y, -bend * (x * x + y * y)));
        }
    }
    for row in 0..CELLS {
        for col in 0..CELLS {
            let first = row * (CELLS + 1) + col;
            mesh.faces.push(operandi_core::mesh::Face {
                vertices: vec![first, first + 1, first + CELLS + 2, first + CELLS + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

fn curvature_scene(app: &mut Operandi) -> [DVec3; 3] {
    let centers = [-1.2, 0., 1.2].map(|x| DVec3::new(x, 0., 0.));
    for (center, bend) in centers.into_iter().zip([1., 0., -1.]) {
        app.run(Command::NewMesh);
        let item = app.editor.scene.active_mut().unwrap();
        item.mesh = curvature_patch(bend).into();
        item.transform.translation = center;
    }
    app.editor.scene.select_item(None);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    app.display.settings.drawing.grid = false;
    app.display.settings.drawing.grid_axes = false;
    app.camera.view = View::Front;
    app.frame(false);
    set(app, "advancedDetail", "Simple");
    set(app, "advancedDither", "Off");
    set(app, "advancedDisplay", "{Without Wireframe and Widgets}");
    centers
}

fn patch_luminance(app: &Operandi, pixels: &image::RgbaImage, center: DVec3) -> f64 {
    let bounds = Rect::from_min_size(
        Pos2::ZERO,
        vec2(pixels.width() as f32, pixels.height() as f32),
    );
    let (p, _) = app.camera.project(center, bounds).unwrap();
    let (x, y) = (p.x as u32, p.y as u32);
    let mut sum = 0;
    for row in y - 5..=y + 5 {
        for col in x - 5..=x + 5 {
            sum += u32::from(pixels.get_pixel(col, row).0[0]);
        }
    }
    f64::from(sum) / 121.
}

#[test]
fn advanced_curvature_fast_brightens_ridges_and_darkens_valleys() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Curvature capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let centers = curvature_scene(&mut app);
    let before = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureDisplay", "Viewport");
    set(&mut app, "advancedCurvatureMode", "Fast");
    set(&mut app, "advancedCurvatureIntensity", "100");
    let after = picture(&mut app, &ctx);
    let changes =
        centers.map(|p| patch_luminance(&app, &after, p) - patch_luminance(&app, &before, p));
    assert!(
        changes[0] > 1.,
        "Convex, flat, concave differences: {changes:?}"
    );
    assert_eq!(changes[1], 0., "{changes:?}");
    assert!(changes[2] < -1., "{changes:?}");
    app.display.settings.active.style = Style::Solid;
    app.display.settings.inactive.style = Style::Solid;
    let solid_curvature = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureIntensity", "0");
    assert_eq!(picture(&mut app, &ctx), solid_curvature);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    assert_eq!(picture(&mut app, &ctx), before);
    set(&mut app, "advancedCurvatureIntensity", "100");
    set(&mut app, "advancedCurvatureDisplay", "Off");
    assert_eq!(picture(&mut app, &ctx), before);

    let first = app.editor.scene.items[0].id;
    add_curvature_layer(&mut app, first);
    let material_before = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureDisplay", "Material");
    let material_after = picture(&mut app, &ctx);
    let changes = centers.map(|p| {
        patch_luminance(&app, &material_after, p) - patch_luminance(&app, &material_before, p)
    });
    assert!(changes[0] > 1., "Curvature material changes: {changes:?}");
    assert_eq!(&changes[1..], &[0., 0.]);

    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [("before", before), ("fast", after)] {
            pixels
                .save(std::path::Path::new(&folder).join(format!("curvature-{label}.png")))
                .unwrap();
        }
    }
}

fn add_curvature_layer(app: &mut Operandi, item: u64) {
    use operandi_core::process_occlusion::OcclusionType;
    use operandi_core::shader_tree::{ItemMask, NewLayer, NodeKind, TextureSource};
    let tree = &mut app.editor.scene.shader_tree;
    let group = tree.add(NewLayer::Group, None).unwrap();
    let mut node = tree.get(group).unwrap().clone();
    let NodeKind::Group(mask) = &mut node.kind else {
        unreachable!()
    };
    mask.item = ItemMask::Item(item);
    tree.replace(node).unwrap();
    let texture = tree.add(NewLayer::Occlusion, Some(group)).unwrap();
    let mut node = tree.get(texture).unwrap().clone();
    let NodeKind::Texture(texture) = &mut node.kind else {
        unreachable!()
    };
    let TextureSource::Occlusion(occlusion) = &mut texture.source else {
        unreachable!()
    };
    occlusion.kind = OcclusionType::Curvature;
    tree.replace(node).unwrap();
}

#[test]
fn advanced_curvature_screen_modes_use_distinct_surface_information() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Curvature capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let centers = curvature_scene(&mut app);
    let before = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureDisplay", "Viewport");
    set(&mut app, "advancedCurvatureIntensity", "100");
    set(
        &mut app,
        "advancedCurvatureMode",
        "{Screen-Space Geometric}",
    );
    let geometric = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureMode", "{Screen-Space Normals}");
    let normals = picture(&mut app, &ctx);

    for pixels in [&geometric, &normals] {
        let changes =
            centers.map(|p| patch_luminance(&app, pixels, p) - patch_luminance(&app, &before, p));
        assert!(
            changes[0] > 1.,
            "Convex, flat, concave differences: {changes:?}"
        );
        assert_eq!(changes[1], 0., "{changes:?}");
        assert!(changes[2] < -1., "{changes:?}");
    }
    assert_ne!(geometric, normals);
    verify_curvature_memory_fallback(&mut app, &ctx, &before, &normals);

    // Both effects share one allocation and preserve opaque alpha.
    let bytes = app.viewport_gpu.as_ref().unwrap().screen_effect_bytes();
    set(&mut app, "advancedAmbientOcclusion", "Hybrid");
    let combined = picture(&mut app, &ctx);
    assert_eq!(
        app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(),
        bytes
    );
    assert!(
        combined
            .pixels()
            .zip(normals.pixels())
            .all(|(a, b)| a[3] == b[3])
    );
    set(&mut app, "advancedAmbientOcclusion", "Off");
    set(&mut app, "advancedCurvatureDisplay", "Off");
    assert_eq!(picture(&mut app, &ctx), before);
    assert_eq!(app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(), 0);

    let first = app.editor.scene.items[0].id;
    add_curvature_layer(&mut app, first);
    let material_before = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureDisplay", "Material");
    let material_after = picture(&mut app, &ctx);
    let changes = centers.map(|p| {
        patch_luminance(&app, &material_after, p) - patch_luminance(&app, &material_before, p)
    });
    assert!(changes[0] > 1., "Curvature material changes: {changes:?}");
    assert_eq!(&changes[1..], &[0., 0.]);

    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [("geometric", geometric), ("normals", normals)] {
            pixels
                .save(std::path::Path::new(&folder).join(format!("curvature-{label}.png")))
                .unwrap();
        }
    }
}

fn verify_curvature_memory_fallback(
    app: &mut Operandi,
    ctx: &Context,
    before: &image::RgbaImage,
    normals: &image::RgbaImage,
) {
    use crate::gpu_memory::Sample;
    let bytes = app.viewport_gpu.as_ref().unwrap().screen_effect_bytes();
    let samples = u64::from(app.viewport_gpu.as_ref().unwrap().sample_count());
    assert_eq!(
        bytes,
        u64::from(normals.width()) * u64::from(normals.height()) * (4 * samples + 2) + 48
    );
    let budget = bytes * 10;
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 9 / 10,
        budget,
    });
    app.watch_gpu_memory();
    assert_eq!(app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(), 0);
    assert!(app.gpu_memory.stand_ins.is_empty());

    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 3 / 4,
        budget,
    });
    assert!(
        &picture(app, ctx) == before,
        "pressure must give the Off picture"
    );
    assert_eq!(app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(), 0);
    assert!(app.gpu_memory.stand_ins.is_empty());

    app.gpu_memory.set_test_card_reading(Sample {
        used: bytes,
        budget,
    });
    assert!(
        &picture(app, ctx) == normals,
        "curvature must recover when the card has room"
    );
}

fn reflection_materials(app: &mut Operandi, roughness: [f64; 2]) {
    use operandi_core::{Material, shader_tree::NodeKind};
    let tree = &mut app.editor.scene.shader_tree;
    for (tag, roughness) in ["Copper", "Blue"].into_iter().zip(roughness) {
        let material = Material {
            color: [0.8; 3],
            ..Default::default()
        };
        let id = tree.ensure_material(tag, &material).unwrap();
        let mut node = tree.get(id).unwrap().clone();
        let NodeKind::Material(channels) = &mut node.kind else {
            panic!("expected a material node");
        };
        channels.roughness = roughness;
        channels.metallic = 1.;
        tree.replace(node).unwrap();
    }
}

fn reflection_scene(app: &mut Operandi) {
    sample_scene(app);
    reflection_materials(app, [0.07, 0.9]);
    let path = app
        .environment
        .paths()
        .data_root()
        .join("reflection-studio.png");
    image::RgbImage::from_fn(256, 128, |x, y| {
        // Bright vertical cards and a dark floor give the spheres edges to reflect.
        let card = y < 90 && (x % 64 < 12 || (x + 18) % 91 < 7);
        image::Rgb(if card { [250, 222, 178] } else { [22, 35, 51] })
    })
    .save(&path)
    .unwrap();
    app.run(Command::SetEnvironmentImage {
        path: path.to_string_lossy().into_owned(),
        width: 256,
        height: 128,
        item: None,
    });
    app.editor.scene.select_item(None);
    app.display.settings.drawing.grid_axes = false;
    app.execute("view3d.showGnzShadows false");
    set(app, "advancedLighting", "Environment");
    set(app, "advancedDetail", "Basic");
    set(app, "advancedDither", "Off");
    set(app, "advancedDisplay", "{Without Wireframe and Widgets}");
}

#[test]
fn advanced_rough_reflection_pixels_and_memory_fallback() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Reflection capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    reflection_scene(&mut app);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.env_light(&ctx).is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "generated environment did not load"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let before = picture(&mut app, &ctx);
    assert_eq!(app.viewport_gpu.as_ref().unwrap().reflection_bytes(), 0);
    set(&mut app, "advancedEnvironmentReflections", "true");
    let after = picture(&mut app, &ctx);
    let changed = before
        .pixels()
        .zip(after.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 100, "only {changed} pixels changed");
    assert_eq!(
        app.viewport_gpu.as_ref().unwrap().reflection_bytes(),
        crate::environment_gpu::reflection_bytes()
    );

    reflection_materials(&mut app, [0.9, 0.07]);
    assert_ne!(picture(&mut app, &ctx), after);
    reflection_materials(&mut app, [0.07, 0.9]);

    let meshes = app.viewport_gpu.as_ref().unwrap().held_bytes();
    assert!(meshes > 0);
    app.gpu_memory.test_reflection_pressure();
    let fallback = picture(&mut app, &ctx);
    assert_eq!(fallback, before);
    let gpu = app.viewport_gpu.as_ref().unwrap();
    assert_eq!(gpu.reflection_bytes(), 0);
    assert_eq!(gpu.held_bytes(), meshes);

    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [("before", before), ("after", after)] {
            pixels
                .save(std::path::Path::new(&folder).join(format!("reflections-{label}.png")))
                .unwrap();
        }
    }
}

#[test]
fn advanced_ssao_commands_are_per_view_and_persist() {
    use crate::view::advanced_view::{AmbientOcclusion, Occlusion};
    let mut app = Operandi::empty();
    app.start_layouts();
    app.display.settings.active.style = Style::Advanced;
    assert_eq!(
        app.display.settings.drawing.advanced.occlusion.mode,
        AmbientOcclusion::Off
    );
    for (command, value) in [
        ("advancedAmbientOcclusion", "Hybrid"),
        ("advancedAoRadius", "0.75"),
        ("advancedAoIntensity", "80"),
        ("advancedAoBlurRadius", "5"),
    ] {
        set(&mut app, command, value);
        set(&mut app, command, "?");
        assert_eq!(app.status, value);
    }
    let expected = Occlusion {
        mode: AmbientOcclusion::Hybrid,
        radius_mm: 750,
        intensity_percent: 80,
        blur_px: 5,
    };
    assert_eq!(app.display.settings.drawing.advanced.occlusion, expected);
    app.split_view();
    let other = app.active_view;
    set(&mut app, "advancedAmbientOcclusion", "Off");
    app.activate_view(0);
    app.persist_layout_file();
    let mut reopened = Operandi::empty();
    reopened.environment = app.environment.clone();
    reopened.start_layouts();
    assert_eq!(
        reopened.display.settings.drawing.advanced.occlusion,
        expected
    );
    reopened.activate_view(other);
    assert_eq!(
        reopened.display.settings.drawing.advanced.occlusion.mode,
        AmbientOcclusion::Off
    );
}

fn ssao_contact_scene(app: &mut Operandi) {
    sample_scene(app);
    // The generated floor's top lies at -0.02 m. Put the two half-metre
    // spheres on it, and add a block to exercise a long, straight contact.
    for sphere in app.editor.scene.items.iter_mut().skip(1) {
        sphere.transform.translation.y = 0.48;
    }
    app.run(Command::NewMesh);
    let block = app.editor.scene.active_mut().unwrap();
    block.mesh = operandi_core::MeshSlot::from(
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(1.5, 0.7, 0.45)).unwrap(),
    );
    block.transform.translation = DVec3::new(-0.3, 0.33, -0.85);
    app.editor.scene.select_item(None);
    app.frame(false);
    app.camera.target.y = 0.35;
    app.camera.distance *= 0.86;
}

#[test]
fn advanced_ssao_contacts_and_memory_fallback() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("SSAO capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    ssao_contact_scene(&mut app);
    app.display.settings.drawing.grid_axes = false;
    app.display.settings.drawing.shadows = false;
    set(
        &mut app,
        "advancedDisplay",
        "{Without Wireframe and Widgets}",
    );
    let off = picture(&mut app, &ctx);
    assert_eq!(app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(), 0);
    set(&mut app, "advancedAmbientOcclusion", "Hybrid");
    let on = picture(&mut app, &ctx);
    let bytes = app.viewport_gpu.as_ref().unwrap().screen_effect_bytes();
    let samples = u64::from(app.viewport_gpu.as_ref().unwrap().sample_count());
    assert_eq!(
        bytes,
        u64::from(on.width()) * u64::from(on.height()) * (4 * samples + 2) + 48
    );
    let mut darkened = 0;
    for (before, after) in off.pixels().zip(on.pixels()) {
        assert_eq!(before[3], after[3]);
        assert!(after.0[..3].iter().zip(&before.0[..3]).all(|(a, b)| a <= b));
        if before[0].saturating_sub(after[0]) >= 8 {
            darkened += 1;
        }
    }
    assert!(darkened > 200, "contact shade changed {darkened} pixels");
    if let Some(folder) = std::env::var_os("OPERANDI_SSAO_CAPTURE_DIR") {
        let folder = std::path::Path::new(&folder);
        off.save(folder.join("ssao-off.png")).unwrap();
        on.save(folder.join("ssao-hybrid.png")).unwrap();
    }
    set(&mut app, "advancedAoBlurRadius", "0");
    let unblurred = picture(&mut app, &ctx);
    assert!(unblurred != on, "blur radius must affect the picture");
    set(&mut app, "advancedAoRadius", "0.1");
    assert!(
        picture(&mut app, &ctx) != unblurred,
        "radius must affect the picture"
    );

    // Cross the mesh evacuation threshold with AO resident. Once the
    // scratch textures retire, the next sample only blocks optional AO.
    use crate::gpu_memory::Sample;
    let budget = bytes * 10;
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 9 / 10,
        budget,
    });
    app.watch_gpu_memory();
    assert_eq!(app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(), 0);
    assert!(app.gpu_memory.stand_ins.is_empty());

    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 3 / 4,
        budget,
    });
    assert!(
        picture(&mut app, &ctx) == off,
        "pressure must give the Off picture"
    );
    assert_eq!(app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(), 0);
    assert!(app.gpu_memory.stand_ins.is_empty());

    app.gpu_memory.set_test_card_reading(Sample {
        used: bytes,
        budget,
    });
    set(&mut app, "advancedAoBlurRadius", "3");
    set(&mut app, "advancedAoRadius", "0.35");
    assert!(
        picture(&mut app, &ctx) == on,
        "Hybrid must recover when the card has room"
    );
    app.camera.view = View::Orthographic;
    let orthographic = picture(&mut app, &ctx);
    set(&mut app, "advancedAmbientOcclusion", "Off");
    assert!(
        picture(&mut app, &ctx) != orthographic,
        "Hybrid must also work in orthographic views"
    );
    app.camera.view = View::Perspective;
    set(&mut app, "advancedAmbientOcclusion", "Hybrid");
    set(&mut app, "advancedAoIntensity", "0");
    assert!(
        picture(&mut app, &ctx) == off,
        "zero intensity must give the Off picture"
    );
    assert_eq!(app.viewport_gpu.as_ref().unwrap().screen_effect_bytes(), 0);
}

fn mirror_floor(app: &mut Operandi, roughness: f64) {
    use operandi_core::shader_tree::NodeKind;
    let tree = &mut app.editor.scene.shader_tree;
    let id = tree.material_for_tag("Default").unwrap();
    let mut node = tree.get(id).unwrap().clone();
    let NodeKind::Material(material) = &mut node.kind else {
        panic!("expected a material node");
    };
    material.roughness = roughness;
    material.metallic = 1.;
    material.smoothing = 0.;
    tree.replace(node).unwrap();
}

#[test]
fn advanced_screen_reflections_hit_blur_and_yield_to_meshes() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!(
            "Screen-space reflection capture skipped because no graphics adapter is available"
        );
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    reflection_scene(&mut app);
    // Use diffuse objects over the mirror so the reflected colors are distinct.
    for (tag, color) in [("Copper", [0.8, 0.1, 0.03]), ("Blue", [0.03, 0.3, 0.8])] {
        let tree = &mut app.editor.scene.shader_tree;
        let id = tree.material_for_tag(tag).unwrap();
        let mut node = tree.get(id).unwrap().clone();
        let operandi_core::shader_tree::NodeKind::Material(material) = &mut node.kind else {
            panic!("expected a material node");
        };
        material.metallic = 0.;
        material.diffuse_color = color;
        tree.replace(node).unwrap();
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.env_light(&ctx).is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "generated environment did not load"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    const SETTING: &str = "advancedScreenSpaceReflections";
    mirror_floor(&mut app, 0.);
    let off = picture(&mut app, &ctx);
    assert_eq!(
        app.viewport_gpu.as_ref().unwrap().screen_reflection_bytes(),
        0
    );
    set(&mut app, SETTING, "Fast");
    let sharp = picture(&mut app, &ctx);
    let changed = off
        .pixels()
        .zip(sharp.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 100,
        "only {changed} pixels changed with reflections enabled"
    );
    let bytes = (1 + u64::from(sharp.width()) * u64::from(sharp.height())) * 8;
    assert_eq!(
        app.viewport_gpu.as_ref().unwrap().screen_reflection_bytes(),
        bytes
    );
    set(&mut app, SETTING, "Off");
    assert_eq!(picture(&mut app, &ctx), off);

    // Compare both image pairs at fixed material values. Diffuse balls can
    // reflect too, so compare the added blur on the floor across the two pairs.
    set(&mut app, SETTING, "Blurry");
    let smooth_blur = picture(&mut app, &ctx);
    mirror_floor(&mut app, 0.75);
    set(&mut app, SETTING, "Off");
    let rough_off = picture(&mut app, &ctx);
    set(&mut app, SETTING, "Blurry");
    let rough_blur = picture(&mut app, &ctx);
    set(&mut app, SETTING, "Fast");
    let rough_fast = picture(&mut app, &ctx);
    let blur_changes = |a: &image::RgbaImage, b: &image::RgbaImage| {
        a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count()
    };
    let smooth_changes = blur_changes(&smooth_blur, &sharp);
    let rough_changes = blur_changes(&rough_blur, &rough_fast);
    assert!(
        rough_changes > smooth_changes + 100,
        "Blurry changed {rough_changes} pixels with a rough floor and {smooth_changes} with a smooth floor"
    );

    mirror_floor(&mut app, 0.);
    let budget = bytes * 10;
    app.gpu_memory
        .set_test_card_reading(crate::gpu_memory::Sample {
            used: budget * 9 / 10,
            budget,
        });
    app.watch_gpu_memory();
    assert_eq!(
        app.viewport_gpu.as_ref().unwrap().screen_reflection_bytes(),
        0
    );
    assert!(app.gpu_memory.stand_ins.is_empty());
    app.gpu_memory
        .set_test_card_reading(crate::gpu_memory::Sample {
            used: budget * 3 / 4,
            budget,
        });
    assert_eq!(picture(&mut app, &ctx), off);
    app.gpu_memory
        .set_test_card_reading(crate::gpu_memory::Sample {
            used: bytes,
            budget,
        });
    assert_eq!(picture(&mut app, &ctx), sharp);

    app.camera.view = View::Orthographic;
    set(&mut app, SETTING, "Off");
    let ortho_off = picture(&mut app, &ctx);
    set(&mut app, SETTING, "Fast");
    assert_ne!(picture(&mut app, &ctx), ortho_off);
    app.camera.view = View::Perspective;

    // A lone convex floor slab has nothing to reflect except the environment.
    for item in app
        .editor
        .scene
        .items
        .iter_mut()
        .filter(|item| !item.mesh.faces.is_empty())
        .skip(1)
    {
        item.visible = false;
    }
    assert!(app.env_light(&ctx).is_some());
    let misses = picture(&mut app, &ctx);
    set(&mut app, SETTING, "Off");
    let just_environment = picture(&mut app, &ctx);
    assert_eq!(misses, just_environment);
    assert!(just_environment.pixels().any(|p| p[0] > 0 && p[3] > 0));

    if let Some(folder) = std::env::var_os("OPERANDI_SSR_CAPTURE_DIR") {
        for (name, image) in [
            ("off", rough_off),
            ("fast", rough_fast),
            ("blurry", rough_blur),
        ] {
            image
                .save(std::path::Path::new(&folder).join(format!("screen-reflections-{name}.png")))
                .unwrap();
        }
    }
}

#[test]
fn advanced_topology_presets_apply_the_verified_active_mesh_override() {
    let mut app = Operandi::empty();
    app.display.settings.active.style = Style::Advanced;
    for preset in ["Topology (AVP)", "Topology Intersection (AVP)"] {
        let before = app.display.settings;
        set(&mut app, "advancedPreset", &format!("{{{preset}}}"));
        let after = app.display.settings;
        assert_eq!(after.active.style, Style::Advanced);
        assert_eq!(
            after.active.transparency.mode,
            view_display::TransparencyMode::Ghost
        );
        assert!(after.active.transparency.overlay);
        assert!(!after.active.transparency.flat);
        assert_eq!(after.inactive, before.inactive);
        assert_eq!(after.drawing.advanced, before.drawing.advanced);
    }
}

fn progressive_frame(app: &mut Operandi, ctx: &Context, size: Vec2) -> u8 {
    let _ = crate::tests::draw(app, ctx, size, vec![]);
    app.viewport_gpu
        .as_ref()
        .unwrap()
        .progressive_samples(app.active_view)
}

fn progressive_picture(app: &Operandi) -> image::RgbaImage {
    let ([width, height], pixels) = app
        .viewport_gpu
        .as_ref()
        .unwrap()
        .read_view(app.active_view)
        .unwrap();
    image::RgbaImage::from_raw(width, height, pixels).unwrap()
}

#[test]
fn advanced_progressive_aa_refines_and_invalidates_the_gpu_picture() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Progressive AA capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    app.display.settings.drawing.shadows = false;
    set(
        &mut app,
        "advancedDisplay",
        "{Without Wireframe and Widgets}",
    );
    set(&mut app, "advancedDither", "Off");
    let size = vec2(1000., 680.);
    for _ in 0..3 {
        assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    }
    let before = progressive_picture(&app);

    set(&mut app, "advancedProgressiveAa", "16");
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    for _ in 0..20 {
        progressive_frame(&mut app, &ctx, size);
    }
    assert_eq!(progressive_frame(&mut app, &ctx, size), 16);
    let after = progressive_picture(&app);
    assert_ne!(before, after);
    let partial =
        |picture: &image::RgbaImage| picture.pixels().filter(|p| p[3] > 0 && p[3] < 255).count();
    assert!(
        partial(&after) > partial(&before),
        "more pixels should have fractional silhouette coverage"
    );
    let reused = app.viewport_gpu.as_ref().unwrap().reused_draws();
    assert_eq!(progressive_frame(&mut app, &ctx, size), 16);
    assert!(app.viewport_gpu.as_ref().unwrap().reused_draws() > reused);
    assert_eq!(progressive_picture(&app), after);
    let bytes = app.viewport_gpu.as_ref().unwrap().progressive_aa_bytes();
    assert_eq!(
        bytes,
        u64::from(after.width()) * u64::from(after.height()) * 8
    );
    if let Some(folder) = std::env::var_os("OPERANDI_PROGRESSIVE_AA_CAPTURE_DIR") {
        let folder = std::path::Path::new(&folder);
        before.save(folder.join("progressive-aa-off.png")).unwrap();
        after.save(folder.join("progressive-aa-16.png")).unwrap();
    }

    app.camera.orbit_by(20., 11.);
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    let moved = progressive_picture(&app);
    set(&mut app, "advancedProgressiveAa", "1");
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    assert_eq!(
        progressive_picture(&app),
        moved,
        "camera change must discard the previous picture"
    );
    set(&mut app, "advancedProgressiveAa", "4");
    for _ in 0..7 {
        progressive_frame(&mut app, &ctx, size);
    }
    assert_eq!(progressive_frame(&mut app, &ctx, size), 4);

    let item = app.editor.scene.items.iter_mut().next().unwrap();
    item.transform.translation.x += 0.2;
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    assert_eq!(progressive_frame(&mut app, &ctx, size), 1);
    app.navigation = Some(input::Navigation {
        kind: input::GestureKind::Navigate(input::NavigationKind::Orbit),
        start: Pos2::ZERO,
        last: Pos2::ZERO,
        modifiers: egui::Modifiers::ALT,
        button: egui::PointerButton::Primary,
    });
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    app.navigation = None;
    let resized = size + vec2(20., 20.);
    assert_eq!(progressive_frame(&mut app, &ctx, resized), 0);
    for _ in 0..7 {
        progressive_frame(&mut app, &ctx, resized);
    }
    assert_eq!(progressive_frame(&mut app, &ctx, resized), 4);

    let budget = bytes * 12;
    app.gpu_memory
        .set_test_card_reading(crate::gpu_memory::Sample {
            used: budget * 9 / 10,
            budget,
        });
    app.watch_gpu_memory();
    assert_eq!(app.viewport_gpu.as_ref().unwrap().progressive_aa_bytes(), 0);
    assert!(app.gpu_memory.stand_ins.is_empty());
}

/// A floor seen obliquely crosses both triangles of the hovered quad. Check
/// each interior pixel so a missing tint or an opaque triangle cannot average out.
#[test]
fn advanced_polygon_hover_preserves_the_floor_material() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("polygon hover skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    app.run(Command::NewMesh);
    let mut floor = operandi_core::Mesh::default();
    // A second, raised quad in the same mesh hides a small part of the floor.
    for (size, y) in [(20., 0.), (0.2, 0.1)] {
        let first = floor.vertices.len() as u32;
        for (x, z) in [(-size, -size), (-size, size), (size, size), (size, -size)] {
            floor.vertices.push(DVec3::new(x, y, z));
        }
        floor.faces.push(Face {
            vertices: (first..first + 4).collect(),
            material: "Default".into(),
            uv: Some(vec![
                glam::DVec2::ZERO,
                glam::DVec2::Y * 8.,
                glam::DVec2::splat(8.),
                glam::DVec2::X * 8.,
            ]),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    app.editor.scene.active_mut().unwrap().mesh = floor.into();
    add_test_maps(&mut app);
    app.run(Command::Mode(Mode::Polygon));
    app.display.settings.drawing.advanced.detail = Detail::Full;
    app.display.settings.drawing.grid = false;
    app.display.settings.drawing.grid_axes = false;
    app.camera.view = View::Perspective;
    app.camera.target = DVec3::ZERO;
    app.camera.distance = 6.;
    app.camera.pitch = 0.9;
    app.camera.yaw = 0.3;

    for style in [Style::Advanced, Style::Shaded] {
        app.display.settings.active.style = style;
        let _ = crate::tests::draw(
            &mut app,
            &ctx,
            vec2(1260., 820.),
            vec![egui::Event::PointerGone],
        );
        check_floor_hover(&mut app, &ctx);
    }
}

fn check_floor_hover(app: &mut Operandi, ctx: &Context) {
    let plain = picture(app, ctx);
    let rect = app.viewport_rect;
    let at = app.camera.project(-DVec3::X, rect).unwrap().0;
    assert!(matches!(
        app.rollover_at(at, rect),
        Some((_, Component::Polygon(0)))
    ));
    assert!(matches!(
        app.rollover_at(rect.center(), rect),
        Some((_, Component::Polygon(1)))
    ));
    let _ = crate::tests::draw(
        app,
        ctx,
        vec2(1260., 820.),
        vec![egui::Event::PointerMoved(at)],
    );
    let hovered = picture(app, ctx);
    assert_eq!(plain.dimensions(), hovered.dimensions());
    let (w, h) = plain.dimensions();
    // The near polygon covers the centre. Sample the floor on either side,
    // keeping its edges out of the comparison under multisampling.
    assert_eq!(
        plain[(w / 2, h / 2)],
        hovered[(w / 2, h / 2)],
        "hover behind a nearer face"
    );
    let tint = crate::theme::viewport::rollover_face().to_srgba_unmultiplied();
    let (mut darkest, mut brightest) = (u8::MAX, u8::MIN);
    for y in h / 4..3 * h / 4 {
        for x in (w / 4..3 * w / 8).chain(5 * w / 8..3 * w / 4) {
            let base = plain[(x, y)].0;
            let actual = hovered[(x, y)].0;
            darkest = darkest.min(base[0]);
            brightest = brightest.max(base[0]);
            for c in 0..3 {
                // The material retains three quarters of its contribution at
                // every sample. Allow the target to round to an 8-bit value.
                let expected = (3 * u16::from(base[c]) + u16::from(tint[c])) / 4;
                assert!(
                    expected.abs_diff(u16::from(actual[c])) <= 2,
                    "uneven or opaque hover at {x},{y}: {base:?} -> {actual:?}, tint {tint:?}"
                );
            }
        }
    }
    assert!(
        brightest.saturating_sub(darkest) > 32,
        "fixture must show the image pattern: {darkest}..{brightest}"
    );
}
