//! 3Delight against Cycles (the source of truth, docs/RENDERING.md):
//! the same small scenes rendered with both, compared pixel by pixel.
//! Jason's toy biplane came out washed out and over-bright in 3Delight
//! while Cycles looked right. These need Cycles built in (`--features
//! cycles`) and the Hydra and 3Delight kits (see
//! `kit_renderer_3delight_tests`); without them they say so and pass.
use super::kit_renderer_3delight_tests::{delight, kit_with_3delight, one_render_at_a_time, temp};
use super::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::shader_tree::NodeKind;
use operandi_core::{Command, Editor, Mesh, Transform};

const W: u32 = 48;
const H: u32 = 48;

/// A 2 m square facing the camera (+Z), filling the middle of the frame.
pub(super) fn facing_plane(colour: [f64; 3]) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::new(2., 2., 0.02), 0)
        .unwrap()
        .into();
    for n in &mut e.scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = colour;
        }
    }
    e
}

/// From 4 m away, `degrees` to the right of straight on.
pub(super) fn view_from(degrees: f64) -> View {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let back = DVec3::new(sin, 0., cos);
    View::perspective(back * 4., DVec3::new(cos, 0., -sin), DVec3::Y, -back, 0.3)
}

/// The mean colour of the picture's middle 8x8 pixels.
fn middle(image: &Image) -> [f32; 3] {
    let mut sum = [0f32; 3];
    for y in H / 2 - 4..H / 2 + 4 {
        for x in W / 2 - 4..W / 2 + 4 {
            let at = (y * W + x) as usize * 4;
            for (c, total) in sum.iter_mut().enumerate() {
                *total += image.rgba[at + c] / 64.;
            }
        }
    }
    sum
}

/// The scene rendered by Cycles and by 3Delight: the middle's colour in
/// each, or `None` when either isn't here.
fn both(
    tag: &str,
    scene: &operandi_core::Scene,
    world: Option<Vec<EnvironmentLayer>>,
) -> Option<([f32; 3], [f32; 3])> {
    both_from(0., tag, scene, world)
}

/// `both`, seen from `degrees` to the side.
fn both_from(
    degrees: f64,
    tag: &str,
    scene: &operandi_core::Scene,
    world: Option<Vec<EnvironmentLayer>>,
) -> Option<([f32; 3], [f32; 3])> {
    let kits = kit_with_3delight()?;
    let _turn = one_render_at_a_time();
    let out = temp(tag);
    let renderer = delight(&kits, &out.join("caches"));
    let found = against_cycles(&renderer, tag, scene, world, view_from(degrees));
    let _ = std::fs::remove_dir_all(&out);
    found
}

/// The middle's colour in Cycles and in `renderer`; `None` without Cycles.
pub(super) fn against_cycles(
    renderer: &operandi_core::kit_render::KitRenderer,
    tag: &str,
    scene: &operandi_core::Scene,
    world: Option<Vec<EnvironmentLayer>>,
    view: View,
) -> Option<([f32; 3], [f32; 3])> {
    let meshes = scene_meshes(scene).unwrap();
    let mut settings = final_settings(scene, W, H, view, &[]);
    if let Some(world) = world {
        settings.world = world;
    }
    settings.dome = [0.; 3];
    settings.samples = 64;
    settings.denoise = false;
    let cycles = match render(&meshes, &settings) {
        Ok(image) => middle(&image),
        Err(e) => {
            eprintln!("skipped: Cycles isn't built in ({e})");
            return None;
        }
    };
    let mut renderer = renderer.clone();
    renderer
        .env
        .push(("OPERANDI_HYDRA_DUMP_USDA".into(), "1".into()));
    let names = vec!["combined".to_owned()];
    let prepared = snapshot::prepare(scene, &meshes, &settings, &names);
    let control = RenderControl::default();
    let started = std::time::Instant::now();
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    let other = middle(&image);
    eprintln!(
        "{tag}: cycles {cycles:?} {} {other:?} ({:.1} s)",
        renderer.id,
        started.elapsed().as_secs_f64()
    );
    if std::env::var_os("OPERANDI_KEEP_USDA").is_some() {
        let _ = std::fs::copy(
            renderer.cache_dir.join("last-scene.usda"),
            std::env::temp_dir().join(format!("{}-{tag}.usda", renderer.id)),
        );
    }
    Some((cycles, other))
}

/// Each channel within `tolerance` (a fraction) of Cycles'.
pub(super) fn assert_matches(tag: &str, cycles: [f32; 3], other: [f32; 3], tolerance: f32) {
    for c in 0..3 {
        let allowed = tolerance * cycles[c].max(0.02);
        assert!(
            (other[c] - cycles[c]).abs() <= allowed,
            "{tag}: {other:?} isn't within {tolerance} of Cycles {cycles:?}"
        );
    }
}

/// How far 3Delight's diffuse part may stray from Cycles'. Measured
/// 2026-12-01 (3Delight 2.9.220): 4% under the environment, 14% under
/// point and area lights, 20% under a distant light. Most of that was
/// 3Delight's gloss reflecting everything, before the helper's
/// `delight_material` gave it its share. Wrong light units (π, normalisation) or an undecoded
/// sRGB map are 2-3x off, far outside this.
const TOLERANCE: f32 = 0.25;

/// The diffuse part of a scene's colour in Cycles and 3Delight: the
/// scene with its base colour less the same scene with a black one.
/// The gloss adds the same amount to both renders, so the difference
/// compares light intensities and colour spaces with Cycles;
/// `a_dielectric_reflects_only_its_fresnel_share` compares the gloss.
fn diffuse_part(
    tag: &str,
    scene: impl Fn(bool) -> operandi_core::Scene,
    world: fn() -> Vec<EnvironmentLayer>,
) -> Option<([f32; 3], [f32; 3])> {
    let (c, d) = both(tag, &scene(true), Some(world()))?;
    let (c0, d0) = both(&format!("{tag}-black"), &scene(false), Some(world()))?;
    let minus = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    Some((minus(c, c0), minus(d, d0)))
}

pub(super) fn white_world() -> Vec<EnvironmentLayer> {
    vec![EnvironmentLayer::flat([1., 1., 1.], 1.0)]
}

pub(super) fn no_world() -> Vec<EnvironmentLayer> {
    Vec::new()
}

/// The grey (or black) plane lit by one light of `kind` at `position`,
/// pointing down −Z (at the plane).
fn lit_by(kind: LightKind, position: DVec3, grey: bool) -> operandi_core::Scene {
    let mut e = facing_plane(if grey { [0.5; 3] } else { [0.; 3] });
    e.scene
        .add_light(
            LightSettings::new(kind),
            Transform {
                translation: position,
                ..Default::default()
            },
        )
        .unwrap();
    e.scene
}

#[test]
fn a_grey_plane_under_a_white_environment_matches_cycles() {
    let plane = |grey| facing_plane(if grey { [0.5; 3] } else { [0.; 3] }).scene;
    let Some((c, d)) = diffuse_part("env", plane, white_world) else {
        return;
    };
    assert_matches("environment", c, d, TOLERANCE);
}

#[test]
fn a_grey_plane_under_a_distant_light_matches_cycles() {
    let scene = |grey| lit_by(LightKind::Directional, DVec3::new(0., 0., 3.), grey);
    let Some((c, d)) = diffuse_part("distant", scene, no_world) else {
        return;
    };
    assert_matches("distant light", c, d, TOLERANCE);
}

#[test]
fn a_grey_plane_under_a_point_light_matches_cycles() {
    let scene = |grey| lit_by(LightKind::Point, DVec3::new(0., 0., 2.), grey);
    let Some((c, d)) = diffuse_part("point", scene, no_world) else {
        return;
    };
    assert_matches("point light", c, d, TOLERANCE);
}

#[test]
fn a_grey_plane_under_an_area_light_matches_cycles() {
    let scene = |grey| lit_by(LightKind::Area, DVec3::new(0., 0., 2.), grey);
    let Some((c, d)) = diffuse_part("area", scene, no_world) else {
        return;
    };
    assert_matches("area light", c, d, TOLERANCE);
}

/// An sRGB colour map is decoded to linear before it shades (the
/// biplane's material: colour map, occlusion multiplied over it, data
/// maps): 3Delight's colour matches Cycles' under a white environment.
#[test]
fn an_srgb_colour_map_matches_cycles() {
    let dir = temp("srgb-maps");
    let scene = |orange: bool| {
        let mut e = facing_plane([0.5; 3]);
        let rgb = if orange { [200, 100, 50] } else { [0; 3] };
        let maps = dir.join(if orange { "orange" } else { "black" });
        super::snapshot_tests::usdz_style_maps(&mut e, &maps, rgb);
        e.evaluated(operandi_core::evaluate::Purpose::Final)
            .into_owned()
    };
    let found = diffuse_part("srgb", scene, white_world);
    let _ = std::fs::remove_dir_all(&dir);
    let Some((c, d)) = found else {
        return;
    };
    assert_matches("sRGB colour map", c, d, TOLERANCE);
}

/// No lights and no environment: black in both. HydraNSI lights a scene
/// that has no lights with a camera headlight; the helper turns it off
/// for Operandi's renders.
#[test]
fn an_unlit_plane_is_black() {
    let e = facing_plane([0.5; 3]);
    let Some((c, d)) = both("dark", &e.scene, Some(Vec::new())) else {
        return;
    };
    assert!(
        c.iter().chain(&d).all(|v| v.abs() < 0.01),
        "cycles {c:?} 3delight {d:?}"
    );
}

/// `facing_plane` with its material changed by `change`.
pub(super) fn plane_of(
    change: impl Fn(&mut operandi_core::shader_tree::MaterialChannels),
) -> Editor {
    let mut e = facing_plane([0.; 3]);
    for n in &mut e.scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut n.kind {
            change(m);
        }
    }
    e
}

/// A black dielectric under a white environment reflects only its
/// Fresnel share. On its own 3Delight 2.9.223 reflects everything; the
/// helper's `delight_material` gives it the share.
#[test]
fn a_dielectric_reflects_only_its_fresnel_share() {
    let e = facing_plane([0.; 3]);
    let Some((c, d)) = both("fresnel", &e.scene, Some(white_world())) else {
        return;
    };
    assert_matches("black dielectric", c, d, 0.25);
}

/// The share grows towards the outline: seen from 75 degrees to the side a
/// black dielectric reflects several times what it does straight on.
#[test]
fn a_dielectric_reflects_more_from_the_side() {
    // A smooth surface reflects more from there than a rough one.
    for roughness in [0.4, 0.15] {
        let e = plane_of(|m| {
            m.diffuse_color = [0.; 3];
            m.roughness = roughness;
        });
        let Some((c, d)) = both_from(75., "side", &e.scene, Some(white_world())) else {
            return;
        };
        let what = format!("black dielectric of roughness {roughness} from the side");
        assert_matches(&what, c, d, TOLERANCE);
    }
}

/// A metal reflects its own colour. On its own 3Delight 2.9.223 draws
/// every metal white (`delight_material`).
#[test]
fn a_metal_keeps_its_colour() {
    let e = plane_of(|m| {
        m.diffuse_color = [0.8, 0.4, 0.1];
        m.metallic = 1.0;
    });
    let Some((c, d)) = both("metal", &e.scene, Some(white_world())) else {
        return;
    };
    assert_matches("metal", c, d, TOLERANCE);
}

/// A normal map leans along the UVs, the same on both triangles of a
/// face. On its own 3Delight 2.9.223 leans it along each triangle's edges
/// (`add_uv_frame`).
#[test]
fn a_normal_map_leans_along_the_uvs() {
    let dir = temp("lean");
    std::fs::create_dir_all(&dir).unwrap();
    // To the right, to the left, up and down, by 17 degrees. Cycles shades
    // steep leans darker than the other renderers do (at 72 degrees Storm is
    // a quarter brighter, Arnold and 3Delight 40%), so those say nothing
    // about the direction.
    for (i, lean) in [
        [166, 128, 249],
        [90, 128, 249],
        [128, 166, 249],
        [128, 90, 249],
    ]
    .into_iter()
    .enumerate()
    {
        let picture = dir.join(format!("lean-{i}.png"));
        image::RgbImage::from_pixel(4, 4, image::Rgb(lean))
            .save(&picture)
            .unwrap();
        let mut e = super::kit_renderer_hydra_tests::normal_mapped_cube(Some(&picture));
        for n in &mut e.scene.shader_tree.nodes {
            if let NodeKind::Material(m) = &mut n.kind {
                m.specular_amount = 0.;
            }
        }
        let scene = e
            .evaluated(operandi_core::evaluate::Purpose::Final)
            .into_owned();
        let Some((c, d)) = both(&format!("lean-{i}"), &scene, Some(no_world())) else {
            break;
        };
        assert_matches(&format!("lean {lean:?}"), c, d, TOLERANCE);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A clear coat adds its own share only (`delight_material`).
#[test]
fn a_clear_coat_reflects_only_its_share() {
    let e = plane_of(|m| {
        m.diffuse_color = [0.5, 0.2, 0.05];
        m.clearcoat_amount = 1.0;
    });
    let Some((c, d)) = both("coat", &e.scene, Some(white_world())) else {
        return;
    };
    assert_matches("clear coat", c, d, TOLERANCE);
}

/// Noise: the RMS difference between each middle pixel and the mean of
/// its four neighbours, over the middle half of a picture of a plane
/// whose shading changes slowly.
fn noise(image: &Image, w: u32, h: u32) -> f32 {
    let at = |x: u32, y: u32, c: usize| image.rgba[((y * w + x) * 4) as usize + c];
    let (mut sum, mut n) = (0f64, 0f64);
    for y in h / 4..3 * h / 4 {
        for x in w / 4..3 * w / 4 {
            for c in 0..3 {
                let around =
                    (at(x - 1, y, c) + at(x + 1, y, c) + at(x, y - 1, c) + at(x, y + 1, c)) / 4.;
                sum += f64::from(at(x, y, c) - around).powi(2);
                n += 1.;
            }
        }
    }
    (sum / n).sqrt() as f32
}

/// Probe for the Samples mapping: noise and time of Cycles at
/// `OPERANDI_PROBE_SAMPLES` (64) and of 3Delight at each
/// `pixel,shading` pair in `OPERANDI_PROBE_NSI` (e.g. "8,64 4,64").
#[test]
#[ignore = "probe: prints noise and render times"]
fn probe_3delight_sampling() {
    let Some(kits) = kit_with_3delight() else {
        return;
    };
    const PW: u32 = 400;
    const PH: u32 = 400;
    let samples: u32 = std::env::var("OPERANDI_PROBE_SAMPLES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(64);
    let mut e = facing_plane([0.5; 3]);
    e.scene
        .add_light(
            LightSettings::new(LightKind::Area),
            Transform {
                translation: DVec3::new(1., 1., 2.),
                ..Default::default()
            },
        )
        .unwrap();
    let meshes = scene_meshes(&e.scene).unwrap();
    let mut settings = final_settings(&e.scene, PW, PH, view_from(0.), &[]);
    settings.world = vec![EnvironmentLayer::flat([0.3, 0.3, 0.3], 1.0)];
    settings.dome = [0.; 3];
    settings.samples = samples;
    settings.denoise = false;
    settings.gpu = false;
    let started = std::time::Instant::now();
    let image = render(&meshes, &settings).unwrap();
    eprintln!(
        "cycles cpu {samples}: noise {:.4} ({:.2} s)",
        noise(&image, PW, PH),
        started.elapsed().as_secs_f64()
    );
    let _turn = one_render_at_a_time();
    let pairs = std::env::var("OPERANDI_PROBE_NSI").unwrap_or_else(|_| "8,64".into());
    for pair in pairs.split_whitespace() {
        let (p, s) = pair.split_once(',').unwrap();
        let mut scene = e.scene.clone();
        scene.render.renderer = "hydra.nsi".into();
        let values = scene
            .render
            .renderer_settings
            .entry("hydra.nsi".into())
            .or_default();
        values.insert(
            "nsi:global:pixelsamples".into(),
            operandi_core::render_settings::SettingValue::Int(p.parse().unwrap()),
        );
        values.insert(
            "nsi:global:shadingsamples".into(),
            operandi_core::render_settings::SettingValue::Int(s.parse().unwrap()),
        );
        values.insert(
            "nsi:global:denoiseipr".into(),
            operandi_core::render_settings::SettingValue::Bool(false),
        );
        let out = temp("probe");
        let renderer = delight(&kits, &out.join("caches"));
        let names = vec!["combined".to_owned()];
        let prepared = snapshot::prepare(&scene, &meshes, &settings, &names);
        let started = std::time::Instant::now();
        let image = kit_renderer::render(
            &renderer,
            prepared,
            &meshes,
            &settings,
            None,
            &RenderControl::default(),
        )
        .unwrap();
        eprintln!(
            "3delight {p},{s}: noise {:.4} ({:.2} s)",
            noise(&image, PW, PH),
            started.elapsed().as_secs_f64()
        );
        let _ = std::fs::remove_dir_all(&out);
    }
}

/// Operandi's Samples reach 3Delight as its shading samples (and Denoise
/// as its denoiser): a picture at 4 samples is far noisier than one at
/// 64. Before, 3Delight always rendered with HydraNSI's own 64.
#[test]
fn samples_set_3delight_s_shading_samples() {
    let Some(kits) = kit_with_3delight() else {
        return;
    };
    const SW: u32 = 96;
    const SH: u32 = 96;
    let mut e = facing_plane([0.5; 3]);
    e.scene
        .add_light(
            LightSettings::new(LightKind::Area),
            Transform {
                translation: DVec3::new(1., 1., 2.),
                ..Default::default()
            },
        )
        .unwrap();
    let meshes = scene_meshes(&e.scene).unwrap();
    let _turn = one_render_at_a_time();
    let at = |samples: u32| {
        let mut settings = final_settings(&e.scene, SW, SH, view_from(0.), &[]);
        settings.world = Vec::new();
        settings.samples = samples;
        settings.denoise = false;
        let out = temp(&format!("samples-{samples}"));
        let renderer = delight(&kits, &out.join("caches"));
        let names = vec!["combined".to_owned()];
        let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
        let image = kit_renderer::render(
            &renderer,
            prepared,
            &meshes,
            &settings,
            None,
            &RenderControl::default(),
        )
        .unwrap();
        let _ = std::fs::remove_dir_all(&out);
        noise(&image, SW, SH)
    };
    let (few, many) = (at(4), at(64));
    // 16x the samples is 4x less noise; allow for chance.
    assert!(few > 2.5 * many, "noise at 4 samples {few}, at 64 {many}");
}
