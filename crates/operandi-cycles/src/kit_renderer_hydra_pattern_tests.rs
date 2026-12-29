//! Patterns, gradients, graph layers and baked occlusion in Storm, against
//! the values Operandi's own patterns give. Skipped where the Hydra helper
//! isn't built (kit_renderer_hydra_tests.rs).
//!
//! `OPERANDI_PATTERN_RENDERER=arnold` or `3delight` runs them in that
//! renderer instead, where its kit is built (kit_renderer_arnold_tests.rs,
//! kit_renderer_3delight_tests.rs). Use `--test-threads=1`: 3Delight's free
//! licence draws one picture at a time.
use super::kit_renderer_hydra_tests::{built_kit, storm, temp, view};
use super::snapshot_bake_tests::add_layer;
use super::*;
use super::{kit_renderer_3delight_tests, kit_renderer_arnold_tests};
use operandi_core::Mesh;
use operandi_core::kit_render::KitRenderer;
use operandi_core::procedural::{Pattern, Procedural, ProceduralKind};
use operandi_core::process_occlusion::Occlusion;
use operandi_core::shader_eval::{GeometryInput, NodeUse, PatternLookup};
use operandi_core::shader_tree::{TextureEffect, TextureSource};
use std::path::Path;
use std::sync::Arc;

const SIZE: [u32; 2] = [160, 120];
/// Where the box's front face is, and the camera (`view`), on Z.
const FACE: f64 = 0.5;
const EYE: f64 = 4.;
/// How near a pixel must be to the value in its middle.
const NEAR: f64 = 0.03;

/// Black but for a glow of `e`.
fn glowing(e: Expr) -> Principled {
    let tree = operandi_core::shader_tree::ShaderTree::default();
    let ctx = operandi_core::shader_eval::Context {
        item: 0,
        ancestors: &[],
        material: operandi_core::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    };
    let mut p = tree.evaluate(&ctx).principled();
    p.inputs = vec![
        (Input::BaseColor, Expr::Const([0.; 3])),
        (Input::SpecularIorLevel, Expr::scalar(0.)),
        (Input::EmissionColor, e),
        (Input::EmissionStrength, Expr::scalar(1.)),
    ];
    p
}

/// A box wider than the picture, its front face 1 m in front of the middle.
fn wall() -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let size = DVec3::new(8., 8., 2. * FACE);
    scene.items.last_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, size, 1).unwrap().into();
    scene
}

/// A square facing +Z at `z`, `half` metres each way, over its whole UV map.
pub(super) fn uv_square(half: f64, z: f64) -> Mesh {
    let corners = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)];
    let at = |k: f64| (2. * k - 1.) * half;
    let mut mesh = Mesh::default();
    mesh.vertices
        .extend(corners.map(|(u, v)| DVec3::new(at(u), at(v), z)));
    mesh.faces.push(operandi_core::mesh::Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: operandi_core::material::DEFAULT_MATERIAL.into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let row = corners.map(|(u, v)| Some(glam::DVec2::new(u, v)));
    let map = mesh.uv_maps.entry("Texture".into()).or_default();
    map.push(row.to_vec());
    mesh
}

/// The renderer `OPERANDI_PATTERN_RENDERER` names, Storm without it; `None`
/// where its kit isn't built. Its files go in `caches`.
fn renderer(caches: &Path) -> Option<KitRenderer> {
    match std::env::var("OPERANDI_PATTERN_RENDERER").as_deref() {
        Ok("arnold") => {
            let kits = kit_renderer_arnold_tests::kit_with_arnold()?;
            Some(kit_renderer_arnold_tests::arnold(&kits, caches))
        }
        Ok("3delight") => {
            let kits = kit_renderer_3delight_tests::kit_with_3delight()?;
            Some(kit_renderer_3delight_tests::delight(&kits, caches))
        }
        Ok("storm") | Err(_) => Some(storm(&built_kit()?, caches)),
        Ok(other) => panic!("OPERANDI_PATTERN_RENDERER: no renderer {other}"),
    }
}

/// `scene` in that renderer with surface `p` on every mesh (or its own
/// without one), and the render's notes.
fn drawn(tag: &str, scene: &Scene, p: Option<&Principled>) -> Option<(Image, Vec<String>)> {
    let dir = temp(tag);
    let renderer = renderer(&dir.join("caches"))?;
    let mut meshes = scene_meshes(scene).unwrap();
    for m in &mut meshes {
        let own = m.principled.take();
        m.principled = p.map_or(own, |p| Some(Arc::new(p.clone())));
    }
    let settings = final_settings(scene, SIZE[0], SIZE[1], view(), &[]);
    let control = RenderControl::default();
    let image = kit_renderer::render(
        &renderer,
        snapshot::prepare(scene, &meshes, &settings, &["combined".to_owned()]),
        &meshes,
        &settings,
        None,
        &control,
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Some((image, control.notes()))
}

/// Pixels all over the picture: the point of the wall in the middle of each,
/// and its colour.
fn samples(image: &Image) -> Vec<([f64; 3], [f64; 3])> {
    let [w, h] = SIZE.map(f64::from);
    let tall = (EYE - FACE) * view().half_height_tan;
    let mut out = Vec::new();
    for y in (3..SIZE[1]).step_by(7) {
        for x in (3..SIZE[0]).step_by(7) {
            let at = |k: f64| k * 2. * tall / h;
            let place = [
                at(f64::from(x) + 0.5 - w / 2.),
                at(h / 2. - f64::from(y) - 0.5),
                FACE,
            ];
            let i = ((y * SIZE[0] + x) * 4) as usize;
            let colour = [0, 1, 2].map(|c| f64::from(image.rgba[i + c]));
            out.push((place, colour));
        }
    }
    out
}

/// How a renderer mixes what is around a pixel into it.
#[derive(Clone, Copy)]
enum Softness {
    /// Storm: what is in its middle.
    Middle,
    /// Arnold: the mean over the pixel. An edge between black and white is
    /// 0 half a pixel before it and 1 half a pixel after.
    Pixel,
    /// 3Delight: a bell curve `DELIGHT_SPREAD` wide.
    Bell,
}

/// In pixels, from the edge between black and white 3Delight drew: 0.13,
/// 0.47 and 0.86 at half a pixel before it, on it and half after.
const DELIGHT_SPREAD: f64 = 0.46;

fn softness() -> Softness {
    match std::env::var("OPERANDI_PATTERN_RENDERER").as_deref() {
        Ok("3delight") => Softness::Bell,
        Ok("arnold") => Softness::Pixel,
        _ => Softness::Middle,
    }
}

/// `want` at `at` on the wall, as a renderer that is `soft` shows it.
fn smoothed(want: impl Fn([f64; 3]) -> f64, [x, y, z]: [f64; 3], soft: Softness) -> f64 {
    /// Steps each way from the middle.
    const REACH: i32 = 15;
    let reach = f64::from(REACH);
    // How far the last step is, in pixels, and what a step weighs.
    let (far, bell) = match soft {
        Softness::Middle => return want([x, y, z]),
        Softness::Pixel => (0.5 * reach / (reach + 0.5), 0.),
        Softness::Bell => (3. * DELIGHT_SPREAD, 0.5 / DELIGHT_SPREAD.powi(2)),
    };
    let pixel = 2. * (EYE - FACE) * view().half_height_tan / f64::from(SIZE[1]);
    let (mut total, mut weight) = (0., 0.);
    for i in -REACH..=REACH {
        for j in -REACH..=REACH {
            let [a, b] = [i, j].map(|k| f64::from(k) / reach * far);
            let k = (-(a * a + b * b) * bell).exp();
            total += k * want([x + a * pixel, y + b * pixel, z]);
            weight += k;
        }
    }
    total / weight
}

/// What is wrong where `want` isn't drawn at nearly every sample: Storm
/// smooths the edges, so a few may be on one.
fn fault(what: &str, image: &Image, want: impl Fn([f64; 3]) -> f64) -> Option<String> {
    let want = |at| smoothed(&want, at, softness());
    let all = samples(image);
    let off: Vec<_> = all
        .iter()
        .map(|(at, got)| (*at, want(*at), got[0]))
        .filter(|(_, want, got)| (want - got).abs() > NEAR)
        .collect();
    let values = || all.iter().map(|(at, _)| want(*at));
    let (low, high) = (
        values().fold(f64::MAX, f64::min),
        values().fold(f64::MIN, f64::max),
    );
    assert!(high - low > 0.2, "{what} is flat here: a test of nothing");
    (off.len() * 20 > all.len()).then(|| {
        format!(
            "{what}: {} of {} are off: {:.3?}",
            off.len(),
            all.len(),
            &off[..off.len().min(5)]
        )
    })
}

fn assert_drawn(what: &str, image: &Image, want: impl Fn([f64; 3]) -> f64) {
    if let Some(fault) = fault(what, image, want) {
        panic!("{fault}");
    }
}

/// The world position, a metre to a step.
fn here() -> Expr {
    Expr::Locator(Box::new([1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.]))
}

/// `kind` as it starts, on the wall.
fn patterned(kind: ProceduralKind) -> (Pattern, Expr) {
    let pattern = Procedural::new(kind).pattern;
    let lookup = PatternLookup {
        pattern: pattern.clone(),
        axis: 2,
        vector: here(),
    };
    (pattern, Expr::Pattern(Box::new(lookup)))
}

#[test]
fn storm_draws_patterns_as_operandi_works_them_out() {
    let mut faults = Vec::new();
    for kind in [
        ProceduralKind::Checker,
        ProceduralKind::Grid,
        ProceduralKind::Dots,
        ProceduralKind::Weave,
    ] {
        let (pattern, e) = patterned(kind);
        let Some((image, notes)) = drawn("pattern", &wall(), Some(&glowing(e))) else {
            return;
        };
        if !notes.is_empty() {
            faults.push(format!("{kind:?}: {notes:?}"));
        }
        faults.extend(fault(&format!("{kind:?}"), &image, |at| {
            pattern.value(2, at).clamp(0., 1.)
        }));
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// These come from random numbers: renders draw Cycles' and MaterialX's,
/// the viewport its own (`Pattern::value`), so only the look can agree.
#[test]
fn storm_draws_random_patterns_as_light_and_as_varied() {
    let mut faults = Vec::new();
    for kind in [
        ProceduralKind::Noise,
        ProceduralKind::Cellular,
        ProceduralKind::Wood,
        ProceduralKind::GaborNoise,
        ProceduralKind::PoissonCells,
        ProceduralKind::Ripples,
    ] {
        let (pattern, e) = patterned(kind);
        let Some((image, notes)) = drawn("random", &wall(), Some(&glowing(e))) else {
            return;
        };
        let look = |values: Vec<f64>| {
            let n = values.len() as f64;
            let mean = values.iter().sum::<f64>() / n;
            let spread = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
            (mean, spread.sqrt())
        };
        let all = samples(&image);
        let want = look(
            all.iter()
                .map(|(at, _)| smoothed(|at| pattern.value(2, at).clamp(0., 1.), *at, softness()))
                .collect(),
        );
        let got = look(all.iter().map(|(_, c)| c[0]).collect());
        let near = |a: f64, b: f64| (a - b).abs() < 0.12;
        if !(near(got.0, want.0) && near(got.1, want.1) && got.1 > 0.02) {
            faults.push(format!("{kind:?}: {got:.3?} {want:.3?} {notes:?}"));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn storm_draws_a_gradient_over_the_angle_to_the_viewer() {
    let angle = Expr::Ramp {
        input: Box::new(Expr::Geometry(GeometryInput::Incidence)),
        lo: 0.,
        hi: 40.,
        stops: Arc::new(vec![[0., 0., 0., 1.], [1., 1., 1., 1.]]),
        alpha: false,
    };
    let Some((image, _)) = drawn("incidence", &wall(), Some(&glowing(angle))) else {
        return;
    };
    assert_drawn("incidence", &image, |[x, y, z]| {
        let across = x.hypot(y);
        across.atan2(EYE - z).to_degrees() / 40.
    });
}

/// A Blender graph that glows light grey.
const GLOWING_GRAPH: &str = r#"{
  "format": "operandi-node-graph", "format_version": 1,
  "materials": [{
    "name": "Glow", "output": "Out",
    "nodes": [
      {"name": "Out", "type": "ShaderNodeOutputMaterial"},
      {"name": "surface", "type": "ShaderNodeBsdfPrincipled",
       "inputs": {"Base Color": {"type": "RGBA", "value": [0, 0, 0, 1]},
                  "Specular IOR Level": {"type": "VALUE", "value": 0.0},
                  "Emission Strength": {"type": "VALUE", "value": 1.0}}},
      {"name": "Tint", "type": "ShaderNodeRGB",
       "outputs": {"Color": {"value": [0.9, 0.9, 0.9, 1.0]}}}
    ],
    "links": [
      {"from": ["surface", "BSDF"], "to": ["Out", "Surface"]},
      {"from": ["Tint", "Color"], "to": ["surface", "Emission Color"]}
    ]
  }]
}"#;

/// It as graph 7 of a scene.
fn graphs() -> Vec<operandi_core::node_graph::StoredGraph> {
    let mut graphs = operandi_core::node_graph::import(GLOWING_GRAPH, None).unwrap();
    graphs[0].id = 7;
    graphs
}

/// `coverage` of graph 7.
fn graph_layer(coverage: Expr) -> NodeUse {
    NodeUse {
        layer: 1,
        graph: 7,
        coverage,
        values: Default::default(),
        drivers: Vec::new(),
    }
}

#[test]
fn storm_draws_a_graph_layer_over_part_of_what_is_under_it() {
    let mut scene = wall();
    scene.shader_tree.node_graphs.graphs = graphs();
    let checker = Procedural::new(ProceduralKind::Checker).pattern;
    let mut p = glowing(Expr::Const([0.2; 3]));
    p.node = Some(graph_layer(Expr::Pattern(Box::new(PatternLookup {
        pattern: checker.clone(),
        axis: 2,
        vector: here(),
    }))));
    let Some((image, _)) = drawn("graph-layer", &scene, Some(&p)) else {
        return;
    };
    assert_drawn("graph layer", &image, |at| {
        0.2 + 0.7 * checker.value(2, at).clamp(0., 1.)
    });
}

/// A Material over the graph by a checker, as the tree gives it (GST-02).
#[test]
fn storm_draws_a_masked_material_over_a_graph() {
    use operandi_core::shader_tree::{NewLayer, NodeKind};
    /// The Material's opacity, which the checker takes the place of.
    const MARK: f64 = 0.37;
    let mut scene = wall();
    let graph = (scene.shader_tree)
        .import_node_graphs(graphs(), None)
        .unwrap()[0];
    let above = (scene.shader_tree)
        .add(NewLayer::Material, Some(graph))
        .unwrap();
    let mut node = scene.shader_tree.get(above).unwrap().clone();
    node.layer.opacity = MARK;
    if let NodeKind::Material(m) = &mut node.kind {
        m.diffuse_color = [0.; 3];
        m.specular_amount = 0.;
        m.luminous_color = [0.2; 3];
        m.luminous_intensity = 1.;
    }
    scene.shader_tree.replace(node).unwrap();
    let ctx = operandi_core::shader_eval::Context {
        item: scene.items.last().unwrap().id,
        ancestors: &[],
        material: operandi_core::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    };
    let checker = Procedural::new(ProceduralKind::Checker).pattern;
    let mask = Expr::Pattern(Box::new(PatternLookup {
        pattern: checker.clone(),
        axis: 2,
        vector: here(),
    }));
    let covered = scene.shader_tree.evaluate(&ctx).principled();
    let p = covered.map_values(&mut |e| {
        e.map(&mut |part| (*part == Expr::scalar(MARK)).then(|| mask.clone()))
    });
    assert_ne!(p.stack, covered.stack, "the mask is in the stack");
    let Some((image, notes)) = drawn("covered-graph", &scene, Some(&p)) else {
        return;
    };
    assert_drawn("covered graph", &image, |at| {
        0.9 - 0.7 * checker.value(2, at).clamp(0., 1.)
    });
    assert!(notes.is_empty(), "{notes:?}");
}

/// A MaterialX graph with surface `S`, given as text, and nodes for it:
/// `glow`, a grey sRGB picture times one read as a number, and `bent`, a
/// normal map.
fn picture_graph(surface: &str) -> String {
    format!(
        r#"<materialx version="1.39" colorspace="lin_rec709">
  <image name="colour" type="color3">
    <input name="file" type="filename" value="colour.png" colorspace="srgb_texture" />
  </image>
  <tiledimage name="number" type="float">
    <input name="file" type="filename" value="number.png" />
  </tiledimage>
  <image name="dents" type="vector3">
    <input name="file" type="filename" value="dents.png" />
  </image>
  <multiply name="glow" type="color3">
    <input name="in1" type="color3" nodename="colour" />
    <input name="in2" type="float" nodename="number" />
  </multiply>
  <normalmap name="bent" type="vector3">
    <input name="in" type="vector3" nodename="dents" />
  </normalmap>
  {surface}
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="S" />
  </surfacematerial>
</materialx>"#
    )
}

#[test]
fn storm_draws_the_pictures_of_a_materialx_graph_layer() {
    let dir = temp("graph-pictures");
    for (name, rgb) in [
        ("colour.png", [188; 3]),
        ("number.png", [204; 3]),
        ("dents.png", [160, 128, 240]),
    ] {
        let picture = image::RgbImage::from_pixel(4, 4, image::Rgb(rgb));
        picture.save(dir.join(name)).unwrap();
    }
    // sRGB 188 is half the light, and 204 as a number is 0.8.
    let glow = 0.503 * 0.8;
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items.last_mut().unwrap().mesh = uv_square(2., FACE).into();
    for surface in [
        r#"<open_pbr_surface name="S" type="surfaceshader">
             <input name="emission_color" type="color3" nodename="glow" />
             <input name="emission_luminance" type="float" value="1" />
             <input name="geometry_normal" type="vector3" nodename="bent" />
           </open_pbr_surface>"#,
        r#"<UsdPreviewSurface name="S" type="surfaceshader">
             <input name="emissiveColor" type="color3" nodename="glow" />
           </UsdPreviewSurface>"#,
    ] {
        let mut graphs = graphs();
        let text = picture_graph(surface);
        let graph = operandi_core::node_graph::MaterialXGraph::new("M", &dir, text);
        graphs[0].materialx = Some(graph);
        scene.shader_tree.node_graphs.graphs = graphs;
        for coverage in [1., 0.5] {
            let mut p = glowing(Expr::Const([0.1; 3]));
            p.node = Some(graph_layer(Expr::scalar(coverage)));
            let Some((image, notes)) = drawn("picture-graph", &scene, Some(&p)) else {
                return;
            };
            let want = 0.1 + (glow - 0.1) * coverage;
            for (at, got) in samples(&image) {
                assert!(
                    (got[0] - want).abs() < NEAR,
                    "{surface} at {coverage}: {got:?} {want} at {at:?} {notes:?}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn storm_draws_baked_occlusion_darker_near_a_corner() {
    // A post standing out of the wall, and a square of wall round it with
    // a place of its own in the UVs.
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items.last_mut().unwrap().mesh = uv_square(2., FACE).into();
    scene.new_mesh().unwrap();
    let post = Mesh::box_mesh(DVec3::new(0., 0., 1.), DVec3::new(0.4, 0.4, 1.), 1).unwrap();
    scene.items.last_mut().unwrap().mesh = post.into();
    for node in &mut scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut node.kind {
            m.diffuse_color = [0.; 3];
            m.specular_amount = 0.;
            m.luminous_intensity = 1.;
        }
    }
    let occlusion = TextureSource::Occlusion(Box::new(Occlusion {
        distance: 0.6,
        ..Default::default()
    }));
    add_layer(&mut scene, occlusion, TextureEffect::LuminousColor);
    let Some((image, notes)) = drawn("occlusion", &scene, None) else {
        return;
    };
    // Between two rings round the post, whose sides are 0.2 m out.
    let between = |near: f64, far: f64| {
        let all = samples(&image);
        let out = |p: &[f64; 3]| p[0].abs().max(p[1].abs());
        let ring: Vec<f64> = all
            .iter()
            .filter(|(p, _)| (near..far).contains(&out(p)))
            .map(|(_, c)| c[0])
            .collect();
        ring.iter().sum::<f64>() / ring.len() as f64
    };
    let (open, dark) = (between(1.1, 1.8), between(0.22, 0.4));
    let rings: Vec<String> = (2..18)
        .map(|k| f64::from(k) / 10.)
        .map(|near| format!("{near}: {:.3}", between(near, near + 0.1)))
        .collect();
    assert!(open > 0.97, "{open} {notes:?} {rings:?}");
    assert!((0.3..0.9).contains(&dark), "{dark} {notes:?} {rings:?}");
}

/// What 3Delight 2.9.223 and Arnold 7.5.4.2 drew of the checker, near its
/// edges.
#[test]
fn softness_explains_what_is_drawn_at_an_edge() {
    let checker = Procedural::new(ProceduralKind::Checker).pattern;
    let want = |at| checker.value(2, at).clamp(0., 1.);
    // Arnold drew it between 0.2 and 0.9 (the graph layer).
    let layer = |drawn: f64| (drawn - 0.2) / 0.7;
    for (soft, x, drawn) in [
        (Softness::Bell, -0.968, 0.941),
        (Softness::Bell, -0.478, 0.107),
        (Softness::Bell, 1.482, 0.848),
        (Softness::Pixel, -0.478, layer(0.256)),
        (Softness::Pixel, 1.482, layer(0.801)),
    ] {
        let got = smoothed(want, [x, 1.318, FACE], soft);
        // 3Delight's is grainy: plain white came out 0.987 to 1.007.
        let near = match soft {
            Softness::Bell => NEAR + 0.01,
            _ => 0.01,
        };
        assert!((got - drawn).abs() < near, "{x}: {got} {drawn}");
    }
}
