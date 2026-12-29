//! Builds an original test scene for Section Cuts and renders it with
//! Cycles once per case, without a window. Each case is also saved as an
//! .opscene to open in the app.
//!
//!     cargo run --profile qa -p operandi-cycles --features cycles \
//!         --example section_cut_scenes -- <out-dir> [samples] [--no-denoise] [case...]
//!
//! The scene: a ground slab, a wall with a pipe through it, a block with a
//! small block wholly inside, a turned block, a sphere, a sky and one light.
use glam::{DVec2, DVec3};
use operandi_core::camera_light::{LightSettings, look_at_rotation, new_scene_camera_settings};
use operandi_core::ellipsoid::{EllipsoidParameters, ellipsoid_geometry};
use operandi_core::shader_tree::{
    GroupMask, ItemMask, MaterialChannels, NewLayer, NodeId, NodeKind,
};
use operandi_core::{Editor, Face, Mesh, Result, Transform};
use operandi_cycles::{final_settings, render, scene_camera_view, scene_meshes, separate_overlaps};
use std::path::Path;
use std::time::Instant;

const FRAME: [u32; 2] = [1280, 720];
const PIPE_SIDES: u32 = 48;

/// What is cut, and how.
#[derive(Clone, Copy, PartialEq)]
enum Case {
    NoCut,
    OneCut,
    TwoCuts,
    WhiteCutFaces,
    ClipEnableOff,
    /// How people will often place it: the box ends exactly on the slab's
    /// top and goes exactly through the middle of the shapes.
    Flush,
}

const CASES: [(&str, Case); 6] = [
    ("a-no-cut", Case::NoCut),
    ("b-one-cut", Case::OneCut),
    ("c-two-cuts", Case::TwoCuts),
    ("d-white-cut-faces", Case::WhiteCutFaces),
    ("e-clip-enable-off", Case::ClipEnableOff),
    ("f-flush", Case::Flush),
];

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = (args.iter().map(String::as_str))
        .filter(|a| !a.starts_with("--"))
        .collect();
    let Some((out, rest)) = words.split_first() else {
        return Err("usage: section_cut_scenes <out-dir> [samples] [case...]".into());
    };
    let samples: u32 = rest.iter().find_map(|s| s.parse().ok()).unwrap_or(512);
    let denoise = !args.iter().any(|a| a == "--no-denoise");
    let names: Vec<&str> = (rest.iter().copied())
        .filter(|w| w.parse::<u32>().is_err())
        .collect();
    let out = Path::new(out);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;

    // The first render may compile the GPU's programs: not in the times.
    let start = Instant::now();
    picture(&scene(Case::NoCut)?, 1, false, None)?;
    println!("warm-up {:.1} s", start.elapsed().as_secs_f64());
    for (name, case) in CASES {
        if !names.is_empty() && !names.iter().any(|n| name.starts_with(n)) {
            continue;
        }
        let e = scene(case)?;
        operandi_core::persistence::save(&out.join(format!("{name}.opscene")), &e.scene)?;
        let png = out.join(format!("{name}.png"));
        println!("{name}: {}", picture(&e, samples, denoise, Some(&png))?);
    }
    Ok(())
}

/// Renders as F9 does, through the scene's camera; returns the timings.
fn picture(e: &Editor, samples: u32, denoise: bool, to: Option<&Path>) -> Result<String> {
    let start = Instant::now();
    let mut meshes = scene_meshes(&e.scene)?;
    let cutting = start.elapsed().as_secs_f64();
    // The app's renders do this in `PreparedMeshes`.
    let overlapping = separate_overlaps(&mut meshes);
    let [w, h] = FRAME;
    let view = scene_camera_view(&e.scene, f64::from(w) / f64::from(h)).ok_or("no camera")?;
    let mut settings = final_settings(&e.scene, w, h, view, &[]);
    settings.samples = samples;
    settings.denoise = denoise;
    let start = Instant::now();
    let image = render(&meshes, &settings)?;
    let rendering = start.elapsed().as_secs_f64();
    if let Some(to) = to {
        image::save_buffer(
            to,
            &image.to_srgb8(),
            image.width,
            image.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    }
    let triangles: usize = meshes.iter().map(|m| m.triangles.len()).sum();
    Ok(format!(
        "render {rendering:.2} s, meshes {:.2} ms, {} meshes, {triangles} triangles ({overlapping} overlapped), {} samples, {}{}",
        cutting * 1000.,
        meshes.len(),
        image.samples,
        image.device,
        if image.denoised { ", denoised" } else { "" },
    ))
}

fn scene(case: Case) -> Result<Editor> {
    let mut e = Editor::default();
    let at = DVec3::new;
    light_and_camera(&mut e)?;
    let block = |low: DVec3, high: DVec3| Mesh::box_mesh((low + high) / 2., high - low, 0);

    let slab = block(at(-5., -0.3, -3.), at(5., 0., 3.))?;
    object(&mut e, "Slab", slab, [0.42, 0.40, 0.37])?;
    let wall = block(at(-2.7, 0., -1.4), at(-2.1, 2.2, 1.4))?;
    object(&mut e, "Wall", wall, [0.75, 0.62, 0.45])?;
    let through = pipe(-3.6, -1.3, DVec2::new(1.2, 0.), 0.38, 0.24);
    object(&mut e, "Pipe", through, [0.10, 0.45, 0.50])?;
    let outer = block(at(-0.9, 0., -0.9), at(0.9, 1.8, 0.9))?;
    object(&mut e, "Outer Block", outer, [0.10, 0.22, 0.65])?;
    let inner = block(at(-0.45, 0.5, -0.45), at(0.35, 1.2, 0.45))?;
    object(&mut e, "Inner Block", inner, [0.90, 0.60, 0.05])?;
    let turned = block(DVec3::splat(-0.6), DVec3::splat(0.6))?;
    let (turned, turned_material) = object(&mut e, "Turned Block", turned, [0.12, 0.45, 0.13])?;
    e.scene.item_mut(turned).ok_or("no block")?.transform = Transform {
        translation: at(2.0, 0.6, 0.),
        rotation: at(0., 0.35, 0.),
        ..Default::default()
    };
    let mut ball = ellipsoid_geometry(&EllipsoidParameters {
        position: at(3.75, 0.75, 0.),
        radius: DVec3::splat(0.75),
        sides: 64,
        segments: 32,
        ..Default::default()
    })?;
    for face in ball.faces.iter_mut() {
        face.smooth = true;
    }
    object(&mut e, "Ball", ball, [0.65, 0.07, 0.06])?;

    // The front half of everything, and part of the slab under it.
    let (low, high) = (at(-3.1, -0.15, 0.05), at(5.5, 3., 3.5));
    match case {
        Case::NoCut => {}
        Case::OneCut => {
            cutter(&mut e, low, high, 0.)?;
        }
        Case::TwoCuts => {
            // They overlap in the Outer Block, end on the same floor and go
            // to different depths; the second is turned.
            cutter(&mut e, low, at(0.4, 3., 3.5), 0.)?;
            cutter(&mut e, at(-0.2, -0.15, -0.3), at(6., 2.5, 4.), 0.12)?;
        }
        Case::WhiteCutFaces => {
            let id = cutter(&mut e, low, high, 0.)?;
            material(&mut e, id, |m| {
                m.diffuse_amount = 0.;
                m.specular_amount = 0.;
                m.luminous_intensity = 1.;
                m.luminous_color = [1.; 3];
            })?;
        }
        Case::ClipEnableOff => {
            cutter(&mut e, low, high, 0.)?;
            for node in e.scene.shader_tree.nodes.iter_mut() {
                if node.id == turned_material
                    && let NodeKind::Material(m) = &mut node.kind
                {
                    m.more.clip_enable = false;
                }
            }
        }
        Case::Flush => {
            cutter(&mut e, at(-3.1, 0., 0.), high, 0.)?;
        }
    }
    Ok(e)
}

fn light_and_camera(e: &mut Editor) -> Result<()> {
    let aimed = |eye: DVec3, target: DVec3| Transform {
        translation: eye,
        rotation: look_at_rotation(eye, target),
        ..Default::default()
    };
    let eye = DVec3::new(3.6, 4.6, 9.4);
    let target = DVec3::new(0.2, 0.55, 0.);
    let camera = (e.scene).add_camera(new_scene_camera_settings(), aimed(eye, target))?;
    e.scene.set_render_camera(camera)?;
    let sun = LightSettings {
        intensity: 2.6,
        color: [1., 0.96, 0.9],
        ..Default::default()
    };
    (e.scene).add_light(sun, aimed(DVec3::new(3., 8., 6.), DVec3::ZERO))?;
    let sky = e.scene.add_environment()?;
    let sky = (e.scene.item_mut(sky))
        .and_then(|i| i.environment.as_mut())
        .ok_or("no sky")?;
    let colors = &mut sky.material.settings;
    colors.zenith = [0.30, 0.42, 0.62];
    colors.sky = [0.55, 0.62, 0.70];
    colors.ground = [0.30, 0.29, 0.28];
    colors.nadir = [0.20, 0.19, 0.18];
    Ok(())
}

/// Adds a mesh in a plain color; returns the item's and its material's ids.
fn object(e: &mut Editor, name: &str, mesh: Mesh, color: [f64; 3]) -> Result<(u64, NodeId)> {
    e.scene.new_mesh()?;
    let item = e.scene.active_mut().ok_or("no mesh")?;
    item.name = name.into();
    item.mesh = mesh.into();
    let id = item.id;
    Ok((id, material(e, id, |m| m.diffuse_color = color)?))
}

/// A group for one item with a Material in it, as the guide page says.
fn material(e: &mut Editor, item: u64, set: impl Fn(&mut MaterialChannels)) -> Result<NodeId> {
    let tree = &mut e.scene.shader_tree;
    let group = tree.add(NewLayer::Group, None)?;
    let material = tree.add(NewLayer::Material, Some(group))?;
    for node in tree.nodes.iter_mut() {
        if node.id == group {
            node.kind = NodeKind::Group(GroupMask {
                item: ItemMask::Item(item),
                ..Default::default()
            });
        } else if node.id == material
            && let NodeKind::Material(m) = &mut node.kind
        {
            set(m);
        }
    }
    Ok(material)
}

/// Adds a Section Cut with the app's own command and places its box from
/// `low` to `high`, turned about its middle by `turn` radians round Y.
fn cutter(e: &mut Editor, low: DVec3, high: DVec3, turn: f64) -> Result<u64> {
    operandi_core::command_line::run_line(e, "item.create section.cut")
        .ok_or("item.create isn't a headless command")??;
    let id = e.scene.selection.item.ok_or("no Section Cut")?;
    // Radius 0.5 makes the box 1 m wide before its scale.
    e.scene.item_mut(id).ok_or("no Section Cut")?.transform = Transform {
        translation: (low + high) / 2.,
        rotation: DVec3::new(0., turn, 0.),
        scale: high - low,
        ..Default::default()
    };
    Ok(id)
}

/// A closed pipe with a hole, along X from `from` to `to`; `middle` is its
/// Y and Z.
fn pipe(from: f64, to: f64, middle: DVec2, outside: f64, inside: f64) -> Mesh {
    let n = PIPE_SIDES;
    let mut mesh = Mesh::default();
    // Rings: outside and inside at `from`, then at `to`.
    for x in [from, to] {
        for radius in [outside, inside] {
            for k in 0..n {
                let angle = f64::from(k) / f64::from(n) * std::f64::consts::TAU;
                let ring = middle + radius * DVec2::from_angle(angle);
                mesh.vertices.push(DVec3::new(x, ring.x, ring.y));
            }
        }
    }
    let mut quad = |vertices: [u32; 4], smooth: bool| {
        mesh.faces.push(Face {
            vertices: vertices.to_vec(),
            uv: None,
            material: operandi_core::material::DEFAULT_MATERIAL.into(),
            smooth,
            part: None,
            material_label: None,
        });
    };
    for k in 0..n {
        let next = (k + 1) % n;
        let at = |ring: u32, k: u32| ring * n + k;
        quad([at(0, k), at(0, next), at(2, next), at(2, k)], true);
        quad([at(1, k), at(3, k), at(3, next), at(1, next)], true);
        quad([at(0, k), at(1, k), at(1, next), at(0, next)], false);
        quad([at(2, k), at(2, next), at(3, next), at(3, k)], false);
    }
    mesh
}
