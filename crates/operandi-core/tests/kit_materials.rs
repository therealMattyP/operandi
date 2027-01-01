//! Materials from kits (`[[material]]`, kits::kit_materials; renderer
//! kits slice C): operandi.shader.create adds a turned-on kit's material to the
//! Shader Tree as a Material in the kind's stand-in colour carrying the
//! kit's values; item.channel sets them (one undo step each); it saves
//! and reopens; and operandi.scene.snapshot names it for the tags it
//! shades. Without the kit it keeps its values read-only (KIT-1).
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_materials::{self, KitMaterialKind};
use operandi_core::shader_tree::NodeKind;
use operandi_core::*;
use serde_json::json;

/// The kit id these tests use (no other test turns it on).
const KIT: &str = "matkit";

pub(crate) const MANIFEST: &str = r#"
[kit]
id = "matkit"
name = "Material Test"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"

[[material]]
name = "paint"
label = "Car Paint"
color = [0.8, 0.1, 0.1]

  [[material.field]]
  key = "flakes"
  label = "Flake Amount"
  kind = "percent"
  default = 0.25

  [[material.field]]
  key = "coat"
  label = "Clear Coat"
  kind = "check"
  default = true

  [[material.field]]
  key = "tint"
  label = "Tint"
  kind = "color"
  default = [0.9, 0.8, 0.7]

# Kit nodes and ports (#1412, tests/kit_material_nodes.rs).
[[material]]
name = "layered"
label = "Layered Paint"

  [[material.field]]
  key = "base"
  label = "Base"
  kind = "color"
  default = [0.5, 0.5, 0.5]
  port = "matkit.texture"

[[material]]
name = "checker"
label = "Checker"
output = "matkit.texture"

  [[material.field]]
  key = "mask"
  label = "Mask"
  kind = "percent"
  default = 1.0
  port = "matkit.texture"

  [[material.field]]
  key = "scale"
  label = "Scale"
  kind = "number"
  default = 1.0

[[material]]
name = "falloff"
label = "Falloff"
output = "matkit.falloff"

# Fields named like settings every Material (roughness) or layer (opacity)
# has of its own (#3185).
[[material]]
name = "glossy"
label = "Glossy"

  [[material.field]]
  key = "roughness"
  label = "Roughness"
  kind = "percent"
  default = 0.25

  [[material.field]]
  key = "opacity"
  label = "Opacity"
  kind = "percent"
  default = 0.75
"#;

/// Turns the test kit on. Every test that needs kit materials uses this
/// one table, as tests run side by side.
pub(crate) fn kit_on() {
    let m = KitManifest::parse(MANIFEST).unwrap();
    let kinds: Vec<KitMaterialKind> = m
        .materials
        .iter()
        .map(|d| KitMaterialKind::new(KIT, &m.kit.name, d))
        .collect();
    kit_materials::set_kit_material_kinds(kinds);
}

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a command line")
}

/// The kit material layer's id.
fn paint(e: &Editor) -> u64 {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| {
            n.extras
                .kit
                .as_ref()
                .is_some_and(|k| k.kind == "matkit.paint")
        })
        .expect("the kit material")
        .id
}

#[test]
fn shader_create_adds_a_stand_in_material_with_the_kits_values() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "operandi.shader.create matkit.paint").unwrap();
    let node = e.scene.shader_tree.get(paint(&e)).unwrap().clone();
    assert_eq!(node.name, "Car Paint");
    let NodeKind::Material(m) = &node.kind else {
        panic!("a Material layer");
    };
    assert_eq!(m.diffuse_color, [0.8, 0.1, 0.1]);
    let k = node.extras.kit.as_deref().unwrap();
    assert_eq!(
        k.values,
        json!({"flakes": 0.25, "coat": true, "tint": [0.9, 0.8, 0.7]})
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(
        e.scene
            .shader_tree
            .nodes
            .iter()
            .all(|n| n.extras.kit.is_none())
    );
    assert!(line(&mut e, "operandi.shader.create matkit.nothing").is_err());
}

#[test]
fn item_channel_sets_and_reads_a_kit_material_value() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "operandi.shader.create matkit.paint").unwrap();
    let id = paint(&e);
    line(&mut e, &format!("item.channel flakes 0.5 layer:{id}")).unwrap();
    line(&mut e, &format!("item.channel coat off layer:{id}")).unwrap();
    let values = |e: &Editor| {
        e.scene
            .shader_tree
            .get(id)
            .unwrap()
            .extras
            .kit
            .as_ref()
            .unwrap()
            .values
            .clone()
    };
    line(
        &mut e,
        &format!("item.channel tint {{0.2 0.4 1}} layer:{id}"),
    )
    .unwrap();
    assert_eq!(
        values(&e),
        json!({"flakes": 0.5, "coat": false, "tint": [0.2, 0.4, 1.0]})
    );
    assert!(line(&mut e, &format!("item.channel coat maybe layer:{id}")).is_err());
    assert!(line(&mut e, &format!("item.channel tint {{0.2 0.4}} layer:{id}")).is_err());
    assert!(line(&mut e, &format!("item.channel tint {{-1 0 0}} layer:{id}")).is_err());
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(values(&e)["coat"], json!(true));
    let read = line(&mut e, &format!("item.channel flakes ? layer:{id}")).unwrap();
    assert_eq!(read.as_deref(), Some("0.5"));
}

/// #3185: a kit's field wins over the stand-in Material's setting of the
/// same name, for setting and for reading.
#[test]
fn item_channel_prefers_a_kit_field_to_the_stand_ins_setting() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "operandi.shader.create matkit.glossy").unwrap();
    let node = |e: &Editor| {
        let nodes = &e.scene.shader_tree.nodes;
        nodes
            .iter()
            .find(|n| {
                n.extras
                    .kit
                    .as_ref()
                    .is_some_and(|k| k.kind == "matkit.glossy")
            })
            .unwrap()
            .clone()
    };
    let before = node(&e);
    let id = before.id;
    for (key, default, set) in [("roughness", "0.25", "0.5"), ("opacity", "0.75", "0.6")] {
        let ask = format!("item.channel {key} ? layer:{id}");
        assert_eq!(line(&mut e, &ask).unwrap().as_deref(), Some(default));
        line(&mut e, &format!("item.channel {key} {set} layer:{id}")).unwrap();
        assert_eq!(line(&mut e, &ask).unwrap().as_deref(), Some(set));
    }
    let mut after = node(&e);
    let kit = after.extras.kit.as_mut().unwrap();
    assert_eq!(kit.values, json!({"roughness": 0.5, "opacity": 0.6}));
    kit.values = before.extras.kit.as_ref().unwrap().values.clone();
    assert_eq!(after, before, "the stand-in Material is unchanged");

    // A setting the kit has no field for is still the stand-in's.
    line(&mut e, &format!("item.channel metallic 0.5 layer:{id}")).unwrap();
    let NodeKind::Material(m) = &node(&e).kind else {
        panic!("a Material layer");
    };
    assert_eq!(m.metallic, 0.5);

    // Saved before the kit had the field: its default, not the stand-in's.
    let edit = |e: &mut Editor, change: &dyn Fn(&mut kit_item::KitItem)| {
        let nodes = &mut e.scene.shader_tree.nodes;
        let layer = nodes.iter_mut().find(|n| n.id == id).unwrap();
        change(layer.extras.kit.as_mut().unwrap());
    };
    let ask = format!("item.channel roughness ? layer:{id}");
    edit(&mut e, &|k| k.values = json!({"opacity": 0.6}));
    assert_eq!(line(&mut e, &ask).unwrap().as_deref(), Some("0.25"));

    // Without the kit the value can be read but not set (KIT-1).
    edit(&mut e, &|k| {
        k.kind = "matkit.gone".into();
        k.values = json!({"roughness": 0.4});
    });
    assert_eq!(line(&mut e, &ask).unwrap().as_deref(), Some("0.4"));
    let set = line(&mut e, &format!("item.channel roughness 0.5 layer:{id}"));
    assert!(set.unwrap_err().contains("isn't installed"));
}

#[test]
fn a_kit_material_saves_as_v89_and_reopens() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "operandi.shader.create matkit.paint").unwrap();
    let id = paint(&e);
    let bytes = persistence::encode(&e.scene).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("\"version\": 89"));
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.shader_tree.get(id).unwrap().extras,
        e.scene.shader_tree.get(id).unwrap().extras
    );
}

#[test]
fn the_snapshot_names_the_kit_material_each_tag_uses() {
    kit_on();
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mut mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0).unwrap();
    mesh.faces[1].material = "Red".into();
    e.scene.items[0].mesh = mesh.into();
    // A Material Group for "Red" holds the kit material.
    let red = e
        .scene
        .shader_tree
        .ensure_material("Red", &Material::default())
        .unwrap();
    line(
        &mut e,
        &format!("operandi.shader.create matkit.paint layer:{red}"),
    )
    .unwrap();
    let id = paint(&e);
    let text = scene_snapshot::answer(&e, "operandi.scene.snapshot", &Default::default())
        .unwrap()
        .unwrap();
    let s: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(s["materials"]["Red"]["kit_layer"], json!(id));
    assert!(s["materials"]["Default"].get("kit_layer").is_none());
    let layer = &s["kit_layers"][id.to_string()];
    assert_eq!(layer["kind"], json!("matkit.paint"));
    assert_eq!(layer["values"]["flakes"], json!(0.25));
}

#[test]
fn manifests_with_bad_materials_are_refused() {
    let bad = |from: &str, to: &str| KitManifest::parse(&MANIFEST.replace(from, to)).is_err();
    assert!(bad("api_version = 3", "api_version = 2"));
    assert!(bad("name = \"paint\"", "name = \"car paint\""));
    assert!(bad("color = [0.8, 0.1, 0.1]", "color = [2.0, 0.1, 0.1]"));
    assert!(bad("default = [0.9, 0.8, 0.7]", "default = [0.9, 0.8]"));
}

/// The Shader Tree as `operandi.shader.tree` answers it.
fn tree_rows(e: &Editor) -> Vec<serde_json::Value> {
    let text = command_exec::answer(e, "operandi.shader.tree", &Default::default())
        .unwrap()
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["layers"].as_array().unwrap().clone()
}

#[test]
fn a_kit_finds_and_adds_material_groups_for_its_materials() {
    kit_on();
    let mut e = Editor::default();
    line(&mut e, "operandi.shader.addGroup tag:Wood").unwrap();
    let rows = tree_rows(&e);
    let group = rows
        .iter()
        .find(|r| r["type"] == "Material Group" && r["tag"] == "Wood")
        .expect("the new group");
    assert_eq!(group["tag_type"], "Material");
    assert_eq!(group["name"], "Wood");
    let gid = group["layer"].as_u64().unwrap();
    line(
        &mut e,
        &format!("operandi.shader.create matkit.paint layer:{gid}"),
    )
    .unwrap();
    let rows = tree_rows(&e);
    let made = rows
        .iter()
        .find(|r| r["kit"] == "matkit.paint")
        .expect("the kit material row");
    assert_eq!(made["parent"].as_u64(), Some(gid));
    // a part tag, and refusals
    line(&mut e, "operandi.shader.addGroup tag:Lid type:Part").unwrap();
    assert!(
        tree_rows(&e)
            .iter()
            .any(|r| r["tag"] == "Lid" && r["tag_type"] == "Part")
    );
    assert!(line(&mut e, "operandi.shader.addGroup tag:X type:Nope").is_err());
    // one undo step each
    e.dispatch(Command::Undo).unwrap();
    assert!(!tree_rows(&e).iter().any(|r| r["tag"] == "Lid"));
}

#[test]
fn texture_layers_on_metallic_specular_opacity_and_bump_reach_the_snapshot() {
    use operandi_core::procedural::ProceduralKind;
    use operandi_core::shader_tree::{NewLayer, TextureEffect};
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.items[0].mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0)
        .unwrap()
        .into();
    for effect in [
        TextureEffect::Metallic,
        TextureEffect::SpecularAmount,
        TextureEffect::Dissolve,
        TextureEffect::Bump,
    ] {
        let id = e
            .scene
            .shader_tree
            .add(NewLayer::Procedural(ProceduralKind::Noise), None)
            .unwrap();
        let i = e
            .scene
            .shader_tree
            .nodes
            .iter()
            .position(|n| n.id == id)
            .unwrap();
        if let NodeKind::Texture(t) = &mut e.scene.shader_tree.nodes[i].kind {
            t.effect = effect;
        }
    }
    let text = scene_snapshot::answer(&e, "operandi.scene.snapshot", &Default::default())
        .unwrap()
        .unwrap();
    let s: serde_json::Value = serde_json::from_str(&text).unwrap();
    // the box's faces have no tag of their own
    let m = &s["materials"][""];
    for key in ["metallic_osl", "specular_osl", "opacity_osl", "bump_osl"] {
        assert!(
            m[key].as_str().is_some_and(|c| c.contains("shader")),
            "{key}"
        );
    }
}

#[test]
fn manifest_colour_defaults_require_exactly_three_finite_numbers() {
    let parse = |rgb: &str| KitManifest::parse(&MANIFEST.replace("[0.9, 0.8, 0.7]", rgb));
    let manifest = parse("[2, 0.5, 1]").unwrap();
    let kind = KitMaterialKind::new(KIT, &manifest.kit.name, &manifest.materials[0]);
    assert_eq!(kind.defaults()["tint"][0].as_f64(), Some(2.));
    for bad in [
        r#"[0.8, "typo", 0.2, 0.1]"#,
        "[1, 2]",
        "[1, 2, 3, 4]",
        "[nan, 0, 1]",
        "[0, inf, 0]",
        "[-1, 0, 1]",
        "false",
    ] {
        let err = parse(bad).unwrap_err();
        assert!(
            err.contains("tint") && err.contains("exactly three finite"),
            "{bad}: {err}"
        );
    }
}

#[test]
fn legacy_tree_query_returns_the_group_used_by_the_first_edit() {
    kit_on();
    let mut e = Editor::default();
    e.scene.materials.insert("Wood".into(), Material::default());
    let before = e.scene.clone();
    let rows = tree_rows(&e);
    let group = rows.iter().find(|r| r["tag"] == "Wood").unwrap()["layer"]
        .as_u64()
        .unwrap();
    assert_eq!(e.scene, before);
    line(
        &mut e,
        &format!("operandi.shader.create matkit.paint layer:{group}"),
    )
    .unwrap();
    assert_eq!(
        e.scene.shader_tree.get(paint(&e)).unwrap().parent,
        Some(group)
    );
    assert_eq!(
        tree_rows(&e).iter().filter(|r| r["tag"] == "Wood").count(),
        1
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.shader_tree, before.shader_tree);
    line(&mut e, &format!("mask.setPTag Birch layer:{group}")).unwrap();
    assert!(
        tree_rows(&e)
            .iter()
            .any(|r| r["layer"] == group && r["tag"] == "Birch")
    );
}

#[test]
fn add_group_replays_with_the_same_name_across_index_styles() {
    let mut base = Editor::default();
    // The legacy group and its material collide with built-in names before
    // addGroup even runs. The derived tree must also be stable across replay.
    base.scene
        .materials
        .insert("Base Material".into(), Material::default());
    let replay = |mut e: Editor| {
        for tag in ["Base Material (2)", "Wood", "Wood", "Wood"] {
            line(&mut e, &format!("operandi.shader.addGroup tag:{{{tag}}}")).unwrap();
        }
        assert!(
            tree_rows(&e)
                .iter()
                .any(|r| r["tag"] == "Wood" && r["name"] == "Wood (3)")
        );
        e.scene.shader_tree
    };
    let expected = replay(base.clone());
    for style in user_defaults::IndexStyle::ALL {
        let e = base.clone();
        let actual = std::thread::spawn(move || {
            user_defaults::set_current(user_defaults::UserDefaults {
                index_style: style,
                ..Default::default()
            });
            replay(e)
        })
        .join()
        .unwrap();
        assert_eq!(actual, expected);
    }
}

#[test]
fn dissolve_image_exports_inverted_opacity_shader_without_a_direct_map() {
    use operandi_core::shader_tree::{NewLayer, TextureEffect, TextureSource};
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.items[0].mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0)
        .unwrap()
        .into();
    let image_id = e.scene.image_for_path("dissolve.png", 4, 4).unwrap();
    let tree = &mut e.scene.shader_tree;
    let id = tree.add(NewLayer::ImageMap, None).unwrap();
    let node = tree.nodes.iter_mut().find(|n| n.id == id).unwrap();
    let NodeKind::Texture(t) = &mut node.kind else {
        panic!("image texture")
    };
    let TextureSource::ImageMap { image, .. } = &mut t.source else {
        panic!("image map")
    };
    *image = Some(image_id);
    t.effect = TextureEffect::Dissolve;
    let text = scene_snapshot::answer(&e, "operandi.scene.snapshot", &Default::default())
        .unwrap()
        .unwrap();
    let snapshot: serde_json::Value = serde_json::from_str(&text).unwrap();
    let material = &snapshot["materials"][""];
    assert!(material.get("opacity_tex").is_none());
    let shader = material["opacity_osl"]
        .as_str()
        .unwrap()
        .split_once("shader OperandiTexture")
        .map(|(_, body)| body)
        .unwrap();
    assert!(
        shader.contains("dissolve.png") && shader.contains("op_mix_subtract("),
        "{shader}"
    );
}

/// Add Layer's kit sub-menu: materials first, node kinds in the folders
/// of the kit's own Kits menu, without the folders they all share.
#[test]
fn add_layer_lists_materials_then_nodes_in_the_kits_folders() {
    use operandi_core::kits::kit_material_menu::kit_layer_menus;
    let m = KitManifest::parse(
        r#"
[kit]
id = "studio"
name = "Studio Renderer"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"

[[material]]
name = "paint"
label = "Car Paint"
[[material]]
name = "image"
label = "Image"
output = "studio.texture"
[[material]]
name = "clouds"
label = "Clouds"
output = "studio.texture"
[[material]]
name = "tiles"
label = "Tiles"
output = "studio.texture"
[[material]]
name = "hidden"
label = "Not in the Menu"
output = "studio.texture"

[[menu]]
path = "Studio/Add Material/Paint"
command = "operandi.shader.create studio.paint"
[[menu]]
path = "Studio/Add Node/Image"
command = "operandi.shader.create studio.image"
[[menu]]
path = "Studio/Add Node/Noise/Clouds"
command = "operandi.shader.create type:studio.clouds"
[[menu]]
path = "Studio/Add Node/Pattern/Tiles"
command = "operandi.shader.create studio.tiles"
"#,
    )
    .unwrap();
    let menus = kit_layer_menus(&KitMaterialKind::of_kit("studio", &m));
    assert_eq!(menus.len(), 1);
    let menu = &menus[0];
    let labels = |list: &[operandi_core::kits::kit_material_menu::KitLayerEntry]| {
        list.iter().map(|e| e.label.clone()).collect::<Vec<_>>()
    };
    assert_eq!(menu.name, "Studio Renderer");
    assert_eq!(labels(&menu.materials), ["Car Paint"]);
    assert_eq!(labels(&menu.nodes), ["Image", "Not in the Menu"]);
    let folders: Vec<_> = menu
        .folders
        .iter()
        .map(|(name, list)| (name.as_str(), labels(list)))
        .collect();
    assert_eq!(
        folders,
        [
            ("Noise", vec!["Clouds".to_owned()]),
            ("Pattern", vec!["Tiles".to_owned()])
        ]
    );
    assert_eq!(menu.entries().count(), 5, "nothing is left out");
}
