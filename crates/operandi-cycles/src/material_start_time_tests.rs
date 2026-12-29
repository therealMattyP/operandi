//! How long a big material takes to start: the time to a small first
//! picture in Storm (which builds a graphics card program per material) and
//! in Cycles, for materials with more and more picture layers. A
//! measurement, not a check, so it only runs when asked:
//!
//!     cargo test --release -p operandi-cycles --features cycles --lib -- \
//!         --ignored --nocapture --test-threads=1 material_start_time
//!
//! PLAIN marks a picture drawn without its layers. The Hydra helper draws
//! a material with very many pictures simplified, which is marked too;
//! `OPERANDI_HYDRA_MATERIALX_IMAGES=1` makes it try the full one.
//!
//! Graphics drivers keep the programs they built, so only a computer's
//! first run shows the full time; "again" is with them kept. On Linux with
//! Mesa, `MESA_SHADER_CACHE_DISABLE=true` makes every run a first one.
use super::kit_renderer_hydra_tests::{built_kit, lit_cube, storm, temp, view};
use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::scene::Scene;
use operandi_core::shader_tree::{BlendMode, NewLayer, NodeKind, ShaderTreeEdit, TextureEffect};
use operandi_core::{Command, Editor};
use std::path::Path;
use std::time::Instant;

/// Picture layers in each measured material. The plain material (0) is
/// what starting the renderer costs by itself.
const LAYERS: [usize; 5] = [0, 5, 10, 20, 40];
/// Other layer counts to measure instead: `OPERANDI_START_LAYERS=60,61`.
const LAYERS_VARIABLE: &str = "OPERANDI_START_LAYERS";
const SIZE: u32 = 128;
const PICTURE_SIZE: u32 = 256;

fn layer_counts() -> Vec<usize> {
    match std::env::var(LAYERS_VARIABLE) {
        Ok(list) => list.split(',').map(|n| n.trim().parse().unwrap()).collect(),
        Err(_) => LAYERS.to_vec(),
    }
}

/// The lit cube with `layers` pictures over its material, at part strength
/// and spread over the usual channels, each its own file.
fn layered(folder: &Path, layers: usize) -> Scene {
    let mut e = lit_cube();
    let mut mesh = (*e.scene.active_mut().unwrap().mesh).clone();
    for f in &mut mesh.faces {
        let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        f.uv = Some(corners.map(glam::DVec2::from_array).to_vec());
    }
    e.scene.active_mut().unwrap().mesh = mesh.into();
    for k in 0..layers {
        let path = folder.join(format!("{k}.png"));
        image::RgbImage::from_fn(PICTURE_SIZE, PICTURE_SIZE, |x, y| {
            image::Rgb([x as u8, y as u8, (x + y + k as u32 * 9) as u8])
        })
        .save(&path)
        .unwrap();
        add_picture(&mut e, &path, k);
    }
    e.evaluated(Purpose::Final).into_owned()
}

/// Adds picture layer number `k`, on top.
fn add_picture(e: &mut Editor, path: &Path, k: usize) {
    use TextureEffect as T;
    let effects = [
        T::DiffuseColor,
        T::Roughness,
        T::Metallic,
        T::SpecularAmount,
        T::ClearcoatAmount,
    ];
    let blends = [BlendMode::Normal, BlendMode::Multiply, BlendMode::Screen];
    let tree = &e.scene.shader_tree;
    let base = tree.nodes.iter().find(|n| n.name == "Base Material");
    let below = base.unwrap().id;
    let layer = tree.next_id;
    let edits = [
        ShaderTreeEdit::Add {
            layer: NewLayer::ImageMap,
            selected: Some(below),
        },
        ShaderTreeEdit::SetImage {
            node: layer,
            image: Some((
                path.to_string_lossy().into_owned(),
                PICTURE_SIZE,
                PICTURE_SIZE,
            )),
        },
    ];
    for edit in edits {
        e.dispatch(Command::ShaderTree(edit)).unwrap();
    }
    let mut node = e.scene.shader_tree.get(layer).unwrap().clone();
    node.layer.opacity = 0.5;
    node.layer.blend = blends[k / effects.len() % blends.len()];
    let NodeKind::Texture(t) = &mut node.kind else {
        panic!("an image map")
    };
    t.effect = effects[k % effects.len()];
    e.scene.shader_tree.replace(node).unwrap();
}

/// The seconds `f` takes to draw. The pictures are colourful and the cube
/// under them is grey, so with `pictures` a grey result is marked: a
/// renderer that gave up on the material takes no meaningful time.
fn drawing(pictures: bool, f: impl FnOnce() -> Image) -> String {
    let start = Instant::now();
    let drawn = f();
    let took = start.elapsed().as_secs_f64();
    let colourful = drawn.rgba.chunks(4).any(|p| (p[0] - p[1]).abs() > 0.02);
    let failed = pictures && !colourful;
    format!("{took:.2}{}", if failed { " PLAIN" } else { "" })
}

fn seconds(f: impl FnOnce()) -> f64 {
    let start = Instant::now();
    f();
    start.elapsed().as_secs_f64()
}

#[test]
#[ignore = "a measurement: run it by name"]
fn material_start_time_storm() {
    let Some(kits) = built_kit() else { return };
    let dir = temp("start-time");
    let renderer = storm(&kits, &dir.join("caches"));
    println!("Storm, seconds to a first {SIZE} x {SIZE} picture");
    println!("layers  convert  simplified           full     full again");
    for layers in layer_counts() {
        let scene = layered(&dir, layers);
        let meshes = scene_meshes(&scene).unwrap();
        let settings = final_settings(&scene, SIZE, SIZE, view(), &[]);
        let prepare = || snapshot::prepare(&scene, &meshes, &settings, &["combined".into()]);
        let mut prepared = None;
        let convert = seconds(|| prepared = Some(prepare()));
        let sent = prepared.unwrap().snapshot.materials;
        let whole = sent.iter().any(|m| m.network.is_some());
        assert!(whole || layers == 0, "sent simplified: {sent:?}");
        let draw = |whole: bool| {
            let mut prepared = prepare();
            for m in prepared.snapshot.materials.iter_mut().filter(|_| !whole) {
                m.network = None;
            }
            let control = RenderControl::default();
            drawing(whole && layers > 0, || {
                kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control)
                    .unwrap()
            })
        };
        let (simplified, full, again) = (draw(false), draw(true), draw(true));
        println!("{layers:6}  {convert:7.3}  {simplified:>10}  {full:>13}  {again:>13}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "cycles")]
#[ignore = "a measurement: run it by name"]
fn material_start_time_cycles() {
    let dir = temp("start-time-cycles");
    println!("Cycles, seconds to a first {SIZE} x {SIZE} picture of one sample");
    println!("layers  convert          first          again");
    for layers in layer_counts() {
        let scene = layered(&dir, layers);
        let mut meshes = Vec::new();
        let convert = seconds(|| meshes = scene_meshes(&scene).unwrap());
        let mut settings = final_settings(&scene, SIZE, SIZE, view(), &[]);
        settings.samples = 1;
        let draw = || drawing(layers > 0, || render(&meshes, &settings).unwrap());
        let (first, again) = (draw(), draw());
        println!("{layers:6}  {convert:7.3}  {first:>13}  {again:>13}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
