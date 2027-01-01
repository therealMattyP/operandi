use super::*;
use crate::materialx::doc;
use crate::materialx::graph_eval::{Eval, Point, assert_standard};
use crate::materialx::tree_standard::document;
use crate::node_graph::{self, MaterialXGraph};
use crate::shader_eval::{Expr, Input, Principled};

const AT: Point = Point {
    position: [0.31, 0.77, 0.12],
    normal: [0., 0., 1.],
    view: [0.6, 0., -0.8],
    uv: [0.3, 0.8],
};

/// A graph of a Principled with an exposed Tint and Rough, a green metal.
const BLENDER: &str = r#"{
  "format": "operandi-node-graph", "format_version": 1,
  "materials": [{
    "name": "Green", "output": "Out",
    "nodes": [
      {"name": "Out", "type": "ShaderNodeOutputMaterial"},
      {"name": "surface", "type": "ShaderNodeBsdfPrincipled",
       "inputs": {"Metallic": {"type": "VALUE", "value": 1.0},
                  "Roughness": {"type": "VALUE", "value": 0.1}}},
      {"name": "Tint", "type": "ShaderNodeRGB",
       "outputs": {"Color": {"value": [0.1, 0.8, 0.2, 1.0]}}}
    ],
    "links": [
      {"from": ["surface", "BSDF"], "to": ["Out", "Surface"]},
      {"from": ["Tint", "Color"], "to": ["surface", "Base Color"]}
    ],
    "exposed": [
      {"name": "Rough", "to": ["surface", "Roughness"], "type": "VALUE", "default": 0.1}
    ]
  }]
}"#;

pub(super) fn blender() -> Scene {
    let mut scene = Scene::default();
    let mut graphs = node_graph::import(BLENDER, None).unwrap();
    graphs[0].id = 7;
    scene.shader_tree.node_graphs.graphs = graphs;
    scene
}

pub(super) fn materialx(surface: &str) -> Scene {
    let mut scene = blender();
    let text = format!(
        r#"<materialx version="1.39">
  <nodegraph name="NG">
    <input name="tint" type="color3" value="0.2, 0.4, 0.6" />
    <multiply name="half" type="color3">
      <input name="in1" type="color3" interfacename="tint" />
      <input name="in2" type="float" value="0.5" />
    </multiply>
    <output name="out" type="color3" nodename="half" />
  </nodegraph>
  {surface}
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="S" />
  </surfacematerial>
</materialx>"#
    );
    scene.shader_tree.node_graphs.graphs[0].materialx =
        Some(MaterialXGraph::new("M", Path::new("/p"), text));
    scene
}

/// A red, half rough surface under graph 7 with `coverage`.
fn layered(coverage: Expr, drivers: Vec<(String, Expr)>) -> Principled {
    Principled {
        kit: None,
        inputs: vec![
            (Input::BaseColor, Expr::Const([0.8, 0.1, 0.])),
            (Input::Metallic, Expr::scalar(0.)),
            (Input::Roughness, Expr::scalar(0.5)),
            (Input::CoatWeight, Expr::scalar(0.4)),
        ],
        shader: Default::default(),
        bump: None,
        normal_map: None,
        displacement: None,
        coat_bump: 0.,
        see_through: None,
        rounded_edge: None,
        absorption: None,
        scatter: None,
        thin_walled: false,
        glass_principled: false,
        node: Some(NodeUse {
            layer: 1,
            graph: 7,
            coverage,
            values: Default::default(),
            drivers,
        }),
        stack: None,
        values: Vec::new(),
    }
}

pub(super) fn written(p: &Principled, scene: &Scene) -> (Document, Vec<String>) {
    let (text, notes) = document(p, scene, "Layered").unwrap();
    let d = doc::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_standard(&d);
    (d, notes)
}

pub(super) fn close(d: &Document, name: &str, want: &[f64]) {
    let got = Eval { doc: d, at: AT }.surface(name);
    assert!(
        got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5),
        "{name}: {got:?}, not {want:?}"
    );
}

/// The world position's X as a grey, which the tree writes as nodes.
fn x() -> Expr {
    let m = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    Expr::channel(Expr::Locator(Box::new(m)), 0)
}

#[test]
fn a_graph_covers_the_surface_by_its_coverage() {
    let scene = blender();
    let (d, notes) = written(&layered(Expr::scalar(0.), vec![]), &scene);
    close(&d, "base_color", &[0.8, 0.1, 0.]);
    close(&d, "coat_weight", &[0.4]);
    assert!(notes.is_empty(), "{notes:?}");

    let (d, _) = written(&layered(Expr::scalar(1.), vec![]), &scene);
    close(&d, "base_color", &[0.1, 0.8, 0.2]);
    close(&d, "base_metalness", &[1.]);
    close(&d, "specular_roughness", &[0.1]);
    // The graph sets no coat: none, not the layers'.
    close(&d, "coat_weight", &[0.]);

    let half = |d: &Document, t: f64| {
        let mix = |a: f64, b: f64| a + (b - a) * t;
        close(
            d,
            "base_color",
            &[mix(0.8, 0.1), mix(0.1, 0.8), mix(0., 0.2)],
        );
        close(d, "base_metalness", &[t]);
        close(d, "specular_roughness", &[mix(0.5, 0.1)]);
        close(d, "coat_weight", &[0.4 * (1. - t)]);
    };
    let (d, _) = written(&layered(Expr::scalar(0.5), vec![]), &scene);
    half(&d, 0.5);
    // A coverage that varies over the surface.
    let (d, _) = written(&layered(x(), vec![]), &scene);
    half(&d, AT.position[0]);
}

#[test]
fn a_layer_drives_an_exposed_input() {
    let scene = blender();
    let (d, _) = written(
        &layered(Expr::scalar(1.), vec![("Rough".into(), x())]),
        &scene,
    );
    close(&d, "specular_roughness", &[AT.position[0]]);
}

#[test]
fn a_graph_that_is_gone_leaves_the_layers() {
    let (d, notes) = written(&layered(Expr::scalar(1.), vec![]), &Scene::default());
    close(&d, "base_color", &[0.8, 0.1, 0.]);
    assert!(notes[0].contains("Node Material"), "{notes:?}");
}

#[test]
fn materialx_surfaces_of_every_kind_are_mixed_in() {
    let wired = |category: &str, input: &str, more: &str| {
        format!(
            "<{category} name=\"S\" type=\"surfaceshader\">\n<input name=\"{input}\" type=\"color3\" nodegraph=\"NG\" output=\"out\" />\n{more}</{category}>"
        )
    };
    let rough = |name: &str| format!("<input name=\"{name}\" type=\"float\" value=\"0.3\" />\n");
    for (category, colour, roughness) in [
        ("open_pbr_surface", "base_color", "specular_roughness"),
        ("standard_surface", "base_color", "specular_roughness"),
        ("gltf_pbr", "base_color", "roughness"),
        ("UsdPreviewSurface", "diffuseColor", "roughness"),
    ] {
        let scene = materialx(&wired(category, colour, &rough(roughness)));
        let (d, _) = written(&layered(Expr::scalar(1.), vec![]), &scene);
        close(&d, "base_color", &[0.1, 0.2, 0.3]);
        close(&d, "specular_roughness", &[0.3]);
        let (d, _) = written(&layered(Expr::scalar(0.25), vec![]), &scene);
        close(&d, "base_color", &[0.625, 0.125, 0.075]);
    }
    let two = "<open_pbr_surface name=\"A\" type=\"surfaceshader\"><input name=\"base_color\" type=\"color3\" value=\"1, 0, 0\" /></open_pbr_surface>
<open_pbr_surface name=\"B\" type=\"surfaceshader\"><input name=\"base_color\" type=\"color3\" value=\"0, 0, 1\" /></open_pbr_surface>
<mix name=\"S\" type=\"surfaceshader\"><input name=\"bg\" type=\"surfaceshader\" nodename=\"A\" /><input name=\"fg\" type=\"surfaceshader\" nodename=\"B\" /><input name=\"mix\" type=\"float\" value=\"0.25\" /></mix>";
    let (d, notes) = written(&layered(Expr::scalar(1.), vec![]), &materialx(two));
    close(&d, "base_color", &[0.75, 0., 0.25]);
    assert!(notes.iter().any(|n| n.contains("approximate")), "{notes:?}");
}

#[test]
fn generated_coordinates_fit_the_mesh() {
    let mut scene = Scene::default();
    assert_eq!(generated(&scene, 1).matrix, None);
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = crate::Mesh::box_mesh(glam::DVec3::X, glam::DVec3::splat(2.), 0)
        .unwrap()
        .into();
    let (lo, hi) = item.mesh.bounds().unwrap();
    let g = generated(&scene, 1);
    assert_eq!(
        g.matrix,
        Some(GraphSpace::generated_for(lo.to_array(), hi.to_array()))
    );
    assert!(!g.several);
}
