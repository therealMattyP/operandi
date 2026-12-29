//! MaterialX graphs in Cycles (materials architecture, slice 1): a
//! material the shader tree can't show is kept as MaterialX and rendered
//! through `materialx::cycles` and the general node list.
// The render helpers are only used with the library (`--features cycles`).
#![cfg_attr(not(feature = "cycles"), allow(dead_code, unused_imports))]
use super::*;
use operandi_core::materialx;
use operandi_core::mesh::Mesh;

/// Glows by a noise between red and blue: base and specular off, so only
/// the emission shows. Not simple (noise, mix), so it imports as a graph.
const NOISE_GLOW: &str = r#"<?xml version="1.0"?>
<materialx version="1.39" colorspace="lin_rec709">
  <position name="pos" type="vector3" />
  <multiply name="dense" type="vector3">
    <input name="in1" type="vector3" nodename="pos" />
    <input name="in2" type="float" value="6" />
  </multiply>
  <noise3d name="noise" type="float">
    <input name="position" type="vector3" nodename="dense" />
    <input name="amplitude" type="float" value="0.5" />
    <input name="pivot" type="float" value="0.5" />
  </noise3d>
  <clamp name="t" type="float">
    <input name="in" type="float" nodename="noise" />
  </clamp>
  <mix name="glow" type="color3">
    <input name="fg" type="color3" value="1, 0, 0" />
    <input name="bg" type="color3" value="0, 0, 1" />
    <input name="mix" type="float" nodename="t" />
  </mix>
  <open_pbr_surface name="s" type="surfaceshader">
    <input name="base_weight" type="float" value="0" />
    <input name="specular_weight" type="float" value="0" />
    <input name="emission_luminance" type="float" value="1" />
    <input name="emission_color" type="color3" nodename="glow" />
  </open_pbr_surface>
  <surfacematerial name="NoiseGlow" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#;

/// A square at z = 0.5 facing the camera with `mtlx` on top of its shader
/// tree, as `.mtlx` import puts it.
pub(crate) fn square(mtlx: &str) -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    let vertices = item.mesh.vertices.clone();
    item.mesh
        .faces
        .retain(|f| f.vertices.iter().all(|&v| vertices[v as usize].z > 0.4));
    let doc = materialx::doc::parse(mtlx).unwrap();
    let (preset, _) =
        materialx::import::preset(&doc, None, std::path::Path::new(""), &|_| None).unwrap();
    let graphs = preset.scene.shader_tree.node_graphs.graphs.clone();
    assert!(graphs[0].materialx.is_some(), "imported as a graph");
    scene.shader_tree.import_node_graphs(graphs, None).unwrap();
    scene.shader_tree.validate().unwrap();
    scene
}

#[test]
fn a_materialx_graph_compiles_to_the_general_node_list() {
    let scene = square(NOISE_GLOW);
    let sh = scene_meshes(&scene).unwrap()[0].shader.clone().unwrap();
    let g = sh.node_graph.as_ref().expect("the graph is compiled");
    let kinds: Vec<_> = g.graph.nodes.iter().map(|n| n.cycles).collect();
    for want in ["noise_texture", "mix_color", "principled_bsdf", "output"] {
        assert!(kinds.contains(&want), "{want} in {kinds:?}");
    }
    assert!(sh.is_valid());
}

#[cfg(feature = "cycles")]
#[test]
fn a_materialx_noise_graph_renders_its_colours() {
    let scene = square(NOISE_GLOW);
    let eye = DVec3::new(0.0, 0.0, 5.5);
    let mut settings = Settings::studio(
        24,
        24,
        View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.15),
    );
    settings.sun_strength = 0.0;
    settings.world[0].intensity = 0.0;
    settings.samples = 16;
    settings.gpu = false;
    settings.denoise = false;
    let img = render(&scene_meshes(&scene).unwrap(), &settings).unwrap();
    let px: Vec<[f32; 3]> = img.rgba.chunks(4).map(|p| [p[0], p[1], p[2]]).collect();
    let inner: Vec<[f32; 3]> = (6..18)
        .flat_map(|y| (6..18).map(move |x| (x, y)))
        .map(|(x, y)| px[y * 24 + x])
        .collect();
    // Every colour lies between blue and red: no green, red + blue = 1.
    for p in &inner {
        assert!(p[1] < 0.03, "green in {p:?}");
        assert!((p[0] + p[2] - 1.0).abs() < 0.1, "off the mix: {p:?}");
    }
    let reds: Vec<f32> = inner.iter().map(|p| p[0]).collect();
    let (lo, hi) = reds
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &r| (a.min(r), b.max(r)));
    assert!(hi - lo > 0.05, "flat noise: {lo}..{hi}");
}

/// Regression (QA 2026-11-20): an import with no layer selected went to
/// the very top of the tree, above the Base Shader, where it didn't
/// surface the polygons and the render showed the plain clay.
#[test]
fn an_import_with_nothing_selected_reaches_the_render() {
    let mut e = operandi_core::Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.items.last_mut().unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    let doc = materialx::doc::parse(NOISE_GLOW).unwrap();
    let (preset, _) =
        materialx::import::preset(&doc, None, std::path::Path::new(""), &|_| None).unwrap();
    e.dispatch(operandi_core::Command::InsertMaterialPreset {
        preset: Box::new(preset),
        beside: None,
    })
    .unwrap();
    let meshes = scene_meshes(&e.scene).unwrap();
    let sh = meshes[0].shader.as_ref().expect("not the clay");
    assert!(sh.node_graph.is_some(), "the graph reaches the render");
}

/// A cube in a red Material with a new Node Material layer added over it,
/// as Add Layer makes one.
pub(crate) fn new_node_material_over_red() -> Scene {
    use operandi_core::shader_tree::{NewLayer, NodeKind, ShaderTreeEdit};
    let mut e = operandi_core::Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.items.last_mut().unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    let mut red = e.scene.render_shader_tree().nodes.clone();
    red.retain(|n| matches!(n.kind, NodeKind::Material(_)));
    let mut red = red.remove(0);
    if let NodeKind::Material(m) = &mut red.kind {
        m.diffuse_color = [0.8, 0., 0.];
    }
    for edit in [
        ShaderTreeEdit::Replace {
            node: red,
            continuing: false,
        },
        ShaderTreeEdit::Add {
            layer: NewLayer::NodeMaterial,
            selected: None,
        },
    ] {
        e.dispatch(operandi_core::Command::ShaderTree(edit))
            .unwrap();
    }
    e.scene
}

#[test]
fn a_new_node_material_reaches_cycles_and_hydra() {
    use operandi_core::render_snapshot::Param;
    let scene = new_node_material_over_red();
    let meshes = scene_meshes(&scene).unwrap();
    let shader = meshes[0].shader.as_ref().expect("not the clay");
    let graph = shader.node_graph.as_ref().expect("the graph is compiled");
    assert!(
        graph
            .graph
            .nodes
            .iter()
            .any(|n| n.cycles == "principled_bsdf")
    );
    let view = View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let settings = final_settings(&scene, 16, 16, view, &[]);
    let s = snapshot::snapshot(&scene, &meshes, &settings, &["combined".into()]);
    let sent = &s.materials[s.meshes[0].material].openpbr;
    // The graph's grey, not the red under it.
    let Some(Param::Colour(c)) = sent.get("base_color") else {
        panic!("base_color isn't a colour: {sent:?}")
    };
    assert!(c.iter().all(|v| (v - 0.8).abs() < 1e-6), "{c:?}");
}

#[cfg(feature = "cycles")]
#[test]
fn a_new_node_material_renders_over_the_layers_below() {
    let scene = new_node_material_over_red();
    let mut settings = Settings::studio(
        16,
        16,
        View::perspective(DVec3::new(0., 0., 5.5), DVec3::X, DVec3::Y, -DVec3::Z, 0.15),
    );
    settings.samples = 16;
    settings.gpu = false;
    settings.denoise = false;
    let img = render(&scene_meshes(&scene).unwrap(), &settings).unwrap();
    let centre = &img.rgba[(8 * 16 + 8) * 4..][..3];
    assert!(centre[1] > 0.05, "drawn: {centre:?}");
    // The red below would leave next to no green.
    assert!(centre[1] > 0.7 * centre[0], "grey, not red: {centre:?}");
}

/// A colour map and a roughness from a noise: not simple (the noise), so
/// it imports as a graph.
pub(crate) const MAPPED_NOISE: &str = r#"<?xml version="1.0"?>
<materialx version="1.39">
  <image name="bc" type="color3">
    <input name="file" type="filename" value="/textures/leather_bc.png" colorspace="srgb_texture" />
  </image>
  <position name="pos" type="vector3" />
  <noise3d name="noise" type="float">
    <input name="position" type="vector3" nodename="pos" />
  </noise3d>
  <open_pbr_surface name="s" type="surfaceshader">
    <input name="base_color" type="color3" nodename="bc" />
    <input name="base_metalness" type="float" value="0.25" />
    <input name="specular_roughness" type="float" nodename="noise" />
  </open_pbr_surface>
  <surfacematerial name="Leather" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#;

#[test]
fn a_materialx_graph_s_simple_inputs_reach_the_snapshot_s_flat_form() {
    // Storm drew Apple's baseball glove (a graph material) plain grey:
    // the flat form a snapshot carries took only the layers' values.
    use operandi_core::render_snapshot::Param;
    let scene = square(MAPPED_NOISE);
    let meshes = scene_meshes(&scene).unwrap();
    let view = View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let settings = final_settings(&scene, 16, 16, view, &[]);
    let s = snapshot::snapshot(&scene, &meshes, &settings, &["combined".into()]);
    let m = &s.materials[s.meshes[0].material];
    let Some(Param::Image(base)) = m.openpbr.get("base_color") else {
        panic!("base_color isn't an image read: {:?}", m.openpbr)
    };
    // A rooted path gets the current drive's letter on Windows.
    if cfg!(windows) {
        let image = base.image.replace('\\', "/");
        assert!(image.ends_with(":/textures/leather_bc.png"), "{image}");
    } else {
        assert_eq!(base.image, "/textures/leather_bc.png");
    }
    assert_eq!(
        (base.channel.as_str(), base.colour_space.as_str()),
        ("rgb", "srgb")
    );
    assert!(s.images.iter().any(|i| {
        i.path
            .replace('\\', "/")
            .ends_with("/textures/leather_bc.png")
    }));
    assert_eq!(m.openpbr.get("base_metalness"), Some(&Param::Number(0.25)));
    // The noise has no flat form: a number, and the material approximate.
    assert!(matches!(
        m.openpbr.get("specular_roughness"),
        Some(Param::Number(_))
    ));
    assert!(m.approximate);
}
