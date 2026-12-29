//! The bundled Hydra kit (kits/hydra) end to end: a snapshot of a lit
//! cube rendered by its helper with Storm, and the USD stage the helper
//! builds from a snapshot. Needs the helper built
//! (`scripts/build-hydra-helper.sh`, which needs Blender's library pack);
//! where it isn't, these tests say so and pass, so CI without the pack
//! skips them cleanly.
use super::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_render::{self, KitRenderer};
use operandi_core::render_snapshot::{self, Snapshot as OrsSnapshot};
use operandi_core::{Command, Editor, Mesh, Transform};
use std::path::PathBuf;
/// The helper in a built Hydra kit folder, for this platform
/// (`bin/<os>-<arch>/operandi-hydra`, `.exe` on Windows).
fn hydra_helper(kits: &std::path::Path) -> PathBuf {
    kits.join(format!(
        "hydra/bin/{}/operandi-hydra{}",
        operandi_core::kit_manifest::this_platform(),
        std::env::consts::EXE_SUFFIX
    ))
}

/// Where the Hydra helper builds (scripts/build-hydra-helper.sh): Apple
/// silicon Macs, x86_64 Linux and x64 Windows.
const HYDRA_PLATFORM: bool = cfg!(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "windows", target_arch = "x86_64")
));

/// Whether the environment asks Storm for the simplified form of materials
/// with pictures (`storm_picture_limit` in the helper).
fn storm_simplifies_pictures() -> bool {
    std::env::var("OPERANDI_HYDRA_MATERIALX_IMAGES").is_ok_and(|v| v.starts_with('0'))
}

/// The kit folder the build script lays out, when it's there.
pub(super) fn built_kit() -> Option<PathBuf> {
    let kits = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../development/hydra/kit");
    let helper = hydra_helper(&kits);
    if HYDRA_PLATFORM && helper.is_file() {
        Some(kits)
    } else {
        eprintln!("skipped: the Hydra helper isn't built (scripts/build-hydra-helper.sh)");
        None
    }
}

pub(super) fn storm(kits: &std::path::Path, caches: &std::path::Path) -> KitRenderer {
    // A bundled kit is on unless the user turned it off; this one is read
    // as an ordinary kit, so turn it on.
    let mut state = KitState::default();
    state.enabled.insert("hydra".into());
    let report = kit_render::load(&kit_folder::discover(kits), &state, caches);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let renderer = report
        .renderers
        .into_iter()
        .find(|r| r.id == "hydra.storm")
        .expect("the kit's Storm renderer");
    assert_eq!(renderer.label, "Storm (Hydra)");
    renderer
}

pub(super) fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oc-hydra-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A 1 m cube on the origin lit by one directional light from above and
/// in front.
pub(super) fn lit_cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    e.scene
        .add_light(
            LightSettings::new(LightKind::Directional),
            Transform {
                rotation: DVec3::new(-50f64, 30., 0.).map(f64::to_radians),
                ..Default::default()
            },
        )
        .unwrap();
    e
}

pub(super) fn view() -> View {
    View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4)
}

#[test]
fn the_hydra_kit_renders_a_lit_cube_with_storm() {
    let Some(kits) = built_kit() else { return };
    let out = temp("render");
    let renderer = storm(&kits, &out.join("caches"));
    let e = lit_cube();
    let meshes = scene_meshes(&e.scene).unwrap();
    let settings = final_settings(&e.scene, 64, 48, view(), &[]);
    let names = vec!["combined".to_owned()];
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
    let control = RenderControl::default();
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    assert_eq!((image.width, image.height), (64, 48));
    assert_eq!(image.rgba.len(), 64 * 48 * 4);
    let px = |x: usize, y: usize| &image.rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
    // The cube covers the centre, lit; the picture isn't empty.
    let centre = px(32, 24);
    assert!(centre[3] > 0.99, "the cube covers the centre: {centre:?}");
    assert!(
        centre[0] + centre[1] + centre[2] > 0.05,
        "the cube is lit: {centre:?}"
    );
    // The cube's front face is about 17 pixels across at 4 m.
    let lit = image
        .rgba
        .chunks(4)
        .filter(|p| p[0] + p[1] + p[2] > 0.01)
        .count();
    assert!(lit > 200, "only {lit} pixels have any light");
    // Storm's shadow maps don't draw with Metal: the Mac says so instead
    // (OpenGL draws them: the_hydra_kit_draws_storm_shadows_off_the_mac).
    #[cfg(target_os = "macos")]
    assert!(
        control
            .notes()
            .iter()
            .any(|n| n.contains("can't draw shadows on macOS")),
        "{:?}",
        control.notes()
    );
    let _ = std::fs::remove_dir_all(&out);
}

/// Storm draws a directional light's shadow on OpenGL (Linux; Hydra H5):
/// a cube on a ground slab rendered with the light's shadows on and off;
/// with them on, part of the ground beside the cube is much darker. The
/// Mac (Metal) has no Storm shadows yet and says so instead (above).
#[test]
#[cfg(not(target_os = "macos"))]
fn the_hydra_kit_draws_storm_shadows_off_the_mac() {
    use operandi_core::camera_light::ShadowType;
    let Some(kits) = built_kit() else { return };
    let out = temp("shadows");
    let renderer = storm(&kits, &out.join("caches"));
    let render = |shadow: ShadowType| {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active_mut().unwrap().mesh =
            Mesh::box_mesh(DVec3::new(0., -0.55, 0.), DVec3::new(6., 0.1, 6.), 0)
                .unwrap()
                .into();
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active_mut().unwrap().mesh =
            Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
        let mut light = LightSettings::new(LightKind::Directional);
        light.shadow = shadow;
        e.scene
            .add_light(
                light,
                Transform {
                    rotation: DVec3::new(-25f64, 70., 0.).map(f64::to_radians),
                    ..Default::default()
                },
            )
            .unwrap();
        // A low light from the side throws a long shadow across the
        // ground. The camera looks down at the origin from in front.
        let forward = DVec3::new(0., -3., -4.).normalize();
        let up = DVec3::X.cross(forward).normalize();
        let camera = View::perspective(DVec3::new(0., 3., 4.), DVec3::X, up, forward, 0.6);
        let meshes = scene_meshes(&e.scene).unwrap();
        let settings = final_settings(&e.scene, 96, 72, camera, &[]);
        let names = vec!["combined".to_owned()];
        let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
        let control = RenderControl::default();
        let image =
            kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
        (image, control.notes())
    };
    let (lit, lit_notes) = render(ShadowType::None);
    let (shadowed, notes) = render(ShadowType::RayTraced);
    assert!(
        !notes.iter().any(|n| n.contains("shadow")),
        "Storm draws these shadows: {notes:?}"
    );
    assert!(
        !lit_notes.iter().any(|n| n.contains("shadow")),
        "{lit_notes:?}"
    );
    let luma = |p: &[f32]| p[0] + p[1] + p[2];
    let darker = lit
        .rgba
        .chunks(4)
        .zip(shadowed.rgba.chunks(4))
        .filter(|(a, b)| luma(a) > 0.05 && luma(b) < luma(a) * 0.6)
        .count();
    // The shadow covers a few hundred of the 6912 pixels.
    assert!(darker > 150, "only {darker} pixels are in shadow");
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn the_hydra_helper_builds_a_usd_stage_from_a_snapshot() {
    let Some(kits) = built_kit() else { return };
    let dir = temp("stage");
    let e = lit_cube();
    let meshes = scene_meshes(&e.scene).unwrap();
    let settings = final_settings(&e.scene, 40, 30, view(), &[]);
    let names = vec!["combined".to_owned()];
    let snap = snapshot::finish(
        snapshot::prepare(&e.scene, &meshes, &settings, &names),
        &meshes,
    );
    let snap_dir = dir.join("snapshot");
    let out_dir = dir.join("output");
    std::fs::create_dir_all(&out_dir).unwrap();
    render_snapshot::write(&snap, &snap_dir).unwrap();
    let helper = hydra_helper(&kits);
    let run = std::process::Command::new(&helper)
        .arg("render")
        .arg(&snap_dir)
        .arg(&out_dir)
        .env("OPERANDI_KIT_PROTOCOL", "2")
        .env("OPERANDI_KIT_DIR", kits.join("hydra"))
        .env("OPERANDI_KIT_CACHE", dir.join("cache"))
        .env("OPERANDI_HYDRA_DUMP_USDA", "1")
        .env("OPERANDI_KEEP_RENDER_SNAPSHOT", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    // The protocol lines Operandi reads.
    assert!(stdout.contains("status: Rendering with Storm"), "{stdout}");
    assert!(stdout.contains("picture: combined"), "{stdout}");
    assert!(stdout.lines().any(|l| l == "progress: 1"), "{stdout}");
    assert!(out_dir.join("combined.exr").is_file());
    // The stage it rendered, as the dump option writes it.
    let usda = std::fs::read_to_string(out_dir.join("scene.usda")).unwrap();
    for wanted in [
        "upAxis = \"Y\"",
        "def Camera \"Camera\"",
        "def Mesh \"G0_",
        "def DistantLight \"L0_",
        "bool inputs:normalize = 1",
        "ND_open_pbr_surface_surfaceshader",
        "UsdPreviewSurface",
        "rel material:binding",
        "uniform token subdivisionScheme = \"none\"",
    ] {
        assert!(usda.contains(wanted), "no {wanted} in the stage:\n{usda}");
    }
    // 12 triangles of the cube.
    assert!(usda.contains("int[] faceVertexCounts = [3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3]"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_hydra_helper_reports_a_broken_snapshot_on_its_last_line() {
    let Some(kits) = built_kit() else { return };
    let dir = temp("broken");
    std::fs::write(dir.join("scene.json"), b"{\"format\": \"something else\"}").unwrap();
    let run = std::process::Command::new(hydra_helper(&kits))
        .arg("render")
        .arg(&dir)
        .arg(dir.join("out"))
        .output()
        .unwrap();
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr
            .lines()
            .last()
            .is_some_and(|l| l.contains("isn't an Operandi render snapshot")),
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs the helper on `snap` with the stage dump on; returns its stdout
/// and the stage.
fn render_with_dump(
    kits: &std::path::Path,
    snap: &OrsSnapshot,
    dir: &std::path::Path,
) -> (String, String) {
    let snap_dir = dir.join("snapshot");
    let out_dir = dir.join("output");
    std::fs::create_dir_all(&out_dir).unwrap();
    render_snapshot::write(snap, &snap_dir).unwrap();
    let run = std::process::Command::new(hydra_helper(kits))
        .arg("render")
        .arg(&snap_dir)
        .arg(&out_dir)
        .env("OPERANDI_KIT_CACHE", dir.join("cache"))
        .env("OPERANDI_HYDRA_DUMP_USDA", "1")
        .env("OPERANDI_KEEP_RENDER_SNAPSHOT", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        run.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(out_dir.join("combined.exr").is_file());
    let usda = std::fs::read_to_string(out_dir.join("scene.usda")).unwrap();
    (stdout, usda)
}

#[test]
fn the_hydra_helper_carries_copies_every_light_kind_and_an_image_map() {
    let Some(kits) = built_kit() else { return };
    let dir = temp("busy");
    // The image map's file isn't a real picture: Storm must carry on.
    let image = dir.join("grid.png");
    let e = super::snapshot_tests::busy_scene(&image);
    let scene = e.evaluated(operandi_core::evaluate::Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 48, 36, view(), &[]);
    let snap = snapshot::snapshot(&scene, &meshes, &settings, &["combined".to_owned()]);
    let (stdout, usda) = render_with_dump(&kits, &snap, &dir);
    // The Replicator's five copies and their original instance one class.
    assert_eq!(usda.matches("instanceable = true").count(), 6, "{usda}");
    assert!(
        usda.contains("class \"Prototypes\"") || usda.contains("class \"P"),
        "{usda}"
    );
    for wanted in [
        "def DistantLight",
        "def SphereLight",
        "def RectLight",
        "def CylinderLight",
        "ShapingAPI",
        "float inputs:shaping:cone:angle",
        "ND_image_color4",
        "UsdUVTexture",
    ] {
        assert!(usda.contains(wanted), "no {wanted} in the stage:\n{usda}");
    }
    // What Storm can't carry is said, not faked.
    for note in [
        "mesh lights only glow",
        "Left out (no Storm equivalent): portal",
    ] {
        assert!(stdout.contains(note), "no note \"{note}\":\n{stdout}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_hydra_kit_renders_an_imported_usdz_material_s_maps() {
    // Apple's toy biplane rendered grey with Storm: its imported maps (a
    // colour map under an occlusion layer, one-channel metalness and
    // roughness) reached the helper as mid-grey constants.
    let Some(kits) = built_kit() else { return };
    let dir = temp("usdz-maps");
    let mut e = lit_cube();
    let [colour, ao, metal, rough] = super::snapshot_tests::usdz_style_maps(
        &mut e,
        &dir.join("toy_biplane_textures"),
        [255, 0, 0],
    );
    let scene = e.evaluated(operandi_core::evaluate::Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    // The stage reads every map from its unpacked file.
    let settings = final_settings(&scene, 64, 48, view(), &[]);
    let names = vec!["combined".to_owned()];
    let snap = snapshot::snapshot(&scene, &meshes, &settings, &names);
    let (stdout, usda) = render_with_dump(&kits, &snap, &dir);
    for file in [&colour, &metal, &rough] {
        assert!(
            usda.contains(&format!("@{}@", file.display())),
            "no {} in the stage:\n{usda}",
            file.display()
        );
    }
    // The maps have no alpha, so they are read for their colour alone.
    for wanted in ["ND_image_color3", "UsdUVTexture"] {
        assert!(usda.contains(wanted), "no {wanted} in the stage:\n{usda}");
    }
    // Storm gets the whole material, the occlusion map included.
    if !storm_simplifies_pictures() {
        assert!(usda.contains("/Network.outputs:surface>"), "{usda}");
        assert!(usda.contains(&format!("@{}@", ao.display())), "{usda}");
        assert!(!stdout.contains("UsdPreviewSurface"), "{stdout}");
    }
    // The picture: the cube is the colour map's red.
    let renderer = storm(&kits, &dir.join("caches"));
    let prepared = snapshot::prepare(&scene, &meshes, &settings, &names);
    let image = kit_renderer::render(
        &renderer,
        prepared,
        &meshes,
        &settings,
        None,
        &RenderControl::default(),
    )
    .unwrap();
    let centre = &image.rgba[(24 * 64 + 32) * 4..(24 * 64 + 32) * 4 + 4];
    assert!(centre[3] > 0.99, "the cube covers the centre: {centre:?}");
    assert!(
        centre[0] > 0.05 && centre[0] > 4. * centre[1] && centre[0] > 4. * centre[2],
        "the cube is red, not grey: {centre:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lit cube with its UVs in a named map ("Texture", as imported USD
/// meshes keep them), plus a normal map layer reading `picture` when
/// given one. The cube's front face faces the camera.
pub(super) fn normal_mapped_cube(picture: Option<&std::path::Path>) -> Editor {
    use operandi_core::shader_tree::TextureEffect;
    let mut e = lit_cube();
    lay_out_from_the_front(&mut e);
    if let Some(picture) = picture {
        add_picture(&mut e, picture, TextureEffect::Normal);
    }
    e
}

/// Gives the active mesh UVs that look at it from the front.
pub(super) fn lay_out_from_the_front(e: &mut Editor) {
    let item = e.scene.active_mut().unwrap();
    let mut mesh = (*item.mesh).clone();
    let corners: Vec<Vec<Option<glam::DVec2>>> = mesh
        .faces
        .iter()
        .map(|f| {
            f.vertices
                .iter()
                .map(|&v| {
                    let p = mesh.vertices[v as usize];
                    Some(glam::DVec2::new(p.x + 0.5, p.y + 0.5))
                })
                .collect()
        })
        .collect();
    mesh.uv_maps.insert("Texture".into(), corners);
    item.mesh = mesh.into();
}

/// Adds the 4 x 4 `picture` over the first material, driving `effect`.
pub(super) fn add_picture(
    e: &mut Editor,
    picture: &std::path::Path,
    effect: operandi_core::shader_tree::TextureEffect,
) {
    use operandi_core::shader_tree::{NewLayer, NodeKind, ShaderTreeEdit};
    let layer = e.scene.shader_tree.next_id;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::ImageMap,
        selected: Some(4),
    }))
    .unwrap();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
        node: layer,
        image: Some((picture.to_string_lossy().into_owned(), 4, 4)),
    }))
    .unwrap();
    let mut node = e.scene.shader_tree.get(layer).unwrap().clone();
    let NodeKind::Texture(t) = &mut node.kind else {
        panic!("an image map layer")
    };
    t.effect = effect;
    e.scene.shader_tree.replace(node).unwrap();
}

#[test]
fn the_hydra_kit_draws_a_normal_map_through_usd_preview_surface() {
    // Apple's toy biplane: its normal map never reached Storm (nor
    // Cycles). Storm reads it as UsdPreviewSurface's `normal` fed by a
    // UsdUVTexture reading the picture raw as 2x − 1.
    let Some(kits) = built_kit() else { return };
    let dir = temp("normal-map");
    // Every texel's normal leans well toward +X: the front face turns
    // toward the light (or away), so its shade changes.
    let picture = dir.join("lean_normal.png");
    image::RgbImage::from_pixel(4, 4, image::Rgb([230, 128, 160]))
        .save(&picture)
        .unwrap();
    let render = |e: &Editor, tag: &str| {
        let scene = e.evaluated(operandi_core::evaluate::Purpose::Final);
        let meshes = scene_meshes(&scene).unwrap();
        let settings = final_settings(&scene, 64, 48, view(), &[]);
        let names = vec!["combined".to_owned()];
        let snap = snapshot::snapshot(&scene, &meshes, &settings, &names);
        let (_, usda) = render_with_dump(&kits, &snap, &dir.join(tag));
        let renderer = storm(&kits, &dir.join("caches"));
        let prepared = snapshot::prepare(&scene, &meshes, &settings, &names);
        let image = kit_renderer::render(
            &renderer,
            prepared,
            &meshes,
            &settings,
            None,
            &RenderControl::default(),
        )
        .unwrap();
        let c = &image.rgba[(24 * 64 + 32) * 4..(24 * 64 + 32) * 4 + 4];
        (usda, [c[0], c[1], c[2], c[3]])
    };
    let (_, flat) = render(&normal_mapped_cube(None), "flat");
    let (usda, mapped) = render(&normal_mapped_cube(Some(&picture)), "mapped");
    for wanted in [
        "normal3f inputs:normal.connect",
        "float4 inputs:scale = (2, 2, 2, 1)",
        "float4 inputs:bias = (-1, -1, -1, 0)",
        "token inputs:sourceColorSpace = \"raw\"",
        "lean_normal.png@",
    ] {
        assert!(usda.contains(wanted), "no {wanted} in the stage:\n{usda}");
    }
    assert!(flat[3] > 0.99 && mapped[3] > 0.99, "{flat:?} {mapped:?}");
    let luma = |c: [f32; 4]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    assert!(
        (luma(flat) - luma(mapped)).abs() > 0.1 * luma(flat).max(1e-3),
        "the normal map changes the front face's shade: {flat:?} vs {mapped:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_hydra_kit_lists_storm_with_its_settings_and_outputs() {
    // Step H2: the helper lists the installed Hydra delegates; Storm is
    // always one, with the settings it declares (settings as data) and
    // the outputs its AOVs feed.
    let Some(kits) = built_kit() else { return };
    let dir = temp("list");
    let r = storm(&kits, &dir.join("caches"));
    assert_eq!(r.name, "storm");
    assert!(r.unavailable.is_none());
    assert_eq!(
        r.outputs,
        ["combined", "depth", "normal", "segment", "albedo"]
    );
    let max = r
        .setting("maxLights")
        .expect("Storm's Maximum number of lights");
    assert_eq!(max.kind, operandi_core::kit_render::SettingKind::Int);
    assert_eq!(
        max.default,
        operandi_core::kit_render::SettingValue::Int(16)
    );
    assert!(r.setting("enableTinyPrimCulling").is_some());
    // The scene decides these itself, so they aren't offered.
    assert!(r.setting("domeLightCameraVisibility").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn storm_normals_keep_their_negative_side() {
    let Some(kits) = built_kit() else { return };
    let dir = temp("normal-signs");
    let renderer = storm(&kits, &dir.join("caches"));
    let e = lit_cube();
    let meshes = scene_meshes(&e.scene).unwrap();
    // From the front left: the cube's -X face points left of the camera.
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let corner = View::perspective(
        DVec3::new(-4. * half, 0., 4. * half),
        DVec3::new(half, 0., half),
        DVec3::Y,
        DVec3::new(half, 0., -half),
        0.4,
    );
    let settings = final_settings(&e.scene, 64, 48, corner, &[]);
    let names = ["combined", "normal"].map(str::to_owned).to_vec();
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
    let control = RenderControl::default();
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    let pass = crate::kit_outputs::name_pass("normal").unwrap();
    let (_, v) = image.passes.iter().find(|(q, _)| *q == pass).unwrap();
    let at = |x: usize| [0, 1, 2].map(|k| v[(24 * 64 + x) * 4 + k]);
    let (left, right) = (at(27), at(37));
    assert!(left[0] < -0.99 && left[2].abs() < 0.05, "{left:?}");
    assert!(right[2] > 0.99 && right[0].abs() < 0.05, "{right:?}");
}

#[test]
fn storm_writes_depth_normal_and_segment_outputs() {
    use crate::kit_outputs::name_pass;
    let Some(kits) = built_kit() else { return };
    let dir = temp("aovs");
    let renderer = storm(&kits, &dir.join("caches"));
    let e = lit_cube();
    let meshes = scene_meshes(&e.scene).unwrap();
    let settings = final_settings(&e.scene, 64, 48, view(), &[]);
    let names: Vec<String> = ["combined", "depth", "normal", "segment", "uv"]
        .map(str::to_owned)
        .to_vec();
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
    let control = RenderControl::default();
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    let pass = |name: &str| {
        let p = name_pass(name).unwrap();
        image
            .passes
            .iter()
            .find(|(q, _)| *q == p)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("no {name} picture"))
    };
    let at = |v: &[f32], x: usize, y: usize| {
        [
            v[(y * 64 + x) * 4],
            v[(y * 64 + x) * 4 + 1],
            v[(y * 64 + x) * 4 + 2],
        ]
    };
    // The camera is 4 m from the origin looking down -Z; the cube's front
    // face is at z = 0.5, so 3.5 m away along the view axis.
    let depth = pass("depth");
    let d = at(&depth, 32, 24)[0];
    assert!((d - 3.5).abs() < 0.02, "depth at the centre: {d}");
    assert!(at(&depth, 1, 1)[0] > 1e9, "the background is far away");
    // The front face's world-space normal faces the camera (+Z).
    let n = at(&pass("normal"), 32, 24);
    assert!(
        n[2] > 0.99 && n[0].abs() < 0.05 && n[1].abs() < 0.05,
        "{n:?}"
    );
    // Segment: the cube's own segment colour.
    let segment = pass("segment");
    let seg = at(&segment, 32, 24);
    let want = meshes[0].segment_color;
    assert!(
        seg.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4),
        "{seg:?} vs {want:?} (alpha {}, {} pixels drawn; notes {:?})",
        segment[(24 * 64 + 32) * 4 + 3],
        segment.chunks(4).filter(|p| p[3] > 0.0).count(),
        control.notes()
    );
    // The background shows no surface. Storm's multisampled id pictures
    // read back stale GPU memory there (and now and then over the cube)
    // on Metal; the ids are drawn single-sampled for this.
    assert_eq!(
        segment[(64 + 1) * 4 + 3],
        0.0,
        "the background has no segment"
    );
    // The same pixels as the depth picture, give or take the cube's
    // outline (depth is multisampled, the ids aren't).
    let ids = segment.chunks(4).filter(|p| p[3] > 0.0).count() as f64;
    let covered = depth.chunks(4).filter(|p| p[0] < 1e9).count() as f64;
    assert!(
        (ids - covered).abs() < 0.2 * covered,
        "the segment picture covers {ids} pixels, the depth picture {covered}"
    );
    // Storm makes no UV picture: left out with a note, kept empty.
    let notes = control.notes();
    assert!(
        notes.iter().any(|n| n.contains("doesn't make: uv")),
        "{notes:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_renderer_setting_reaches_storm() {
    use operandi_core::kit_render::SettingValue;
    // Maximum number of lights 0: Storm lights nothing, so the lit cube
    // goes black. A key Storm doesn't have is left out with a note.
    let Some(kits) = built_kit() else { return };
    let dir = temp("setting");
    let renderer = storm(&kits, &dir.join("caches"));
    let centre = |e: &Editor| {
        let meshes = scene_meshes(&e.scene).unwrap();
        let settings = final_settings(&e.scene, 64, 48, view(), &[]);
        let names = vec!["combined".to_owned()];
        let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
        let control = RenderControl::default();
        let image =
            kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
        let c = &image.rgba[(24 * 64 + 32) * 4..(24 * 64 + 32) * 4 + 4];
        ([c[0], c[1], c[2], c[3]], control.notes())
    };
    let mut e = lit_cube();
    let (lit, _) = centre(&e);
    assert!(lit[0] + lit[1] + lit[2] > 0.05, "{lit:?}");
    let values = e
        .scene
        .render
        .renderer_settings
        .entry("hydra.storm".into())
        .or_default();
    values.insert("maxLights".into(), SettingValue::Int(0));
    values.insert("noSuchSetting".into(), SettingValue::Bool(true));
    e.scene.render.renderer = "hydra.storm".into();
    let (dark, notes) = centre(&e);
    assert!(dark[3] > 0.99, "the cube is still drawn: {dark:?}");
    assert!(dark[0] + dark[1] + dark[2] < 0.01, "no lights: {dark:?}");
    assert!(
        notes.iter().any(|n| n.contains("no setting noSuchSetting")),
        "{notes:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_hydra_kit_draws_a_materialx_graph_s_colour_map() {
    // Apple's baseball glove imported its material as a MaterialX graph,
    // and Storm drew it plain white-grey: the snapshot's flat form held
    // none of the graph's maps.
    let Some(kits) = built_kit() else { return };
    let dir = temp("graph-map");
    let red = dir.join("leather_bc.png");
    image::RgbImage::from_pixel(8, 8, image::Rgb([230, 20, 10]))
        .save(&red)
        .unwrap();
    let mtlx = super::materialx_graph_tests::MAPPED_NOISE
        .replace("/textures/leather_bc.png", &red.to_string_lossy());
    let mut scene = super::materialx_graph_tests::square(&mtlx);
    scene
        .add_light(
            LightSettings::new(LightKind::Directional),
            Transform {
                rotation: DVec3::new(-20f64, 10., 0.).map(f64::to_radians),
                ..Default::default()
            },
        )
        .unwrap();
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 64, 48, view(), &[]);
    let names = vec!["combined".to_owned()];
    let snap = snapshot::snapshot(&scene, &meshes, &settings, &names);
    let (_, usda) = render_with_dump(&kits, &snap, &dir);
    assert!(
        usda.contains(&format!("@{}@", red.display())) && usda.contains("UsdUVTexture"),
        "the colour map isn't in the stage:\n{usda}"
    );
    let renderer = storm(&kits, &dir.join("caches"));
    let prepared = snapshot::prepare(&scene, &meshes, &settings, &names);
    let image = kit_renderer::render(
        &renderer,
        prepared,
        &meshes,
        &settings,
        None,
        &RenderControl::default(),
    )
    .unwrap();
    let centre = &image.rgba[(24 * 64 + 32) * 4..(24 * 64 + 32) * 4 + 3];
    assert!(
        centre[0] > 0.05 && centre[0] > 1.8 * centre[1] && centre[0] > 1.8 * centre[2],
        "the square is drawn with its red map: {centre:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_hydra_kit_draws_a_new_node_material() {
    let Some(kits) = built_kit() else { return };
    let dir = temp("new-node-material");
    let mut scene = super::materialx_graph_tests::new_node_material_over_red();
    scene
        .add_light(
            LightSettings::new(LightKind::Directional),
            Transform {
                rotation: DVec3::new(-20f64, 10., 0.).map(f64::to_radians),
                ..Default::default()
            },
        )
        .unwrap();
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 64, 48, view(), &[]);
    let names = vec!["combined".to_owned()];
    let image = kit_renderer::render(
        &storm(&kits, &dir.join("caches")),
        snapshot::prepare(&scene, &meshes, &settings, &names),
        &meshes,
        &settings,
        None,
        &RenderControl::default(),
    )
    .unwrap();
    let centre = &image.rgba[(24 * 64 + 32) * 4..][..3];
    // The red Material below would leave next to no green.
    assert!(
        centre[1] > 0.05 && centre[1] > 0.7 * centre[0],
        "the cube is the graph's grey: {centre:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lit cube with a one-colour picture layer over a white material,
/// after `change` has set the layer up, drawn by Storm: the stage and the
/// colour at the cube's middle. The cube has no UVs of its own.
fn pictured_cube(
    kits: &std::path::Path,
    tag: &str,
    pictures: &[[u8; 3]],
    change: impl Fn(&mut operandi_core::shader_tree::Node),
) -> (OrsSnapshot, String, [f32; 4]) {
    use operandi_core::shader_tree::{NewLayer, ShaderTreeEdit};
    let dir = temp(tag);
    let mut e = lit_cube();
    for (k, colour) in pictures.iter().enumerate() {
        let path = dir.join(format!("{k}.png"));
        image::RgbImage::from_pixel(4, 4, image::Rgb(*colour))
            .save(&path)
            .unwrap();
        let layer = e.scene.shader_tree.next_id;
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::ImageMap,
            selected: Some(4),
        }))
        .unwrap();
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
            node: layer,
            image: Some((path.to_string_lossy().into_owned(), 4, 4)),
        }))
        .unwrap();
        let mut node = e.scene.shader_tree.get(layer).unwrap().clone();
        change(&mut node);
        e.scene.shader_tree.replace(node).unwrap();
    }
    let scene = e.evaluated(operandi_core::evaluate::Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 64, 48, view(), &[]);
    let names = vec!["combined".to_owned()];
    let snap = snapshot::snapshot(&scene, &meshes, &settings, &names);
    let (_, usda) = render_with_dump(kits, &snap, &dir);
    let image = kit_renderer::render(
        &storm(kits, &dir.join("caches")),
        snapshot::prepare(&scene, &meshes, &settings, &names),
        &meshes,
        &settings,
        None,
        &RenderControl::default(),
    )
    .unwrap();
    let centre = image.rgba[(24 * 64 + 32) * 4..][..4].try_into().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (snap, usda, centre)
}

#[test]
fn storm_blends_a_half_strength_picture() {
    // The flat form had no way to say "half a picture": the colour became
    // a plain grey.
    if storm_simplifies_pictures() {
        return;
    }
    let Some(kits) = built_kit() else { return };
    let red = &[[255, 0, 0]];
    let (_, _, full) = pictured_cube(&kits, "full", red, |_| {});
    let (_, usda, half) = pictured_cube(&kits, "half", red, |n| n.layer.opacity = 0.5);
    assert!(usda.contains("ND_mix_color3"), "{usda}");
    assert!(
        full[0] > 0.05 && full[1] < 0.2 * full[0],
        "the picture alone is red: {full:?}"
    );
    assert!(
        half[1] > 0.2 * half[0] && half[1] < 0.9 * half[0],
        "half of it is pink, not grey: {half:?}"
    );
}

#[test]
fn storm_draws_a_material_with_more_pictures_than_it_can_read() {
    // Past the driver's limit the shader didn't link and the cube was plain
    // grey: 16 did that with a light that casts shadows, on Linux.
    if std::env::var_os("OPERANDI_HYDRA_MATERIALX_IMAGES").is_some() {
        return; // The limit is off, or everything is simplified.
    }
    let Some(kits) = built_kit() else { return };
    let mut whole = Vec::new();
    for count in [12, 16, 40] {
        let many = vec![[255, 0, 0]; count];
        // See-through, or the top one would hide the others.
        let (_, usda, centre) = pictured_cube(&kits, "many", &many, |n| n.layer.opacity = 0.5);
        assert!(centre[0] > 0.05, "{count}: drawn, not black: {centre:?}");
        if usda.contains("/Network.outputs:surface>") {
            whole.push(count);
            assert!(
                centre[1] < 0.2 * centre[0],
                "{count} red pictures are red: {centre:?}"
            );
        }
    }
    let mac = cfg!(target_os = "macos");
    assert_eq!(whole, if mac { vec![12, 16, 40] } else { vec![12] });
}

#[test]
fn a_transparent_amount_picture_cuts_the_right_way_round() {
    use operandi_core::shader_tree::{NodeKind, TextureEffect};
    let Some(kits) = built_kit() else { return };
    let see_through = |n: &mut operandi_core::shader_tree::Node| {
        let NodeKind::Texture(t) = &mut n.kind else {
            panic!("an image map layer")
        };
        t.effect = TextureEffect::TransparentAmount;
    };
    // Black: not see-through at all. White: gone.
    let (snap, _, solid) = pictured_cube(&kits, "solid", &[[0; 3]], see_through);
    let (_, _, clear) = pictured_cube(&kits, "clear", &[[255; 3]], see_through);
    let opacity = snap
        .materials
        .iter()
        .find_map(|m| m.openpbr.get("geometry_opacity"));
    assert!(
        matches!(opacity, Some(render_snapshot::Param::Image(r)) if r.invert),
        "{opacity:?}"
    );
    // The background is black.
    let light = |c: [f32; 4]| c[0] + c[1] + c[2];
    assert!(light(solid) > 0.05, "black keeps the cube: {solid:?}");
    // UsdPreviewSurface keeps a faint highlight where it is cut away.
    assert!(
        light(clear) < 0.1 * light(solid),
        "white cuts it away: {clear:?}"
    );
}

#[test]
fn storm_leans_a_normal_map_along_the_uvs() {
    // The light comes from above, a little to the right. Storm works out
    // which way a normal map's red and green point from the UVs, so the
    // same lean has to follow them when they are mirrored or turned.
    if storm_simplifies_pictures() {
        return;
    }
    let Some(kits) = built_kit() else { return };
    let shade = |uv: fn(glam::DVec2) -> glam::DVec2, colour: [u8; 3], for_3delight: bool| {
        let dir = temp("normal-lean");
        let picture = dir.join("lean.png");
        image::RgbImage::from_pixel(4, 4, image::Rgb(colour))
            .save(&picture)
            .unwrap();
        let mut e = normal_mapped_cube(Some(&picture));
        let item = e.scene.active_mut().unwrap();
        let mut mesh = (*item.mesh).clone();
        let map = mesh.uv_maps.get_mut("Texture").unwrap();
        for corner in map.iter_mut().flatten().flatten() {
            *corner = uv(*corner);
        }
        item.mesh = mesh.into();
        let scene = e.evaluated(operandi_core::evaluate::Purpose::Final);
        let meshes = scene_meshes(&scene).unwrap();
        let settings = final_settings(&scene, 64, 48, view(), &[]);
        let names = vec!["combined".to_owned()];
        let mut renderer = storm(&kits, &dir.join("caches"));
        // What 3Delight is sent is standard MaterialX too, so Storm can
        // show that it holds together.
        let wanted = if for_3delight { "1" } else { "0" };
        renderer
            .env
            .push(("OPERANDI_3DELIGHT_WORKAROUNDS".into(), wanted.into()));
        let image = kit_renderer::render(
            &renderer,
            snapshot::prepare(&scene, &meshes, &settings, &names),
            &meshes,
            &settings,
            None,
            &RenderControl::default(),
        )
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        image.rgba[(24 * 64 + 32) * 4]
    };
    let (more_red, less_red) = ([230, 128, 160], [26, 128, 160]);
    let (more_green, less_green) = ([128, 230, 160], [128, 26, 160]);
    // Each layout of the UVs, with the picture that leans right and the one
    // that leans left on it.
    type Layout = fn(glam::DVec2) -> glam::DVec2;
    let layouts: [(&str, Layout, [u8; 3], [u8; 3]); 3] = [
        ("straight", |p| p, more_red, less_red),
        (
            "mirrored",
            |p| glam::DVec2::new(-p.x, p.y),
            less_red,
            more_red,
        ),
        (
            "turned",
            |p| glam::DVec2::new(p.y, 1. - p.x),
            less_green,
            more_green,
        ),
    ];
    for (name, uv, right, left) in layouts {
        for for_3delight in [false, true] {
            let (right, left) = (
                shade(uv, right, for_3delight),
                shade(uv, left, for_3delight),
            );
            assert!(
                right > left + 0.05,
                "{name}, for 3Delight {for_3delight}: leaning to the light is brighter: \
                 {right} vs {left}"
            );
        }
    }
}
