//! A Shading Model a kit adds, as its renderer gets it: every OpenPBR input
//! and the kit's values, while a Principled material's snapshot stays as it
//! was.
use super::*;
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_materials::{self, KitMaterialKind};
use operandi_core::render_snapshot::Param;
use operandi_core::shader_tree::{Node, NodeKind, ShaderTreeEdit};
use operandi_core::{Command, Editor, Mesh};
use serde_json::json;

const MANIFEST: &str = r#"
[kit]
id = "shadekit"
name = "Shade Test"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"
[[renderer]]
name = "metal"
label = "Shade"
outputs = ["combined"]
[renderer.helper]
macos-aarch64 = "bin/helper"
[[material]]
name = "velvet"
label = "Velvet"
renderer = "shadekit.metal"
unused = ["Refraction Roughness"]
[[material.field]]
key = "velvet_weight"
label = "Weight"
kind = "percent"
default = 1.0
after = "Diffuse Color"
"#;

fn view() -> View {
    View::perspective(DVec3::new(0., 1., 8.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4)
}

fn kind() -> KitMaterialKind {
    let m = KitManifest::parse(MANIFEST).unwrap();
    KitMaterialKind::new("shadekit", "Shade Test", &m.materials[0])
}

/// A box whose Material `change` edits.
fn scene(change: impl Fn(&mut Node)) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let tree = &e.scene.shader_tree;
    let is_material = |n: &&Node| matches!(n.kind, NodeKind::Material(_));
    let mut node = tree.nodes.iter().find(is_material).unwrap().clone();
    if let NodeKind::Material(m) = &mut node.kind {
        m.diffuse_color = [0.3, 0.2, 0.1];
        m.transparent_amount = 1.0;
        m.transparent_color = [0.9, 0.8, 0.5];
        m.absorption_distance = 0.1;
        m.refractive_index = 1.33;
        m.openpbr.transmission_scatter = [0.4, 0.5, 0.6];
        m.openpbr.coat_darkening = 0.25;
        m.openpbr.thin_film_weight = 0.5;
    }
    change(&mut node);
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing: false,
    }))
    .unwrap();
    e
}

fn material(e: &Editor) -> operandi_core::render_snapshot::Material {
    let meshes = scene_meshes(&e.scene).unwrap();
    let settings = final_settings(&e.scene, 16, 16, view(), &[]);
    let s = snapshot::snapshot(&e.scene, &meshes, &settings, &["combined".into()]);
    s.materials[0].clone()
}

#[test]
fn a_kit_shader_brings_its_values_and_every_openpbr_input() {
    let kind = kind();
    let plain = material(&scene(|_| {}));
    let with = |weight: f64| {
        let kind = kind.clone();
        scene(move |n| {
            let mut item = kind.item();
            item.values["velvet_weight"] = json!(weight);
            n.extras.kit = Some(Box::new(item));
        })
    };
    // Its kit is off: the Principled material, unchanged.
    assert_eq!(material(&with(0.5)), plain);
    kit_materials::set_kit_material_kinds(vec![kind.clone()]);
    assert_eq!(material(&scene(|_| {})), plain);
    assert_eq!(serde_json::to_value(&plain).unwrap().get("shader"), None);

    let m = material(&with(0.5));
    let shader = m.shader.unwrap();
    assert_eq!((&*shader.kind, shader.version), ("shadekit.velvet", 1));
    assert_eq!(shader.values, json!({"velvet_weight": 0.5}));
    let near = |key: &str, want: f64| match &m.openpbr[key] {
        Param::Number(n) => assert!((n - want).abs() < 1e-9, "{key} {n}"),
        other => panic!("{key} {other:?}"),
    };
    near("specular_ior", 1.33);
    near("specular_weight", 1.0);
    near("transmission_depth", 0.1);
    near("coat_darkening", 0.25);
    near("thin_film_weight", 0.5);
    assert_eq!(
        m.openpbr["transmission_scatter"],
        Param::Colour([0.4, 0.5, 0.6])
    );
    assert_eq!(
        m.openpbr["transmission_color"],
        Param::Colour([0.9, 0.8, 0.5])
    );
    assert!(!plain.openpbr.contains_key("transmission_scatter"));

    // A value alone makes another surface, so it reaches a live view.
    let surface = |e: &Editor| scene_meshes(&e.scene).unwrap()[0].principled.clone();
    assert_ne!(surface(&with(0.5)), surface(&with(0.6)));

    // Partly over another Material there is no one shader to hand over.
    let mut half = with(0.5);
    let mut node = half
        .scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| n.extras.kit.is_some())
        .unwrap()
        .clone();
    node.layer.opacity = 0.5;
    half.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing: false,
    }))
    .unwrap();
    let m = material(&half);
    assert!(m.shader.unwrap().mixed);
    assert!(!m.openpbr.contains_key("transmission_scatter"));
    kit_materials::set_kit_material_kinds(vec![]);
}

#[test]
fn a_shading_model_belongs_to_its_kit_s_renderer() {
    let refused = |from: &str, to: &str| {
        KitManifest::parse(&MANIFEST.replace(from, to))
            .err()
            .unwrap_or_else(|| panic!("{to} was taken"))
            .to_string()
    };
    assert!(refused("shadekit.metal", "other.metal").contains("isn't one of this kit's"));
    // `item.channel` would set the Material's own.
    assert!(refused("velvet_weight", "coat_darkening").contains("another key"));
    let default = MANIFEST.replace("after = \"Diffuse Color\"", "after = \"Shading Model\"");
    assert!(KitManifest::parse(&default).is_ok());
    // Rows the Material doesn't have would never show.
    assert!(refused("Refraction Roughness", "Refraction Rough").contains("has no row"));
    assert!(refused("after = \"Diffuse Color\"", "after = \"Colour\"").contains("has no row"));
    assert!(refused("renderer = \"shadekit.metal\"\n", "").contains("need a renderer"));
    let wired = "after = \"Diffuse Color\"\nport = \"shadekit.texture\"";
    assert!(refused("after = \"Diffuse Color\"", wired).contains("ports"));
    // Chosen on a Material, not added as a layer.
    let menus = operandi_core::kits::kit_material_menu::kit_layer_menus(&[kind()]);
    assert!(menus.is_empty());
}
