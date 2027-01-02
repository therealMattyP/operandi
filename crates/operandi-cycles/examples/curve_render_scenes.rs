//! Builds original test scenes for Render Curves and renders them with
//! Cycles, without a window. Each is also saved as an .opscene to open in
//! the app.
//!
//!     cargo run --profile qa -p operandi-cycles --features cycles \
//!         --example curve_render_scenes -- <out-dir> [samples] [case...]
use glam::DVec3;
use operandi_core::camera_light::{LightSettings, look_at_rotation, new_scene_camera_settings};
use operandi_core::curve_render::{CurveRender, CurveUnits};
use operandi_core::shader_tree::{GroupMask, ItemMask, NewLayer, NodeKind};
use operandi_core::{CurveKind, Editor, Face, Mesh, PolygonRepresentation, Result, Transform};
use operandi_cycles::{final_settings, render, scene_camera_view, scene_meshes};
use std::f64::consts::TAU;
use std::path::Path;

const FRAME: [u32; 2] = [1280, 720];
const SMOOTH: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

type Fill = fn(&mut Editor) -> Result<()>;
const CASES: [(&str, Fill); 4] = [
    ("a-off", |e| shapes(e, false)),
    ("b-on", |e| shapes(e, true)),
    ("c-section-cut", cut),
    ("d-pixels", pixels),
];

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((out, rest)) = args.split_first() else {
        return Err("usage: curve_render_scenes <out-dir> [samples] [case...]".into());
    };
    let samples: u32 = rest.iter().find_map(|s| s.parse().ok()).unwrap_or(256);
    let names: Vec<&String> = (rest.iter())
        .filter(|w| w.parse::<u32>().is_err())
        .collect();
    let out = Path::new(out);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    for (name, fill) in CASES {
        if !names.is_empty() && !names.iter().any(|n| name.starts_with(n.as_str())) {
            continue;
        }
        let mut e = Editor::default();
        light_and_camera(&mut e)?;
        fill(&mut e)?;
        operandi_core::persistence::save(&out.join(format!("{name}.opscene")), &e.scene)?;
        picture(&e, samples, &out.join(format!("{name}.png")))?;
    }
    Ok(())
}

/// Renders as F9 does, through the scene's camera.
fn picture(e: &Editor, samples: u32, to: &Path) -> Result<()> {
    let meshes = scene_meshes(&e.scene)?;
    let [w, h] = FRAME;
    let view = scene_camera_view(&e.scene, f64::from(w) / f64::from(h)).ok_or("no camera")?;
    let mut settings = final_settings(&e.scene, w, h, view, &[]);
    settings.samples = samples;
    let image = render(&meshes, &settings)?;
    let triangles: usize = meshes.iter().map(|m| m.triangles.len()).sum();
    println!("{}: {triangles} triangles", to.display());
    let (rgba, kind) = (image.to_srgb8(), image::ExtendedColorType::Rgba8);
    image::save_buffer(to, &rgba, image.width, image.height, kind).map_err(|e| e.to_string())
}

/// One of everything: round and flat-sided, open, closed, half drawn.
fn shapes(e: &mut Editor, enable: bool) -> Result<()> {
    ground(e)?;
    let look = |change: fn(&mut CurveRender)| {
        let mut look = CurveRender {
            enable,
            radius: 0.07,
            ..Default::default()
        };
        change(&mut look);
        look
    };
    let at = DVec3::new;
    let copper = [0.75, 0.30, 0.12];
    curve(
        e,
        &spring(at(-3.6, 0.1, 0.)),
        SMOOTH,
        false,
        copper,
        look(|_| {}),
    )?;
    let half = look(|l| l.end = 0.5);
    curve(e, &spring(at(-1.9, 0.1, 0.)), SMOOTH, false, copper, half)?;
    let corners = [[0., 0.], [0., 1.8], [0.9, 1.8], [0.9, 0.9], [0.3, 0.9]];
    let corners = |x: f64| corners.map(|[u, v]| at(x + u, v + 0.12, 0.));
    let green = [0.10, 0.42, 0.20];
    curve(
        e,
        &corners(-0.7),
        CurveKind::Line,
        false,
        green,
        look(|_| {}),
    )?;
    let square = look(|l| (l.polygon_tubes, l.sides, l.radius) = (true, 4, 0.1));
    curve(e, &corners(0.8), CurveKind::Line, false, green, square)?;
    let ring: Vec<DVec3> = (0..6)
        .map(|i| {
            let a = f64::from(i) * TAU / 6.;
            at(
                3.3 + a.cos() * 0.8,
                1. + a.sin() * 0.8,
                0.25 * (2. * a).sin(),
            )
        })
        .collect();
    let six = look(|l| (l.polygon_tubes, l.sides, l.radius) = (true, 6, 0.12));
    curve(e, &ring, SMOOTH, true, [0.12, 0.22, 0.65], six)?;
    Ok(())
}

fn cut(e: &mut Editor) -> Result<()> {
    shapes(e, true)?;
    operandi_core::command_line::run_line(e, "item.create section.cut")
        .ok_or("item.create isn't a headless command")??;
    let id = e.scene.selection.item.ok_or("no Section Cut")?;
    // Everything in front of the middle of the shapes, above the ground.
    e.scene.item_mut(id).ok_or("no Section Cut")?.transform = Transform {
        translation: DVec3::new(0., 2.01, 2.),
        scale: DVec3::new(12., 4., 4.),
        ..Default::default()
    };
    Ok(())
}

/// Lines from close to the camera to far away, all as wide.
fn pixels(e: &mut Editor) -> Result<()> {
    let look = CurveRender {
        enable: true,
        units: CurveUnits::Pixels,
        pixel_radius: 2.,
        ..Default::default()
    };
    for i in -8..=8 {
        let x = f64::from(i);
        let ends = [DVec3::new(x, 0., 8.), DVec3::new(x, 0., -60.)];
        curve(e, &ends, CurveKind::Line, false, [0.05; 3], look.clone())?;
    }
    for x in [-2., 2.] {
        let spring: Vec<DVec3> = (spring(DVec3::new(x, 0.1, -5. * (x + 2.))))
            .into_iter()
            .collect();
        curve(e, &spring, SMOOTH, false, [0.7, 0.05, 0.05], look.clone())?;
    }
    Ok(())
}

fn spring(at: DVec3) -> Vec<DVec3> {
    (0..=40)
        .map(|i| {
            let (s, c) = (f64::from(i) * TAU / 8.).sin_cos();
            at + DVec3::new(c * 0.6, f64::from(i) * 0.05, s * 0.6)
        })
        .collect()
}

fn ground(e: &mut Editor) -> Result<()> {
    let slab = Mesh::box_mesh(DVec3::new(0., -0.1, 0.), DVec3::new(14., 0.2, 8.), 0)?;
    object(e, slab, [0.5, 0.48, 0.45])?;
    Ok(())
}

fn curve(
    e: &mut Editor,
    points: &[DVec3],
    kind: CurveKind,
    closed: bool,
    color: [f64; 3],
    look: CurveRender,
) -> Result<u64> {
    let mut mesh = Mesh {
        vertices: points.to_vec(),
        ..Default::default()
    };
    mesh.faces.push(Face {
        vertices: (0..points.len() as u32).collect(),
        uv: None,
        material: operandi_core::material::DEFAULT_MATERIAL.into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let line = PolygonRepresentation::Polyline {
        closed,
        curve: kind,
    };
    mesh.attributes.representations.push(line);
    let id = object(e, mesh, color)?;
    e.scene.item_mut(id).ok_or("no curve")?.common.curves = Some(Box::new(look));
    Ok(id)
}

/// Adds a mesh in a plain color, by a group for it with a Material in it.
fn object(e: &mut Editor, mesh: Mesh, color: [f64; 3]) -> Result<u64> {
    e.scene.new_mesh()?;
    let item = e.scene.active_mut().ok_or("no mesh")?;
    item.mesh = mesh.into();
    let id = item.id;
    let tree = &mut e.scene.shader_tree;
    let group = tree.add(NewLayer::Group, None)?;
    let material = tree.add(NewLayer::Material, Some(group))?;
    for node in tree.nodes.iter_mut() {
        match &mut node.kind {
            NodeKind::Group(mask) if node.id == group => {
                *mask = GroupMask {
                    item: ItemMask::Item(id),
                    ..Default::default()
                };
            }
            NodeKind::Material(m) if node.id == material => m.diffuse_color = color,
            _ => {}
        }
    }
    Ok(id)
}

fn light_and_camera(e: &mut Editor) -> Result<()> {
    let aimed = |eye: DVec3, target: DVec3| Transform {
        translation: eye,
        rotation: look_at_rotation(eye, target),
        ..Default::default()
    };
    let (eye, target) = (DVec3::new(0.9, 4., 13.), DVec3::new(0., 0.9, 0.));
    let camera = (e.scene).add_camera(new_scene_camera_settings(), aimed(eye, target))?;
    e.scene.set_render_camera(camera)?;
    let sun = LightSettings {
        intensity: 2.6,
        ..Default::default()
    };
    (e.scene).add_light(sun, aimed(DVec3::new(-4., 8., 6.), DVec3::ZERO))?;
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
